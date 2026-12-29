//! Interactive in-game `[M]` Google-Maps-style slippy regional atlas (`map-v1`).
//! Reuses `worldgen::regional::overview_map` directly so offline exported plates and the live
//! UI share one authoritative cartographic rasterizer.

use bevy::{
    asset::RenderAssetUsages,
    ecs::system::SystemParam,
    input::mouse::MouseWheel,
    math::DVec2,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    window::PrimaryWindow,
};
use sandbox_world::{
    WorldSource,
    agents::{AgentId, FLAG_ALIVE, WARM_FLAG_INPUT_CONTROLLER},
    economy::{LaborSector, WorldSupplySnapshot},
};
use worldgen::{
    LandmarkKind, Point,
    region::{
        REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, SettlementKind, WaterBodyKind,
    },
    regional::{
        MapLayers, MapPin, RegionalWorld, overlay_town_arterials, render_region_bbox,
        render_town_z4,
    },
    storeys::StoreyPosition,
};

use crate::{
    Expedition, HorizonNavState, OVERVIEW_ZOOM, PinnedLandmark, STANDARD_ZOOM,
    assembly_view::ground_rel,
    hud,
    map_observations::{
        PIN_LIMIT, SiteKey, blend_observed_density, destinations, draw_npc_trajectory_rgba,
        draw_supply_demand_rgba, sample_residents,
    },
};

/// Format the `[M]` Atlas `[S] Supply & Labor` inspector block from a live `WorldSupplySnapshot`
/// and its embedded `LaborMarketSnapshot`.
pub fn format_atlas_supply_and_labor(supply: &WorldSupplySnapshot) -> String {
    let labor = &supply.labor;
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
    let employed = labor.total_employed.max(supply.total_employed_agents);
    let san_workers = labor
        .sectors
        .iter()
        .find(|s| s.sector == LaborSector::SanitationUtilities)
        .map_or(0, |s| s.employed);
    let doc_workers = labor
        .sectors
        .iter()
        .find(|s| s.sector == LaborSector::HealthcarePharmacy)
        .map_or(0, |s| s.employed);
    let sector_line = if labor.sectors.is_empty() {
        String::new()
    } else {
        let mut ranked = labor.sectors.clone();
        ranked.sort_by(|a, b| {
            b.open_vacancies
                .cmp(&a.open_vacancies)
                .then_with(|| b.employed.cmp(&a.employed))
        });
        let top: Vec<String> = ranked
            .iter()
            .take(3)
            .map(|s| format!("{} {}/+{}", s.sector.label(), s.employed, s.open_vacancies))
            .collect();
        format!("Sectors: {}\n", top.join(" | "))
    };
    format!(
        "Supply & Labor [S]: {} open | {} low-stock | {} freight | Price {:.0}%\nWorkforce: {} emp / {} open | Wage {:.0}% | Hires {} Xfer {} Reloc {}\n{sector_line}Services: WC {} dirty ({} clean, {} san) | Clinic {} sick ({} cured, {} doc) | Outages {} ({} fixed)\n",
        supply.open_venues_count,
        supply.low_stock_venues_count,
        supply.active_deliveries.len(),
        price_pct,
        employed,
        labor.total_vacancies,
        wage_pct,
        labor.total_hires,
        labor.total_job_transfers,
        labor.total_household_relocations,
        labor.dirty_restrooms_count,
        labor.restrooms_cleaned_total,
        san_workers,
        labor.sick_agents_count,
        labor.clinic_patients_treated_total,
        doc_workers,
        labor.utility_outages_count,
        labor.utility_repairs_total,
    )
}

fn labor_overlay_hash(supply: &WorldSupplySnapshot) -> u64 {
    let l = &supply.labor;
    let mut h = u64::from(l.total_employed)
        ^ (u64::from(l.total_vacancies) << 12)
        ^ (u64::from(l.mean_wage_index_bps) << 24)
        ^ (u64::from(l.dirty_restrooms_count) << 40)
        ^ (u64::from(l.utility_outages_count) << 52);
    h ^= l.total_hires.rotate_left(7)
        ^ l.total_job_transfers.rotate_left(17)
        ^ l.total_household_relocations.rotate_left(29)
        ^ l.restrooms_cleaned_total.rotate_left(37)
        ^ l.clinic_patients_treated_total.rotate_left(45)
        ^ l.utility_repairs_total.rotate_left(53);
    h
}

/// Format distance smoothly from kilometres (`>= 1000 m`) down to exact metres (`< 1000 m`).
pub fn format_horizon_distance(dist_m: f64) -> String {
    if !dist_m.is_finite() || dist_m <= 0.0 {
        return "0 m".to_owned();
    }
    if dist_m >= 10_000.0 {
        format!("{:.1} km", dist_m / 1000.0)
    } else if dist_m >= 1_000.0 {
        format!("{:.2} km", dist_m / 1000.0)
    } else {
        format!("{} m", dist_m.round() as u32)
    }
}

/// Signed horizontal bearing angle in `[-180, 180]` degrees from `camera_fwd_xz` to `target_delta_xz`
/// (`0°` = dead ahead, negative = left, positive = right; world space `+X = East`, `+Z = South`).
pub fn relative_bearing_deg(camera_fwd_xz: Vec2, target_delta_xz: Vec2) -> f32 {
    let f = camera_fwd_xz.normalize_or_zero();
    let t = target_delta_xz.normalize_or_zero();
    if f.length_squared() < 1e-6 || t.length_squared() < 1e-6 {
        return 0.0;
    }
    // Right vector in Bevy XZ (`+X` east, `+Z` south, `+Y` up): `right = (-f.y, f.x)`.
    let forward_dot = f.dot(t);
    let right_dot = -f.y * t.x + f.x * t.y;
    right_dot.atan2(forward_dot).to_degrees()
}

/// Convert a horizontal forward vector in world XZ (`-Z = North`, `+X = East`) to compass azimuth
/// degrees in `[0, 360)` (`0 = N`, `90 = E`, `180 = S`, `270 = W`).
pub fn compass_azimuth_deg(fwd_xz: Vec2) -> f32 {
    if fwd_xz.length_squared() < 1e-6 {
        return 0.0;
    }
    fwd_xz.x.atan2(-fwd_xz.y).to_degrees().rem_euclid(360.0)
}

/// Build the Horizon Bearing Strip's cardinal tick tape and pinned landmark chevron readout.
pub fn format_horizon_bearing_strip(
    camera_azimuth_deg: f32,
    pinned: Option<(&str, f32, f64)>,
    nearest_major: Option<(&str, f32, f64)>,
) -> (String, String) {
    const SLOTS: usize = 37;
    const HALF_FOV_DEG: f32 = 90.0;
    let mut tape = vec![' '; SLOTS];
    for (idx, slot) in tape.iter_mut().enumerate() {
        if idx.is_multiple_of(3) {
            *slot = '.';
        }
    }
    let cardinals: &[(f32, &str)] = &[
        (0.0, "N"),
        (45.0, "NE"),
        (90.0, "E"),
        (135.0, "SE"),
        (180.0, "S"),
        (225.0, "SW"),
        (270.0, "W"),
        (315.0, "NW"),
    ];
    for &(deg, label) in cardinals {
        let mut rel = (deg - camera_azimuth_deg + 180.0).rem_euclid(360.0) - 180.0;
        if rel < -180.0 {
            rel += 360.0;
        }
        if rel.abs() <= HALF_FOV_DEG {
            let center = (((rel + HALF_FOV_DEG) / (2.0 * HALF_FOV_DEG)) * (SLOTS - 1) as f32)
                .round() as usize;
            let bytes = label.as_bytes();
            let start = center.saturating_sub(bytes.len() / 2);
            for (k, &ch) in bytes.iter().enumerate() {
                if start + k < SLOTS {
                    tape[start + k] = ch as char;
                }
            }
        }
    }
    // Place the pinned landmark chevron onto the sliding compass tape.
    let target_line = if let Some((title, rel_deg, dist_m)) = pinned {
        let clamped_slot = (((rel_deg.clamp(-HALF_FOV_DEG, HALF_FOV_DEG) + HALF_FOV_DEG)
            / (2.0 * HALF_FOV_DEG))
            * (SLOTS - 1) as f32)
            .round() as usize;
        tape[clamped_slot.min(SLOTS - 1)] = if rel_deg < -HALF_FOV_DEG {
            '<'
        } else if rel_deg > HALF_FOV_DEG {
            '>'
        } else {
            '*'
        };
        let steer = if rel_deg < -18.0 {
            format!("<< {rel_deg:+.0}deg")
        } else if rel_deg > 18.0 {
            format!("{rel_deg:+.0}deg >>")
        } else {
            "LOCKED".to_owned()
        };
        format!(
            "PIN: {title}  |  {}  |  {steer}  |  [T] Sight  [M] Atlas",
            format_horizon_distance(dist_m),
        )
    } else if let Some((title, rel_deg, dist_m)) = nearest_major {
        let dir = if rel_deg < -20.0 {
            "L"
        } else if rel_deg > 20.0 {
            "R"
        } else {
            "AHEAD"
        };
        format!(
            "HORIZON: {title} ({dir}, {})  |  [T] Sight Lock  [M] Pin & Route",
            format_horizon_distance(dist_m),
        )
    } else {
        "HORIZON BEARING  |  [T] Sight Landmark  |  [M] Pin & Route".to_owned()
    };
    let tape_str: String = tape.into_iter().collect();
    (format!("[ {tape_str} ]"), target_line)
}

/// Rasterize an active long-horizon or local route polyline directly onto the `[M]` atlas RGBA
/// buffer with a dark contrast halo and luminous cyan-gold core. Returns count of drawn pixels.
pub fn draw_route_polyline_rgba(
    rgba: &mut [u8],
    width: usize,
    height: usize,
    bbox: (f64, f64, f64, f64),
    points: &[Point],
) -> usize {
    let (x0, y0, x1, y1) = bbox;
    let (span_x, span_y) = (x1 - x0, y1 - y0);
    if points.len() < 2
        || !span_x.is_finite()
        || !span_y.is_finite()
        || span_x <= 0.0
        || span_y <= 0.0
        || width == 0
        || height == 0
        || width.checked_mul(height).and_then(|n| n.checked_mul(4)) != Some(rgba.len())
    {
        return 0;
    }
    let to_px = |pt: Point| -> (f64, f64) {
        (
            (f64::from(pt.x) - x0) / span_x * width as f64,
            (f64::from(pt.y) - y0) / span_y * height as f64,
        )
    };
    let mut painted = 0usize;
    let mut plot_disc = |cx: i32, cy: i32, radius: i32, rgb: [u8; 3], alpha: f32| {
        let r2 = radius * radius;
        for dy in -radius..=radius {
            let py = cy + dy;
            if py < 0 || py >= height as i32 {
                continue;
            }
            for dx in -radius..=radius {
                if dx * dx + dy * dy > r2 {
                    continue;
                }
                let px = cx + dx;
                if px < 0 || px >= width as i32 {
                    continue;
                }
                let idx = ((py as usize) * width + (px as usize)) * 4;
                if idx + 3 < rgba.len() {
                    rgba[idx] = (f32::from(rgba[idx]) * (1.0 - alpha) + f32::from(rgb[0]) * alpha)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    rgba[idx + 1] = (f32::from(rgba[idx + 1]) * (1.0 - alpha)
                        + f32::from(rgb[1]) * alpha)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    rgba[idx + 2] = (f32::from(rgba[idx + 2]) * (1.0 - alpha)
                        + f32::from(rgb[2]) * alpha)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    painted += 1;
                }
            }
        }
    };
    for (radius, rgb, alpha) in [
        (3_i32, [12_u8, 22, 36], 0.85_f32),
        (1_i32, [56_u8, 232, 248], 0.96_f32),
    ] {
        for seg in points.windows(2) {
            let (ax, ay) = to_px(seg[0]);
            let (bx, by) = to_px(seg[1]);
            if (ax < -8.0 && bx < -8.0)
                || (ax > width as f64 + 8.0 && bx > width as f64 + 8.0)
                || (ay < -8.0 && by < -8.0)
                || (ay > height as f64 + 8.0 && by > height as f64 + 8.0)
            {
                continue;
            }
            let dist_px = (bx - ax).hypot(by - ay);
            let steps = (dist_px.ceil() as usize).clamp(1, 2048);
            for i in 0..=steps {
                let t = i as f64 / steps as f64;
                let px = (ax + (bx - ax) * t).round() as i32;
                let py = (ay + (by - ay) * t).round() as i32;
                if px >= -4 && px < width as i32 + 4 && py >= -4 && py < height as i32 + 4 {
                    plot_disc(px, py, radius, rgb, alpha);
                }
            }
        }
    }
    painted
}

/// Format an 8-point cardinal bearing string from `(dx, dy)` in world meters (`-Y = North`).
pub fn compass_bearing_label(dx: f64, dy: f64) -> &'static str {
    let ang = dy.atan2(dx).to_degrees();
    // In region map space: +X = East (0 deg), +Y = South (+90 deg), -Y = North (-90 deg)
    let norm = (ang + 360.0) % 360.0;
    match norm {
        a if !(22.5..337.5).contains(&a) => "E",
        a if (22.5..67.5).contains(&a) => "SE",
        a if (67.5..112.5).contains(&a) => "S",
        a if (112.5..157.5).contains(&a) => "SW",
        a if (157.5..202.5).contains(&a) => "W",
        a if (202.5..247.5).contains(&a) => "NW",
        a if (247.5..292.5).contains(&a) => "N",
        _ => "NE",
    }
}

const TEX_W: usize = 960;
const TEX_H: usize = 600;
const ASPECT: f64 = TEX_W as f64 / TEX_H as f64;

const ZOOM_SPAN_Y_M: [f64; 4] = [624_000.0, 76_000.0, 15_000.0, 2_100.0];
const ZOOM_LABELS: [&str; 4] = [
    "Z1 | State Atlas (240 x 600 km)",
    "Z2 | Metro Basin (~76 km)",
    "Z3 | City & County Grid (~15 km)",
    "Z4 | District Streets & Zoning (~2.1 km)",
];
const SCALE_BAR_M: [(f64, &str); 4] = [
    (100_000.0, "100 km"),
    (15_000.0, "15 km"),
    (3_000.0, "3 km"),
    (400.0, "400 m"),
];

/// Launch overrides forwarded from `--region-map` and `--map-zoom <1..=4>`.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct RegionMapLaunch {
    pub open_on_start: bool,
    pub zoom_tier: u8,
}

#[derive(Resource)]
pub struct RegionMapState {
    pub open: bool,
    pub center_m: DVec2,
    pub zoom_tier: u8,
    pub zoom_fine_scale: f64,
    pub layers: MapLayers,
    pub show_pois: bool,
    pub show_sites: bool,
    pub show_heatmap: bool,
    pub show_trajectory: bool,
    pub show_supply_demand: bool,
    pub show_mini_compass: bool,
    pub selected_settlement: Option<u32>,
    selected_site: Option<SiteKey>,
    pub last_fast_travel: Option<String>,
    pub dirty: bool,
    pub initialized: bool,
    z4_refresh_accum_s: f32,
    dragging: bool,
    drag_moved: f32,
    last_cursor: Option<Vec2>,
    image: Option<Handle<Image>>,
    refresh_sample: bool,
    last_sample: Vec<Point>,
    last_player: Option<Point>,
    last_pin_sig: Option<(Point, usize)>,
    last_diplomacy_sig: (usize, usize, usize),
    last_overlay_sig: (Option<u32>, usize, usize, usize, u64),
    focused_layer: Option<LayerToggle>,
    focused_action: Option<MapAction>,
}

impl Default for RegionMapState {
    fn default() -> Self {
        Self {
            open: false,
            center_m: DVec2::ZERO,
            zoom_tier: 0,
            zoom_fine_scale: 1.0,
            layers: MapLayers::default(),
            show_pois: true,
            show_sites: true,
            show_heatmap: true,
            show_trajectory: true,
            show_supply_demand: true,
            show_mini_compass: true,
            selected_settlement: None,
            selected_site: None,
            last_fast_travel: None,
            dirty: true,
            initialized: false,
            z4_refresh_accum_s: 0.0,
            dragging: false,
            drag_moved: 0.0,
            last_cursor: None,
            image: None,
            refresh_sample: false,
            last_sample: Vec::new(),
            last_player: None,
            last_pin_sig: None,
            last_diplomacy_sig: (0, 0, 0),
            last_overlay_sig: (None, 0, 0, 0, 0),
            focused_layer: None,
            focused_action: Some(MapAction::Zoom(0)),
        }
    }
}

impl RegionMapState {
    fn bbox(&self) -> (f64, f64, f64, f64) {
        let fine = self.zoom_fine_scale.clamp(0.60, 1.65);
        let span_y = ZOOM_SPAN_Y_M[self.zoom_tier.min(3) as usize] * fine;
        let span_x = span_y * ASPECT;
        (
            self.center_m.x - span_x * 0.5,
            self.center_m.y - span_y * 0.5,
            self.center_m.x + span_x * 0.5,
            self.center_m.y + span_y * 0.5,
        )
    }

    fn clamp_center(&mut self) {
        let min_x = f64::from(REGION_MIN_X);
        let max_x = f64::from(REGION_MIN_X + REGION_WIDTH);
        let min_y = f64::from(REGION_MIN_Y);
        let max_y = f64::from(REGION_MIN_Y + REGION_HEIGHT);
        self.center_m.x = self.center_m.x.clamp(min_x, max_x);
        self.center_m.y = self.center_m.y.clamp(min_y, max_y);
    }

    fn initialize_for_region(&mut self, region: &RegionalWorld, player: Point, zoom: u8) {
        self.zoom_tier = zoom.min(3);
        let metro = region
            .atlas()
            .settlements()
            .iter()
            .find(|s| s.kind == SettlementKind::Metro)
            .copied();
        self.selected_settlement = None;
        self.selected_site = None;
        self.center_m = if self.zoom_tier == 0 {
            DVec2::new(
                f64::from(REGION_MIN_X) + f64::from(REGION_WIDTH) * 0.5,
                f64::from(REGION_MIN_Y) + f64::from(REGION_HEIGHT) * 0.5,
            )
        } else if let Some(m) = metro {
            DVec2::new(f64::from(m.center.x), f64::from(m.center.y))
        } else {
            DVec2::new(f64::from(player.x), f64::from(player.y))
        };
        self.initialized = true;
        self.dirty = true;
    }
}

#[derive(Component)]
struct RegionMapRoot;

#[derive(Component)]
struct RegionMapImage;

#[derive(Component)]
struct MapTitleText;

#[derive(Component)]
struct MapSubtitleText;

#[derive(Component)]
struct InspectorTitleText;

#[derive(Component)]
struct InspectorBodyText;

#[derive(Component)]
struct LegendTitleText;

#[derive(Component)]
struct LegendBodyText;

#[derive(Component)]
struct ScaleBarFill;

#[derive(Component)]
struct ScaleBarLabel;

#[derive(Component)]
struct CompassMiniHudRoot;

#[derive(Component)]
struct CompassMiniHudText;

#[derive(Component)]
struct CompassRoseChip;

#[derive(Component)]
pub(crate) struct HorizonBearingStripRoot;

#[derive(Component)]
struct HorizonBearingTapeText;

#[derive(Component)]
struct HorizonBearingTargetText;

#[derive(Component)]
pub(crate) struct HorizonBeaconHudRoot;

#[derive(Component)]
struct HorizonBeaconHudText;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum LayerToggle {
    Roads,
    Chords,
    Rivers,
    LandUse,
    Pois,
    Sites,
    Heatmap,
    Trajectory,
    SupplyDemand,
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum MapAction {
    Zoom(u8),
    FocusMetro,
    FocusPlayer,
    PinRoute,
    FastTravel,
    Close,
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct RegionMapHudSet;

pub struct RegionMapPlugin;

impl Plugin for RegionMapPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RegionMapLaunch>()
            .init_resource::<RegionMapState>()
            .init_resource::<HorizonNavState>()
            .add_systems(Startup, setup_region_map_ui)
            .add_systems(
                Update,
                (
                    map_controls(),
                    sync_and_render_region_map,
                    sync_worldview_compass_mini_hud,
                    sync_horizon_bearing_and_beacon,
                )
                    .chain()
                    .in_set(RegionMapHudSet)
                    .in_set(crate::SimSet::Hud)
                    .after(crate::hud::interact::InteractHudSet)
                    .run_if(resource_exists::<Expedition>),
            );
    }
}

// Shortcuts and pointer input share the same buttons. Mount them before
// the first open frame consumes either kind of input.
fn map_controls() -> bevy::ecs::schedule::ScheduleConfigs<bevy::ecs::system::ScheduleSystem> {
    (
        mount_region_map.run_if(hud::needs_panel::<RegionMapState, RegionMapRoot>(|s| {
            s.open
        })),
        handle_map_hotkey_and_nav,
        handle_map_buttons,
    )
        .chain()
}

/// Returns `true` when the regional slippy map overlay is active (lets gameplay pause zoom/keys).
pub fn is_open(state: Option<&RegionMapState>) -> bool {
    state.is_some_and(|s| s.open)
}

/// Shared `[M]` handler invoked from `lib.rs` so `Shift+M` preserves legacy 3D street overview zoom.
pub fn handle_m_key(
    keys: &ButtonInput<KeyCode>,
    expedition: &mut Expedition,
    map_state: Option<&mut RegionMapState>,
) {
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    if !shift
        && matches!(expedition.world.worldgen(), WorldSource::Region(_))
        && let Some(state) = map_state
    {
        state.open = !state.open;
        if state.open {
            if let WorldSource::Region(region) = expedition.world.worldgen()
                && !state.initialized
            {
                state.initialize_for_region(region, expedition.world.player(), state.zoom_tier);
            }
            state.dirty = true;
        }
        return;
    }
    expedition.zoom = if expedition.zoom > 1.65 {
        STANDARD_ZOOM
    } else {
        OVERVIEW_ZOOM
    };
}

fn chip_bg(active: bool) -> Color {
    if active {
        Color::srgba(0.10, 0.45, 0.91, 0.96)
    } else {
        Color::srgba(1.0, 1.0, 1.0, 0.94)
    }
}

fn chip_ink(active: bool) -> Color {
    if active {
        Color::WHITE
    } else {
        Color::srgb(0.14, 0.19, 0.26)
    }
}

fn card_bg() -> BackgroundColor {
    BackgroundColor(Color::srgba(0.99, 0.99, 1.0, 0.94))
}

fn card_outline() -> BorderColor {
    BorderColor::all(Color::srgba(0.12, 0.18, 0.26, 0.18))
}

fn mount_region_map(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut state: ResMut<RegionMapState>,
) {
    let blank = vec![220u8; TEX_W * TEX_H * 4];
    let img = Image::new(
        Extent3d {
            width: TEX_W as u32,
            height: TEX_H as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        blank,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    let handle = images.add(img);
    state.image = Some(handle.clone());

    let ink = Color::srgb(0.11, 0.16, 0.23);
    let muted = Color::srgb(0.35, 0.42, 0.51);

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(Color::srgb(0.84, 0.88, 0.91)),
            GlobalZIndex(hud::layers::Z_REGION_MAP),
            hud::PanelTransition::new(state.open),
            if state.open {
                Visibility::Visible
            } else {
                Visibility::Hidden
            },
            RegionMapRoot,
        ))
        .with_children(|root| {
            // Full-bleed aspect-matched cartographic raster tile.
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0),
                    top: px(0),
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                ImageNode::new(handle),
                RegionMapImage,
            ));

            // Floating top-left title & layer filter chip rail (Google Maps style).
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(18),
                    top: px(16),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(8),
                    ..default()
                },
            ))
            .with_children(|col| {
                col.spawn((
                    Node {
                        padding: UiRect::axes(px(16), px(10)),
                        border: UiRect::all(px(1)),
                        border_radius: BorderRadius::all(px(12)),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(2),
                        ..default()
                    },
                    card_bg(),
                    card_outline(),
                    hud::card_shadow(),
                ))
                .with_children(|hdr| {
                    hdr.spawn((hud::label("REGIONAL ATLAS", 15.0, ink), MapTitleText));
                    hdr.spawn((
                        hud::label(ZOOM_LABELS[0], 12.0, muted),
                        MapSubtitleText,
                    ));
                });

                col.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: px(6),
                    row_gap: px(6),
                    ..default()
                })
                .with_children(|row| {
                    for (toggle, caption) in [
                        (LayerToggle::Roads, "Roads"),
                        (LayerToggle::Chords, "Chords"),
                        (LayerToggle::Rivers, "Rivers"),
                        (LayerToggle::LandUse, "Terrain"),
                        (LayerToggle::Pois, "POIs [O]"),
                        (LayerToggle::Sites, "Landmarks [G]"),
                        (LayerToggle::Heatmap, "Sample [H]"),
                        (LayerToggle::Trajectory, "Trajectory [Y]"),
                        (LayerToggle::SupplyDemand, "Supply & Labor [S]"),
                    ] {
                        row.spawn((
                            Node {
                                min_width: px(hud::MIN_TOUCH_TARGET_PX),
                                min_height: px(hud::MIN_TOUCH_TARGET_PX),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                padding: UiRect::axes(px(12), px(10)),
                                border: UiRect::all(px(1)),
                                border_radius: BorderRadius::all(px(999)),
                                ..default()
                            },
                            BackgroundColor(chip_bg(true)),
                            card_outline(),
                            hud::focus_ring_with_color(false, hud::FOCUS_RING_LIGHT_SURFACE_COLOR),
                            toggle,
                        ))
                        .with_children(|btn| {
                            btn.spawn(hud::label(caption, 12.0, chip_ink(true)));
                        });
                    }
                });
            });

            // Floating top-right zoom tier pills, focus jump buttons & compass rose chip.
            root.spawn(Node {
                position_type: PositionType::Absolute,
                right: px(18),
                top: px(16),
                flex_direction: FlexDirection::Row,
                column_gap: px(6),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|row| {
                for (action, caption) in [
                    (MapAction::Zoom(0), "Z1"),
                    (MapAction::Zoom(1), "Z2"),
                    (MapAction::Zoom(2), "Z3"),
                    (MapAction::Zoom(3), "Z4"),
                    (MapAction::FocusMetro, "Metro"),
                    (MapAction::FocusPlayer, "Player"),
                    (MapAction::PinRoute, "Pin & Route [P]"),
                    (MapAction::FastTravel, "Teleport [Enter]"),
                    (MapAction::Close, "Close [M]"),
                ] {
                    let active_zoom = matches!(action, MapAction::Zoom(z) if z == state.zoom_tier);
                    row.spawn((
                        Node {
                            min_width: px(hud::MIN_TOUCH_TARGET_PX),
                            min_height: px(hud::MIN_TOUCH_TARGET_PX),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            padding: UiRect::axes(px(12), px(10)),
                            border: UiRect::all(px(1)),
                            border_radius: BorderRadius::all(px(8)),
                            ..default()
                        },
                        BackgroundColor(chip_bg(active_zoom)),
                        card_outline(),
                        hud::focus_ring_with_color(
                            active_zoom,
                            hud::FOCUS_RING_LIGHT_SURFACE_COLOR,
                        ),
                        hud::card_shadow(),
                        action,
                    ))
                    .with_children(|btn| {
                        btn.spawn(hud::label(caption, 12.0, chip_ink(active_zoom)));
                    });
                }
                row.spawn((
                    Node {
                        width: px(hud::MIN_TOUCH_TARGET_PX),
                        height: px(hud::MIN_TOUCH_TARGET_PX),
                        min_width: px(hud::MIN_TOUCH_TARGET_PX),
                        min_height: px(hud::MIN_TOUCH_TARGET_PX),
                        border: UiRect::all(px(1)),
                        border_radius: BorderRadius::all(px(999)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.11, 0.16, 0.23, 0.92)),
                    BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.65)),
                    CompassRoseChip,
                ))
                .with_children(|n| {
                    n.spawn(hud::label("N", 13.0, Color::srgb(0.99, 0.84, 0.42)));
                });
            });

            // Floating bottom-left Settlement Inspector side card.
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(18),
                    bottom: px(18),
                    width: px(340),
                    padding: UiRect::all(px(14)),
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(12)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(5),
                    ..default()
                },
                card_bg(),
                card_outline(),
                hud::card_shadow(),
            ))
            .with_children(|card| {
                card.spawn((
                    hud::label("SETTLEMENT INSPECTOR", 13.0, Color::srgb(0.66, 0.11, 0.15)),
                    InspectorTitleText,
                ));
                card.spawn((
                    hud::label("Click any city or town pin to inspect profile.", 11.5, ink),
                    InspectorBodyText,
                ));
            });

            // Floating bottom-right legend + dynamic metric scale bar.
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    right: px(18),
                    bottom: px(18),
                    width: px(318),
                    padding: UiRect::all(px(13)),
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(12)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(6),
                    ..default()
                },
                card_bg(),
                card_outline(),
                hud::card_shadow(),
            ))
            .with_children(|card| {
                card.spawn((hud::label("MAP LEGEND", 12.0, ink), LegendTitleText));
                card.spawn((
                    hud::label(
                        "Amber: Highway   Yellow: Collector\nTeal: v8a Gravity Chord   Blue: Water\nSage: Wetland   Green: Woodland\nCrimson: Metro   Coral: Regional\nCyan Pin: Player   Violet: v9a Venue\nEmerald: 3rd Place   Gold: Megaproject",
                        10.8,
                        muted,
                    ),
                    LegendBodyText,
                ));
                card.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(8),
                    margin: UiRect::top(px(2)),
                    ..default()
                })
                .with_children(|srow| {
                    srow.spawn((
                        Node {
                            width: px(96),
                            height: px(6),
                            border: UiRect {
                                left: px(2),
                                right: px(2),
                                bottom: px(2),
                                top: px(0),
                            },
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.11, 0.16, 0.23, 0.14)),
                        BorderColor::all(ink),
                        ScaleBarFill,
                    ));
                    srow.spawn((hud::label("100 km", 11.0, ink), ScaleBarLabel));
                });
                card.spawn(hud::label(
                    "Drag/Arrows: Pan | Scroll: Zoom | [Y] Traj | [S] Supply & Labor | [P] Pin | Enter: Travel",
                    9.4,
                    muted,
                ));
            });
        });
}

fn setup_region_map_ui(
    mut commands: Commands,
    launch: Res<RegionMapLaunch>,
    mut state: ResMut<RegionMapState>,
) {
    state.open = launch.open_on_start;
    state.zoom_tier = launch.zoom_tier.min(3);
    state.dirty = true;

    // Sleek top-center Horizon Bearing Strip (cardinal ticks + pinned landmark chevron + km->m countdown).
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(372),
                right: px(314),
                top: px(14),
                justify_content: JustifyContent::Center,
                ..default()
            },
            GlobalZIndex(hud::layers::Z_COMPASS_MINI),
            Visibility::Hidden,
            HorizonBearingStripRoot,
        ))
        .with_children(|wrap| {
            wrap.spawn((
                Node {
                    padding: UiRect::axes(px(14), px(6)),
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(10)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: px(2),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.055, 0.082, 0.118, 0.86)),
                BorderColor::all(Color::srgba(0.42, 0.84, 0.96, 0.45)),
                hud::card_shadow(),
            ))
            .with_children(|c| {
                c.spawn((
                    hud::label(
                        "[ . . . N . . . NE . . . E . . . ]",
                        11.5,
                        Color::srgb(0.86, 0.94, 0.98),
                    ),
                    HorizonBearingTapeText,
                ));
                c.spawn((
                    hud::label(
                        "HORIZON BEARING  |  [T] Sight Landmark  |  [M] Pin & Route",
                        10.5,
                        Color::srgb(0.98, 0.82, 0.40),
                    ),
                    HorizonBearingTargetText,
                ));
            });
        });

    // Diegetic screen-space projected 3D Horizon Beacon pill for pinned landmarks.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(640),
                top: px(160),
                max_width: px(280),
                padding: UiRect::axes(px(10), px(4)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(999)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.06, 0.09, 0.13, 0.82)),
            BorderColor::all(Color::srgba(0.98, 0.80, 0.36, 0.78)),
            GlobalZIndex(hud::layers::Z_COMPASS_MINI),
            Visibility::Hidden,
            HorizonBeaconHudRoot,
        ))
        .with_children(|pill| {
            pill.spawn((
                hud::label("PIN", 11.0, Color::srgb(1.0, 0.88, 0.52)),
                HorizonBeaconHudText,
            ));
        });

    // Leave room for a clock that wraps at smaller output sizes.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(372),
                right: px(314),
                top: px(86),
                justify_content: JustifyContent::Center,
                ..default()
            },
            GlobalZIndex(hud::layers::Z_COMPASS_MINI),
            Visibility::Hidden,
            CompassMiniHudRoot,
        ))
        .with_children(|wrap| {
            wrap.spawn((
                Node {
                    padding: UiRect::axes(px(12), px(6)),
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(10)),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(2),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.06, 0.09, 0.13, 0.84)),
                BorderColor::all(Color::srgba(0.92, 0.78, 0.44, 0.42)),
            ))
            .with_children(|c| {
                c.spawn((
                    hud::label(
                        "WORLDVIEW COMPASS | [M] Atlas | [Shift+N] Hide",
                        11.0,
                        Color::srgb(0.94, 0.96, 0.98),
                    ),
                    CompassMiniHudText,
                ));
            });
        });
}

/// Use a small ground search near an actual generated destination. A blocked site
/// stays unavailable instead of silently landing in another district.
fn try_fast_travel_to(expedition: &mut Expedition, target: Point, label: &str) -> Option<Point> {
    if !expedition.world.activity().is_free() {
        expedition.status = "Finish the current activity before traveling.".into();
        return None;
    }
    let mut best = None;
    for r in 0_i32..=6 {
        for dy in -r..=r {
            for dx in -r..=r {
                if r > 0 && dx.abs() != r && dy.abs() != r {
                    continue;
                }
                let cand = Point::new(target.x + dx, target.y + dy);
                if expedition.world.teleport_to_storey(StoreyPosition {
                    point: cand,
                    level: 0,
                }) {
                    best = Some(cand);
                    break;
                }
            }
            if best.is_some() {
                break;
            }
        }
        if best.is_some() {
            break;
        }
    }
    if let Some(dest) = best {
        expedition.path.clear();
        expedition.visited.clear();
        expedition.visited.insert(dest.chunk());
        expedition.camera_snap = true;
        expedition.status = format!("Fast-traveled via [M] Worldview Atlas to {label}");
    } else {
        expedition.status = format!("No clear landing near {label}.");
    }
    best
}

fn handle_map_hotkey_and_nav(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut wheel: MessageReader<MouseWheel>,
    windows: Query<&Window>,
    mut expedition: ResMut<Expedition>,
    mut horizon_nav: Option<ResMut<HorizonNavState>>,
    mut state: ResMut<RegionMapState>,
) {
    if !state.open {
        // Plain N belongs to the nearby-person panel whenever it has a
        // selection. Preserve the old single key when there is no one nearby.
        if keys.just_pressed(KeyCode::KeyN)
            && !crate::shop_encounter::in_shop(&expedition)
            && !crate::shop_encounter::performing(&expedition)
            && (keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight])
                || expedition
                    .world
                    .nearby_interactable_npcs(crate::hud::interact::INTERACT_RADIUS_M)
                    .is_empty())
        {
            state.show_mini_compass = !state.show_mini_compass;
        }
        state.dragging = false;
        state.last_cursor = None;
        return;
    }
    if state.zoom_tier == 3
        || (state.show_heatmap && state.zoom_tier >= 1)
        || state.show_trajectory
        || state.show_supply_demand
    {
        state.z4_refresh_accum_s += time.delta_secs();
        if state.z4_refresh_accum_s >= 0.78 {
            state.z4_refresh_accum_s = 0.0;
            state.refresh_sample = true;
        }
    }
    if keys.just_pressed(KeyCode::Escape) {
        state.open = false;
        return;
    }
    let WorldSource::Region(region) = expedition.world.worldgen() else {
        return;
    };
    if !state.initialized {
        let z = state.zoom_tier;
        state.initialize_for_region(region, expedition.world.player(), z);
    }

    let mut wheel_delta = 0.0f32;
    for ev in wheel.read() {
        wheel_delta += ev.y;
    }
    let key_zoom_in = keys.just_pressed(KeyCode::Equal) || keys.just_pressed(KeyCode::NumpadAdd);
    let key_zoom_out =
        keys.just_pressed(KeyCode::Minus) || keys.just_pressed(KeyCode::NumpadSubtract);
    if wheel_delta.abs() > 0.01 {
        let factor = if wheel_delta > 0.0 { 0.84 } else { 1.19 };
        state.zoom_fine_scale *= factor;
        if state.zoom_fine_scale < 0.65 && state.zoom_tier < 3 {
            let was_state = state.zoom_tier == 0;
            state.zoom_tier += 1;
            state.zoom_fine_scale = 1.0;
            if was_state
                && let Some(sel) = state.selected_settlement
                && let Some(s) = region.atlas().settlements().iter().find(|s| s.id == sel)
            {
                state.center_m = DVec2::new(f64::from(s.center.x), f64::from(s.center.y));
            }
        } else if state.zoom_fine_scale > 1.55 && state.zoom_tier > 0 {
            state.zoom_tier -= 1;
            state.zoom_fine_scale = 1.0;
        } else {
            state.zoom_fine_scale = state.zoom_fine_scale.clamp(0.60, 1.65);
        }
        state.clamp_center();
        state.dirty = true;
    } else if key_zoom_in && state.zoom_tier < 3 {
        let was_state = state.zoom_tier == 0;
        state.zoom_tier += 1;
        state.zoom_fine_scale = 1.0;
        if was_state
            && let Some(sel) = state.selected_settlement
            && let Some(s) = region.atlas().settlements().iter().find(|s| s.id == sel)
        {
            state.center_m = DVec2::new(f64::from(s.center.x), f64::from(s.center.y));
        }
        state.clamp_center();
        state.dirty = true;
    } else if key_zoom_out && state.zoom_tier > 0 {
        state.zoom_tier -= 1;
        state.zoom_fine_scale = 1.0;
        state.clamp_center();
        state.dirty = true;
    }

    let span_y = ZOOM_SPAN_Y_M[state.zoom_tier as usize];
    let pan_step = span_y * 0.14;
    let mut pan = DVec2::ZERO;
    if keys.just_pressed(KeyCode::KeyA) || keys.just_pressed(KeyCode::ArrowLeft) {
        pan.x -= pan_step;
    }
    if keys.just_pressed(KeyCode::KeyD) || keys.just_pressed(KeyCode::ArrowRight) {
        pan.x += pan_step;
    }
    if keys.just_pressed(KeyCode::KeyW) || keys.just_pressed(KeyCode::ArrowUp) {
        pan.y -= pan_step;
    }
    // `[S]` is bound to the Supply/Demand overlay chip; ArrowDown and LMB drag pan South.
    if keys.just_pressed(KeyCode::ArrowDown) {
        pan.y += pan_step;
    }
    if pan != DVec2::ZERO {
        state.center_m += pan;
        state.clamp_center();
        state.dirty = true;
    }

    let Ok(win) = windows.single() else {
        return;
    };
    let cursor = win.cursor_position();
    // Right-Click on `[M]` Regional Atlas: immediately Pin & Route the hovered landmark,
    // settlement, or custom map coordinate without teleporting!
    if mouse.just_pressed(MouseButton::Right)
        && let Some(pos) = cursor
        && pos.y > 92.0
    {
        let (win_w, win_h) = (win.width().max(1.0) as f64, win.height().max(1.0) as f64);
        let (x0, y0, x1, y1) = state.bbox();
        let wx = x0 + f64::from(pos.x) / win_w * (x1 - x0);
        let wy = y0 + f64::from(pos.y) / win_h * (y1 - y0);
        let distance = |p: Point| {
            let dx = (f64::from(p.x) - wx) * win_w / (x1 - x0);
            let dy = (f64::from(p.y) - wy) * win_h / (y1 - y0);
            dx.hypot(dy)
        };
        let site = state
            .show_sites
            .then(|| {
                destinations(region)
                    .map(|site| {
                        let d = distance(site.point);
                        (site, d)
                    })
                    .filter(|(_, d)| *d <= 16.0)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
            })
            .flatten();
        let settlement = region
            .atlas()
            .settlements()
            .iter()
            .map(|s| (s, distance(s.center)))
            .filter(|(_, d)| *d <= 16.0)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        state.selected_site = None;
        state.selected_settlement = None;
        let pin = if let Some((site, _)) =
            site.filter(|(_, d)| settlement.is_none_or(|(_, other)| *d <= other))
        {
            state.selected_site = Some(site.key);
            let Some(pin) = site.pin(region) else {
                return;
            };
            pin
        } else if let Some((s, _)) = settlement {
            state.selected_settlement = Some(s.id);
            let elev = region.height_cm(s.center) as f32 * 0.01;
            PinnedLandmark {
                id: None,
                kind: Some(LandmarkKind::SettlementCenter),
                title: format!("{:?} #{}", s.kind, s.id),
                anchor: s.center,
                arrival_portal: s.center,
                elevation_m: elev,
                silhouette_height_m: match s.kind {
                    SettlementKind::Metro => 64.0,
                    SettlementKind::Regional => 28.0,
                    SettlementKind::Town => 18.0,
                    SettlementKind::Village => 10.0,
                },
            }
        } else {
            let pt = Point::new(wx.round() as i32, wy.round() as i32);
            let elev = region.height_cm(pt) as f32 * 0.01;
            PinnedLandmark {
                id: None,
                kind: None,
                title: format!("Waypoint ({:.1}, {:.1}) km", wx / 1000.0, wy / 1000.0),
                anchor: pt,
                arrival_portal: pt,
                elevation_m: elev,
                silhouette_height_m: 14.0,
            }
        };
        if let Some(nav) = horizon_nav.as_deref_mut() {
            let _ = crate::pin_landmark_and_route(&mut expedition, nav, pin, true);
        }
        state.dirty = true;
        return;
    }
    if mouse.just_pressed(MouseButton::Left) {
        state.dragging = true;
        state.drag_moved = 0.0;
        state.last_cursor = cursor;
    } else if mouse.pressed(MouseButton::Left) && state.dragging {
        if let (Some(prev), Some(curr)) = (state.last_cursor, cursor) {
            let delta = curr - prev;
            state.drag_moved += delta.length();
            if delta.length_squared() >= 9.0 {
                let (win_w, win_h) = (win.width().max(1.0) as f64, win.height().max(1.0) as f64);
                let (x0, y0, x1, y1) = state.bbox();
                state.center_m.x -= f64::from(delta.x) * (x1 - x0) / win_w;
                state.center_m.y -= f64::from(delta.y) * (y1 - y0) / win_h;
                state.clamp_center();
                state.last_cursor = Some(curr);
                state.dirty = true;
            }
        }
    } else if mouse.just_released(MouseButton::Left) && state.dragging {
        state.dragging = false;
        if state.drag_moved < 6.0
            && let Some(pos) = cursor
            && pos.y > 92.0
        {
            let (win_w, win_h) = (win.width().max(1.0) as f64, win.height().max(1.0) as f64);
            let (x0, y0, x1, y1) = state.bbox();
            let wx = x0 + f64::from(pos.x) / win_w * (x1 - x0);
            let wy = y0 + f64::from(pos.y) / win_h * (y1 - y0);
            let shift_held = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
            let distance = |p: Point| {
                let dx = (f64::from(p.x) - wx) * win_w / (x1 - x0);
                let dy = (f64::from(p.y) - wy) * win_h / (y1 - y0);
                dx.hypot(dy)
            };
            let site = state
                .show_sites
                .then(|| {
                    destinations(region)
                        .map(|site| {
                            let d = distance(site.point);
                            (site, d)
                        })
                        .filter(|(_, d)| *d <= 12.0)
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                })
                .flatten();
            let settlement = region
                .atlas()
                .settlements()
                .iter()
                .map(|s| (s, distance(s.center)))
                .filter(|(_, d)| *d <= 12.0)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            state.selected_site = None;
            state.selected_settlement = None;
            state.dirty = true;
            let selected = if let Some((site, _)) =
                site.filter(|(_, d)| settlement.is_none_or(|(_, other)| *d <= other))
            {
                state.selected_site = Some(site.key);
                site.pin(region).map(|pin| (pin.arrival_portal, pin.title))
            } else if let Some((s, _)) = settlement {
                state.selected_settlement = Some(s.id);
                Some((s.center, format!("{:?} #{}", s.kind, s.id)))
            } else {
                None
            };
            if shift_held
                && let Some((target, label)) = selected
                && try_fast_travel_to(&mut expedition, target, &label).is_some()
            {
                state.last_fast_travel = Some(label);
                state.open = false;
            }
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn handle_map_buttons(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window>,
    mut expedition: ResMut<Expedition>,
    mut horizon_nav: Option<ResMut<HorizonNavState>>,
    mut state: ResMut<RegionMapState>,
    mut layer_q: Query<
        (
            &ComputedNode,
            &UiGlobalTransform,
            &LayerToggle,
            &mut BackgroundColor,
            &mut Outline,
            &Children,
        ),
        Without<MapAction>,
    >,
    mut action_q: Query<
        (&ComputedNode, &UiGlobalTransform, &MapAction, &mut Outline),
        Without<LayerToggle>,
    >,
    mut text_color_q: Query<&mut TextColor>,
) {
    if !state.open {
        return;
    }
    let click_phys = mouse
        .just_pressed(MouseButton::Left)
        .then(|| {
            windows
                .single()
                .ok()
                .and_then(|w| w.cursor_position().map(|p| p * w.scale_factor()))
        })
        .flatten();
    let toggle_hit = |state: &mut RegionMapState, toggle: LayerToggle| -> bool {
        match toggle {
            LayerToggle::Roads => {
                state.layers.roads = !state.layers.roads;
                state.layers.roads
            }
            LayerToggle::Chords => {
                state.layers.chords = !state.layers.chords;
                state.layers.chords
            }
            LayerToggle::Rivers => {
                state.layers.rivers = !state.layers.rivers;
                state.layers.rivers
            }
            LayerToggle::LandUse => {
                state.layers.land_use = !state.layers.land_use;
                state.layers.land_use
            }
            LayerToggle::Pois => {
                state.show_pois = !state.show_pois;
                state.show_pois
            }
            LayerToggle::Sites => {
                state.show_sites = !state.show_sites;
                if !state.show_sites {
                    state.selected_site = None;
                }
                state.show_sites
            }
            LayerToggle::Heatmap => {
                state.show_heatmap = !state.show_heatmap;
                state.show_heatmap
            }
            LayerToggle::Trajectory => {
                state.show_trajectory = !state.show_trajectory;
                state.show_trajectory
            }
            LayerToggle::SupplyDemand => {
                state.show_supply_demand = !state.show_supply_demand;
                state.show_supply_demand
            }
        }
    };
    for (node, tf, &toggle, mut bg, _outline, children) in &mut layer_q {
        let key_pressed = match toggle {
            LayerToggle::Roads => keys.just_pressed(KeyCode::KeyR),
            LayerToggle::Chords => keys.just_pressed(KeyCode::KeyC),
            LayerToggle::Rivers => keys.just_pressed(KeyCode::KeyV),
            LayerToggle::LandUse => keys.just_pressed(KeyCode::KeyT),
            LayerToggle::Pois => keys.just_pressed(KeyCode::KeyO),
            LayerToggle::Sites => keys.just_pressed(KeyCode::KeyG),
            LayerToggle::Heatmap => keys.just_pressed(KeyCode::KeyH),
            LayerToggle::Trajectory => keys.just_pressed(KeyCode::KeyY),
            LayerToggle::SupplyDemand => keys.just_pressed(KeyCode::KeyS),
        };
        let clicked = click_phys.is_some_and(|pt| node.contains_point(*tf, pt));
        if key_pressed || clicked {
            let active = toggle_hit(&mut state, toggle);
            bg.0 = chip_bg(active);
            for child in children.iter() {
                if let Ok(mut tc) = text_color_q.get_mut(child) {
                    tc.0 = chip_ink(active);
                }
            }
            state.focused_layer = Some(toggle);
            state.focused_action = None;
            state.dragging = false;
            state.dirty = true;
        }
    }
    let mut pending_fast_travel: Option<(Point, String)> = None;
    let mut pending_pin: Option<Option<PinnedLandmark>> = None;
    {
        let WorldSource::Region(region) = expedition.world.worldgen() else {
            return;
        };
        for (node, tf, &action, _outline) in &mut action_q {
            let key_pressed = match action {
                MapAction::Zoom(0) => keys.just_pressed(KeyCode::Digit1),
                MapAction::Zoom(1) => keys.just_pressed(KeyCode::Digit2),
                MapAction::Zoom(2) => keys.just_pressed(KeyCode::Digit3),
                MapAction::Zoom(3) => keys.just_pressed(KeyCode::Digit4),
                MapAction::FocusMetro => keys.just_pressed(KeyCode::Home),
                MapAction::FocusPlayer => keys.just_pressed(KeyCode::KeyF),
                MapAction::PinRoute => keys.just_pressed(KeyCode::KeyP),
                MapAction::FastTravel => {
                    keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter)
                }
                MapAction::Close | MapAction::Zoom(_) => false,
            };
            if !key_pressed && !click_phys.is_some_and(|pt| node.contains_point(*tf, pt)) {
                continue;
            }
            state.focused_action = Some(action);
            state.focused_layer = None;
            state.dragging = false;
            match action {
                MapAction::Zoom(z) => {
                    state.zoom_tier = z.min(3);
                    if z == 0 {
                        state.center_m = DVec2::new(
                            f64::from(REGION_MIN_X) + f64::from(REGION_WIDTH) * 0.5,
                            f64::from(REGION_MIN_Y) + f64::from(REGION_HEIGHT) * 0.5,
                        );
                    } else if let Some(sel) = state.selected_settlement
                        && let Some(s) = region.atlas().settlements().iter().find(|s| s.id == sel)
                    {
                        state.center_m = DVec2::new(f64::from(s.center.x), f64::from(s.center.y));
                    }
                    state.dirty = true;
                }
                MapAction::FocusMetro => {
                    if let Some(m) = region
                        .atlas()
                        .settlements()
                        .iter()
                        .find(|s| s.kind == SettlementKind::Metro)
                    {
                        state.center_m = DVec2::new(f64::from(m.center.x), f64::from(m.center.y));
                        state.selected_settlement = Some(m.id);
                        state.selected_site = None;
                        state.zoom_tier = state.zoom_tier.max(1);
                        state.dirty = true;
                    }
                }
                MapAction::FocusPlayer => {
                    state.selected_site = None;
                    state.selected_settlement = None;
                    let p = expedition.world.player();
                    state.center_m = DVec2::new(f64::from(p.x), f64::from(p.y));
                    state.zoom_tier = state.zoom_tier.max(2);
                    state.dirty = true;
                }
                MapAction::PinRoute => {
                    let chosen = if state.show_sites
                        && let Some(key) = state.selected_site
                        && let Some(site) = destinations(region).find(|site| site.key == key)
                    {
                        site.pin(region)
                    } else if let Some(sel_id) = state.selected_settlement
                        && let Some(s) =
                            region.atlas().settlements().iter().find(|s| s.id == sel_id)
                    {
                        let elev = region.height_cm(s.center) as f32 * 0.01;
                        Some(PinnedLandmark {
                            id: None,
                            kind: Some(LandmarkKind::SettlementCenter),
                            title: format!("{:?} #{}", s.kind, s.id),
                            anchor: s.center,
                            arrival_portal: s.center,
                            elevation_m: elev,
                            silhouette_height_m: match s.kind {
                                SettlementKind::Metro => 64.0,
                                SettlementKind::Regional => 28.0,
                                SettlementKind::Town => 18.0,
                                SettlementKind::Village => 10.0,
                            },
                        })
                    } else if horizon_nav
                        .as_deref()
                        .is_some_and(|n| n.pinned_landmark.is_some())
                    {
                        None
                    } else {
                        let p = expedition.world.player();
                        region
                            .nearest_horizon_site(p, 0)
                            .and_then(|l| region.landmark_destination(l.id))
                            .map(PinnedLandmark::from_regional)
                    };
                    if let Some(pin) = chosen {
                        let already_same = horizon_nav
                            .as_deref()
                            .and_then(|n| n.pinned_landmark.as_ref())
                            .is_some_and(|cur| cur.anchor == pin.anchor);
                        pending_pin = Some(if already_same { None } else { Some(pin) });
                    } else {
                        pending_pin = Some(None);
                    }
                    state.dirty = true;
                }
                MapAction::FastTravel => {
                    if state.show_sites
                        && let Some(key) = state.selected_site
                        && let Some(site) = destinations(region).find(|site| site.key == key)
                    {
                        pending_fast_travel =
                            site.pin(region).map(|pin| (pin.arrival_portal, pin.title));
                    } else if let Some(sel_id) = state.selected_settlement
                        && let Some(s) =
                            region.atlas().settlements().iter().find(|s| s.id == sel_id)
                    {
                        pending_fast_travel =
                            Some((s.center, format!("{:?} Center #{}", s.kind, s.id)));
                    }
                }
                MapAction::Close => {
                    state.open = false;
                }
            }
        }
    }
    for (_, _, &toggle, _, mut outline, _) in &mut layer_q {
        outline.set_if_neq(hud::focus_ring_with_color(
            state.focused_layer == Some(toggle),
            hud::FOCUS_RING_LIGHT_SURFACE_COLOR,
        ));
    }
    for (_, _, &action, mut outline) in &mut action_q {
        let focused = state.focused_action == Some(action)
            || (state.focused_action.is_none()
                && state.focused_layer.is_none()
                && matches!(action, MapAction::Zoom(z) if z == state.zoom_tier));
        outline.set_if_neq(hud::focus_ring_with_color(
            focused,
            hud::FOCUS_RING_LIGHT_SURFACE_COLOR,
        ));
    }
    if let Some(pin_action) = pending_pin
        && let Some(nav) = horizon_nav.as_deref_mut()
    {
        match pin_action {
            Some(pin) => {
                let _ = crate::pin_landmark_and_route(&mut expedition, nav, pin, true);
            }
            None => crate::clear_pinned_landmark(&mut expedition, nav),
        }
    }
    if let Some((pt, label)) = pending_fast_travel
        && try_fast_travel_to(&mut expedition, pt, &label).is_some()
    {
        state.last_fast_travel = Some(label);
        state.open = false;
    }
}

fn collect_pins(
    region: &RegionalWorld,
    state: &RegionMapState,
    player: Point,
    pinned: Option<&PinnedLandmark>,
    live_actor_pts: &[Point],
) -> Vec<MapPin> {
    let mut pins = Vec::new();
    if let Some(sel_id) = state.selected_settlement
        && let Some(s) = region.atlas().settlements().iter().find(|s| s.id == sel_id)
    {
        pins.push(MapPin {
            world_pos: s.center,
            color: [255, 232, 128],
            ring: [168, 28, 38],
            radius: if state.zoom_tier == 0 { 7 } else { 10 },
        });
    }
    if state.show_pois {
        for mv in region.modular_variants() {
            pins.push(MapPin {
                world_pos: Point::new((mv.min.x + mv.max.x) / 2, (mv.min.y + mv.max.y) / 2),
                color: [132, 62, 198],
                ring: [255, 255, 255],
                radius: 4,
            });
        }
        for vv in region.venues_v2() {
            pins.push(MapPin {
                world_pos: Point::new((vv.min.x + vv.max.x) / 2, (vv.min.y + vv.max.y) / 2),
                color: [132, 62, 198],
                ring: [255, 255, 255],
                radius: 4,
            });
        }
    }
    if state.show_sites {
        for site in destinations(region) {
            let selected = state.selected_site == Some(site.key);
            let is_pinned = pinned.is_some_and(|p| p.anchor == site.point);
            let color = match site.kind {
                Some(LandmarkKind::DowntownSkyline) => [246, 174, 45],
                Some(LandmarkKind::AlpineCitadel) => [168, 85, 247],
                Some(LandmarkKind::CableStayedCrossing | LandmarkKind::GrandCentralStation) => {
                    [245, 196, 48]
                }
                Some(LandmarkKind::FerryPier) => [34, 184, 207],
                Some(LandmarkKind::SurfaceRailStation) => [236, 98, 72],
                Some(LandmarkKind::AirTerminal) => [92, 148, 250],
                Some(LandmarkKind::SettlementCenter) | None => match site.key {
                    SiteKey::ThirdPlace(_) => [16, 152, 102],
                    SiteKey::Infrastructure(_) => [245, 196, 48],
                    SiteKey::Landmark(_) => [245, 196, 48],
                },
            };
            pins.push(MapPin {
                world_pos: site.point,
                color,
                ring: if is_pinned {
                    [56, 232, 248]
                } else if selected {
                    [255, 255, 255]
                } else {
                    [15, 23, 42]
                },
                radius: if is_pinned {
                    9
                } else if selected {
                    7
                } else if site.kind.is_some() {
                    5
                } else {
                    4
                },
            });
        }
    }
    if let Some(pin) = pinned {
        pins.push(MapPin {
            world_pos: pin.anchor,
            color: [255, 214, 72],
            ring: [56, 232, 248],
            radius: if state.zoom_tier == 0 { 7 } else { 9 },
        });
    }
    if state.zoom_tier == 3 {
        for &pt in live_actor_pts {
            pins.push(MapPin {
                world_pos: pt,
                color: [56, 239, 125],
                ring: [15, 23, 42],
                radius: 4,
            });
        }
    }
    // Live player beacon (drawn last on top).
    pins.push(MapPin {
        world_pos: player,
        color: [26, 115, 232],
        ring: [255, 255, 255],
        radius: if state.zoom_tier == 0 { 4 } else { 6 },
    });
    pins
}

#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
struct RegionMapTextQueries<'w, 's> {
    title_q: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<MapTitleText>,
            Without<MapSubtitleText>,
            Without<InspectorTitleText>,
            Without<InspectorBodyText>,
            Without<LegendTitleText>,
            Without<LegendBodyText>,
            Without<ScaleBarLabel>,
        ),
    >,
    sub_q: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<MapSubtitleText>,
            Without<MapTitleText>,
            Without<InspectorTitleText>,
            Without<InspectorBodyText>,
            Without<LegendTitleText>,
            Without<LegendBodyText>,
            Without<ScaleBarLabel>,
        ),
    >,
    insp_title_q: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<InspectorTitleText>,
            Without<MapTitleText>,
            Without<MapSubtitleText>,
            Without<InspectorBodyText>,
            Without<LegendTitleText>,
            Without<LegendBodyText>,
            Without<ScaleBarLabel>,
        ),
    >,
    insp_body_q: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<InspectorBodyText>,
            Without<MapTitleText>,
            Without<MapSubtitleText>,
            Without<InspectorTitleText>,
            Without<LegendTitleText>,
            Without<LegendBodyText>,
            Without<ScaleBarLabel>,
        ),
    >,
    leg_title_q: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<LegendTitleText>,
            Without<MapTitleText>,
            Without<MapSubtitleText>,
            Without<InspectorTitleText>,
            Without<InspectorBodyText>,
            Without<LegendBodyText>,
            Without<ScaleBarLabel>,
        ),
    >,
    leg_body_q: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<LegendBodyText>,
            Without<MapTitleText>,
            Without<MapSubtitleText>,
            Without<InspectorTitleText>,
            Without<InspectorBodyText>,
            Without<LegendTitleText>,
            Without<ScaleBarLabel>,
        ),
    >,
    scale_lbl_q: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<ScaleBarLabel>,
            Without<MapTitleText>,
            Without<MapSubtitleText>,
            Without<InspectorTitleText>,
            Without<InspectorBodyText>,
            Without<LegendTitleText>,
            Without<LegendBodyText>,
        ),
    >,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_and_render_region_map(
    expedition: Res<Expedition>,
    horizon_nav: Option<Res<HorizonNavState>>,
    life_hud: Option<Res<crate::life_sim_hud::LifeSimHudState>>,
    time: Option<Res<Time>>,
    accessibility: Option<Res<hud::AccessibilitySettings>>,
    windows: Query<&Window>,
    mut images: ResMut<Assets<Image>>,
    mut state: ResMut<RegionMapState>,
    mut root_vis: Query<
        (
            &mut Visibility,
            &mut hud::PanelTransition,
            &mut BackgroundColor,
        ),
        (With<RegionMapRoot>, Without<MapAction>),
    >,
    mut texts: RegionMapTextQueries,
    mut scale_bar_q: Query<&mut Node, With<ScaleBarFill>>,
    mut action_bg_q: Query<(&MapAction, &mut BackgroundColor, &Children), Without<RegionMapRoot>>,
    mut text_color_q: Query<&mut TextColor>,
) {
    let want_vis = if state.open {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    let dt = time.as_deref().map_or(0.0, Time::delta_secs);
    let reduce_motion = accessibility.as_deref().is_some_and(|a| a.reduce_motion);
    for (mut v, mut transition, mut bg) in &mut root_vis {
        if *v != want_vis {
            *v = want_vis;
        }
        let eased = transition.advance(state.open, dt, reduce_motion);
        bg.set_if_neq(BackgroundColor(Color::srgba(
            0.84,
            0.88,
            0.91,
            eased.clamp(0.05, 1.0),
        )));
    }
    let active_treaties_count = expedition.world.active_intertown_treaties().count();
    let embargoes = expedition.world.rival_guild_embargoes();
    let open_embargoes_count = embargoes.iter().filter(|e| !e.settled).count();
    let settled_embargoes_count = embargoes.len().saturating_sub(open_embargoes_count);
    let diplomacy_sig = (
        active_treaties_count,
        open_embargoes_count,
        settled_embargoes_count,
    );
    if state.open && state.last_diplomacy_sig != diplomacy_sig {
        state.dirty = true;
    }
    let pinned_ref = horizon_nav
        .as_deref()
        .and_then(|n| n.pinned_landmark.as_ref());
    let long_route_ref = horizon_nav.as_deref().and_then(|n| n.long_route.as_ref());
    let pin_sig = pinned_ref.map(|p| {
        let route_len =
            long_route_ref.map_or(expedition.path.len(), |lr| lr.macro_polyline().len());
        (p.anchor, route_len)
    });
    if state.open && state.last_pin_sig != pin_sig {
        state.dirty = true;
    }
    if !state.open || !(state.dirty || state.refresh_sample) {
        return;
    }
    let WorldSource::Region(region) = expedition.world.worldgen() else {
        return;
    };
    let player = expedition.world.player();
    if !state.initialized {
        let z = state.zoom_tier;
        state.initialize_for_region(region, player, z);
    }

    let (x0, y0, x1, y1) = state.bbox();
    let atlas = region.atlas();
    let up = region
        .features()
        .urban_planning_v1
        .then(|| region.urban_plan());
    let mut layers = state.layers;
    layers.county_grid = state.zoom_tier == 2;
    let live_actor_pts = sample_residents(
        expedition.world.agent_store(),
        expedition.world.observed_site_positions(),
        (x0, y0, x1, y1),
    );
    let inspected_traj_snap = if state.show_trajectory {
        let target_id = life_hud
            .as_deref()
            .and_then(|hud| {
                hud.inspected_agent_id.or_else(|| {
                    hud.inspected_stable_id
                        .and_then(|sid| expedition.world.agent_store().slot_for_stable_id(sid))
                })
            })
            .or_else(|| {
                let store = expedition.world.agent_store();
                store
                    .kinematics()
                    .iter()
                    .zip(store.warm())
                    .enumerate()
                    .find_map(|(slot, (k, w))| {
                        if slot > 0
                            && (k.flags & FLAG_ALIVE) != 0
                            && (w.flags & WARM_FLAG_INPUT_CONTROLLER) == 0
                            && w.stable_id != 0
                            && store
                                .trajectory_of(AgentId(slot as u32))
                                .is_some_and(|ring| !ring.is_empty())
                        {
                            Some(AgentId(slot as u32))
                        } else {
                            None
                        }
                    })
            });
        target_id.and_then(|id| expedition.world.inspected_agent_live_snapshot(id))
    } else {
        None
    };
    let supply_snap = state
        .show_supply_demand
        .then(|| expedition.world.world_supply_snapshot());
    let overlay_sig = (
        inspected_traj_snap.as_ref().map(|s| s.agent_id.0),
        inspected_traj_snap
            .as_ref()
            .map_or(0, |s| s.trajectory_24h.len()),
        supply_snap
            .as_ref()
            .map_or(0, |s| s.active_deliveries.len()),
        supply_snap.as_ref().map_or(0, |s| s.venues.len()),
        expedition.world.stock_revision() ^ supply_snap.as_ref().map_or(0, labor_overlay_hash),
    );
    state.refresh_sample = false;
    if !state.dirty
        && state.last_player == Some(player)
        && state.last_sample == live_actor_pts
        && state.last_overlay_sig == overlay_sig
    {
        return;
    }
    let pins = collect_pins(region, &state, player, pinned_ref, &live_actor_pts);
    let plan = region
        .non_grid_towns()
        .iter()
        .filter(|town| {
            let r = f64::from(town.radius_m);
            let (x, y) = (f64::from(town.center.x), f64::from(town.center.y));
            x + r >= x0 && x - r <= x1 && y + r >= y0 && y - r <= y1
        })
        .min_by(|a, b| {
            let distance = |p: Point| {
                (f64::from(p.x) - state.center_m.x).hypot(f64::from(p.y) - state.center_m.y)
            };
            distance(a.center).total_cmp(&distance(b.center))
        });
    let canvas = if state.zoom_tier == 3
        && let Some(town) = plan
    {
        render_town_z4(town, x0, y0, x1, y1, TEX_W, TEX_H, layers, &pins)
    } else {
        let mut base = render_region_bbox(atlas, up, x0, y0, x1, y1, TEX_W, TEX_H, layers, &pins);
        if state.zoom_tier == 2
            && layers.roads
            && let Some(town) = plan
        {
            overlay_town_arterials(&mut base, town, x0, y0, x1, y1);
        }
        base
    };

    let mut rgba = canvas.to_rgba();
    // Overlay active long-horizon or local route polyline directly on the `[M]` atlas.
    if let Some(route) = long_route_ref {
        let mut poly = Vec::with_capacity(route.macro_polyline().len() + 3);
        poly.push(player);
        let cursor = route.macro_cursor.min(route.macro_polyline().len());
        poly.extend_from_slice(&route.macro_polyline()[cursor..]);
        if poly.last().copied() != Some(route.goal) {
            poly.push(route.goal);
        }
        draw_route_polyline_rgba(&mut rgba, TEX_W, TEX_H, (x0, y0, x1, y1), &poly);
    } else if !expedition.path.is_empty() {
        let mut poly = Vec::with_capacity(expedition.path.len() + 1);
        poly.push(player);
        poly.extend(expedition.path.iter().copied());
        draw_route_polyline_rgba(&mut rgba, TEX_W, TEX_H, (x0, y0, x1, y1), &poly);
    } else if let Some(pin) = pinned_ref {
        draw_route_polyline_rgba(
            &mut rgba,
            TEX_W,
            TEX_H,
            (x0, y0, x1, y1),
            &[player, pin.arrival_portal],
        );
    }
    if state.show_heatmap && state.zoom_tier >= 1 {
        let rad = match state.zoom_tier {
            1 => 14,
            2 => 20,
            _ => 26,
        };
        blend_observed_density(
            &mut rgba,
            TEX_W,
            TEX_H,
            (x0, y0, x1, y1),
            &live_actor_pts,
            rad,
        );
    }
    if let Some(ref supply) = supply_snap {
        draw_supply_demand_rgba(&mut rgba, TEX_W, TEX_H, (x0, y0, x1, y1), supply);
    }
    if let Some(ref snap) = inspected_traj_snap {
        draw_npc_trajectory_rgba(
            &mut rgba,
            TEX_W,
            TEX_H,
            (x0, y0, x1, y1),
            &snap.trajectory_24h,
            snap.home_point,
            snap.workplace_point,
            snap.third_place_point,
        );
    }

    if let Some(handle) = &state.image
        && let Some(mut img) = images.get_mut(handle)
    {
        img.data = Some(rgba);
    }

    let mode = if atlas.is_macro_v2() {
        "MACRO V2 (v8f)"
    } else if atlas.is_pcg_v2() {
        "PCG V2 (v300)"
    } else {
        "CLASSIC ATLAS"
    };
    let z = state.zoom_tier.min(3) as usize;
    if let Ok(mut t) = texts.title_q.single_mut() {
        t.0 = format!("REGIONAL ATLAS  |  SEED {}  |  {mode}", atlas.seed());
    }
    if let Ok(mut t) = texts.sub_q.single_mut() {
        t.0 = format!(
            "{}  |  Center ({:.1}, {:.1}) km",
            ZOOM_LABELS[z],
            state.center_m.x / 1000.0,
            state.center_m.y / 1000.0,
        );
    }
    for (act, mut bg, children) in &mut action_bg_q {
        if let MapAction::Zoom(tz) = *act {
            let active = tz == state.zoom_tier;
            bg.0 = chip_bg(active);
            for child in children.iter() {
                if let Ok(mut tc) = text_color_q.get_mut(child) {
                    tc.0 = chip_ink(active);
                }
            }
        }
    }

    let inland_lakes = atlas
        .inland_water_bodies()
        .iter()
        .filter(|b| b.kind != WaterBodyKind::Wetland)
        .count();
    let selected = state
        .selected_site
        .and_then(|key| destinations(region).find(|site| site.key == key));
    let settlement = state
        .selected_settlement
        .and_then(|id| atlas.settlements().iter().find(|s| s.id == id));
    if let Ok(mut title) = texts.insp_title_q.single_mut() {
        title.0 = if let Some(site) = selected.as_ref() {
            site.label.to_owned()
        } else if let Some(s) = settlement {
            format!("{:?} #{}", s.kind, s.id)
        } else if let Some(pin) = pinned_ref {
            format!("Pinned: {}", pin.title)
        } else {
            "Region overview".into()
        }
    }
    if let Ok(mut t) = texts.insp_body_q.single_mut() {
        let mut body = String::new();
        if let Some(site) = selected.as_ref() {
            let dist_m =
                f64::from(site.point.x - player.x).hypot(f64::from(site.point.y - player.y));
            let access = if site.road_connected(region) {
                "Road"
            } else {
                "Scenic"
            };
            body.push_str(&format!(
                "({:.1}, {:.1}) km  |  {} ({access})  |  [P] Pin & Route  [Enter] Teleport\n",
                f64::from(site.point.x) / 1000.0,
                f64::from(site.point.y) / 1000.0,
                format_horizon_distance(dist_m),
            ));
        } else if let Some(s) = settlement {
            let point = s.center;
            let dist_m = f64::from(point.x - player.x).hypot(f64::from(point.y - player.y));
            body.push_str(&format!(
                "({:.1}, {:.1}) km  |  {}  |  [P] Pin & Route  [Enter] Teleport\n",
                f64::from(point.x) / 1000.0,
                f64::from(point.y) / 1000.0,
                format_horizon_distance(dist_m),
            ));
        } else {
            body.push_str("Click landmark to inspect  |  Right-Click or [P] to Pin & Route\n");
        }
        if let Some(pin) = pinned_ref {
            let rem_m = long_route_ref.map_or_else(
                || f64::from(pin.anchor.x - player.x).hypot(f64::from(pin.anchor.y - player.y)),
                |lr| f64::from(lr.remaining_distance_m(player)),
            );
            let mode_lbl = long_route_ref.map_or("Direct", |lr| match lr.mode {
                sandbox_world::nav::LongRouteMode::Foot => "On Foot",
                sandbox_world::nav::LongRouteMode::Bicycle => "Bicycle",
                sandbox_world::nav::LongRouteMode::Car => "Car",
                sandbox_world::nav::LongRouteMode::Rv => "RV",
                sandbox_world::nav::LongRouteMode::Multimodal => "Multimodal",
            });
            body.push_str(&format!(
                "Active Pin: {} ({}, {mode_lbl})\n",
                pin.title,
                format_horizon_distance(rem_m),
            ));
        }
        if let Some(s) = settlement {
            if let Some(profile) = region.settlement_profile(s.id) {
                body.push_str(&format!(
                    "Planning population {}  |  {:?}\n",
                    profile.population, profile.economic_base
                ));
            }
            let town_id = s.id % (sandbox_world::intertown_v53::INTERTOWN_TOWN_COUNT as u32);
            let town_treaties = expedition
                .world
                .active_intertown_treaties()
                .filter(|t| t.town_a == town_id || t.town_b == town_id)
                .count();
            let town_embargoes = embargoes
                .iter()
                .filter(|e| !e.settled && (e.origin_town == town_id || e.target_town == town_id))
                .count();
            body.push_str(&format!(
                "Diplomacy (Town #{town_id}): {town_treaties} treaties  |  {town_embargoes} open embargoes  ([F12] Alt+T)\n"
            ));
        } else {
            body.push_str(&format!(
                "Diplomacy: {active_treaties_count} treaties  |  {open_embargoes_count} open, {settled_embargoes_count} settled embargoes  ([F12] Alt+T)\n"
            ));
        }
        body.push_str(&format!(
            "{} settlements  |  {} lakes  |  {} roads\n{} destinations  |  {} venues\n",
            atlas.settlements().len(),
            atlas.lakes().len() + inland_lakes,
            atlas.roads().len() + region.gravity_road_links().len(),
            destinations(region).count(),
            region.venues_v2().len() + region.modular_variants().len(),
        ));
        if let Some(ref snap) = inspected_traj_snap {
            body.push_str(&format!(
                "24h Trajectory [Y]: {} ({} pts | {} -> {})\n",
                snap.display_name,
                snap.trajectory_24h.len(),
                snap.current_desire_label,
                snap.current_atomic_label,
            ));
        }
        if let Some(ref supply) = supply_snap {
            body.push_str(&format_atlas_supply_and_labor(supply));
        }
        if live_actor_pts.is_empty() {
            body.push_str("No residents observed in this view");
        } else {
            body.push_str(&format!(
                "Residents sampled in view: {} (max {PIN_LIMIT})",
                live_actor_pts.len()
            ));
        }
        t.0 = body;
    }

    if let (Ok(mut lt), Ok(mut lb)) = (
        texts.leg_title_q.single_mut(),
        texts.leg_body_q.single_mut(),
    ) {
        if state.zoom_tier == 3 {
            lt.0 = "DISTRICT & LIVING LAYERS".into();
            lb.0 = "Amber: Arterial   Yellow: Collector\nPeach: Commercial   Blue: Civic\nGreen: Park   Grey: Residential\n[Y] Traj: Gold Home / Blue Work / Green Shop / Cyan WC\n[S] Supply & Labor: Arrows=Freight | Badges=Stock & Workforce\nBlue: Player   Shift+Click: Travel".into();
        } else {
            lt.0 = "REGIONAL ATLAS".into();
            lb.0 = "Amber: Highway   Teal: Gravity chord\nCrimson: Metro   Coral: Regional\nGold: Infrastructure   Emerald: Venue\n[Y] 24h NPC Trajectory   [S] Supply & Labor Dashboard\nBlue: Player   Shift+Click: Travel".into();
        }
    }

    let (bar_m, bar_label) = SCALE_BAR_M[z];
    let win_w = windows.single().map_or(1280.0, |w| w.width().max(320.0)) as f64;
    let bar_px = ((bar_m / (x1 - x0)) * win_w).clamp(36.0, 210.0) as f32;
    if let Ok(mut node) = scale_bar_q.single_mut() {
        node.width = px(bar_px);
    }
    if let Ok(mut lbl) = texts.scale_lbl_q.single_mut() {
        lbl.0 = bar_label.into();
    }

    state.last_player = Some(player);
    state.last_pin_sig = pin_sig;
    state.last_sample = live_actor_pts;
    state.last_diplomacy_sig = diplomacy_sig;
    state.last_overlay_sig = overlay_sig;
    state.dirty = false;
}

fn building_landmark_label(
    world: &sandbox_world::Sandbox,
    region: &RegionalWorld,
    building: &worldgen::BuildingPlan,
) -> String {
    use worldgen::{
        BuildingKind, OutpostKind,
        config::{CivicArchetypeKind, R2VenueKind},
        regional::{ShopGoods, TractShopKind},
    };
    match building.kind {
        BuildingKind::House => region
            .nts_micro_at_building(building.id)
            .map_or("Residence", |u| u.kind.title())
            .to_owned(),
        BuildingKind::Apartment => "Apartments".to_owned(),
        BuildingKind::Civic => {
            if let Some(r2) = region.building_r2_venue(building.id) {
                match r2 {
                    R2VenueKind::Gym => "Fitness gym",
                    R2VenueKind::SportsCourt => "Sports court",
                    R2VenueKind::KaraokeLounge => "Karaoke lounge",
                    R2VenueKind::Restaurant => "Neighborhood restaurant",
                    R2VenueKind::PartyHall => "Event & party hall",
                }
                .to_owned()
            } else if let Some(civic) = region.building_civic_archetype(building.id) {
                match civic {
                    CivicArchetypeKind::Supermarket => "Supermarket",
                    CivicArchetypeKind::School => "Public school",
                    CivicArchetypeKind::Church => "Neighborhood church",
                    CivicArchetypeKind::GasStation => "Service station",
                    CivicArchetypeKind::FireStation => "Fire station",
                    CivicArchetypeKind::Cemetery => "Cemetery grounds",
                    CivicArchetypeKind::Substation => "Power substation",
                }
                .to_owned()
            } else if let Some(tp) = region.third_place_at_building(building.id) {
                tp.kind.title().to_owned()
            } else if let Some(mv) = region.modular_variant_at_building(building.id) {
                mv.variant.title.clone()
            } else {
                match building.civic_venue() {
                    Some(worldgen::regional::CivicVenue::Bank) => "Neighborhood bank",
                    Some(worldgen::regional::CivicVenue::Cinema) => "Neighborhood cinema",
                    None => "Civic hall",
                }
                .to_owned()
            }
        }
        BuildingKind::Workshop => "Workshop".to_owned(),
        BuildingKind::Hotel => region
            .modular_variant_at_building(building.id)
            .map_or_else(|| "Hotel".to_owned(), |mv| mv.variant.title.clone()),
        BuildingKind::Hospital if building.is_outpatient_clinic() => "Outpatient clinic".to_owned(),
        BuildingKind::Hospital => "Community hospital".to_owned(),
        BuildingKind::Motel => "Motel".to_owned(),
        BuildingKind::Shop if building.is_pottery_shop() => "Pottery workshop".to_owned(),
        BuildingKind::Shop => {
            if let Some(tp) = region.third_place_at_building(building.id) {
                tp.kind.title().to_owned()
            } else if let Some(mv) = region.modular_variant_at_building(building.id) {
                mv.variant.title.clone()
            } else {
                match world.tract_shop_kind(building.id) {
                    Some(TractShopKind::Produce) => "Produce cooperative",
                    Some(TractShopKind::Stationery) => "Stationery & repair",
                    Some(TractShopKind::Hardware) => "Hardware & supplies",
                    None => match world.shop_goods_at(building.id) {
                        ShopGoods::Books => "Bookshop",
                        ShopGoods::Groceries => "Grocery",
                        ShopGoods::Clothing => "Clothing shop",
                        ShopGoods::Hardware => "Hardware shop",
                    },
                }
                .to_owned()
            }
        }
        BuildingKind::Outpost(OutpostKind::FieldStation) => "Field station".to_owned(),
        BuildingKind::Outpost(OutpostKind::Storehouse) => "Storehouse".to_owned(),
    }
}

/// Resolve the closest grounded named landmark (active building, local shop/venue/non-grid
/// building, transit stop, or settlement center) for the corner Compass Mini-HUD so players
/// standing inside/beside a shop, bus stop, or regional settlement never see
/// `"Near: No mapped destination"`.
pub(crate) fn nearest_compass_landmark(
    world: &sandbox_world::Sandbox,
    region: &RegionalWorld,
) -> Option<(String, f64, f64, f64)> {
    use worldgen::{
        config::{CivicArchetypeKind, R2VenueKind},
        regional::{BusStopKind, ParcelUse, VenueCategory},
    };
    let p = world.player();

    // If inside an active named building, report it immediately at 0 m.
    if let Some(building) = world.active_building_plan() {
        return Some((
            building_landmark_label(world, region, building),
            0.0,
            0.0,
            0.0,
        ));
    }

    enum Candidate<'a> {
        Named(&'a str),
        Building(worldgen::ChunkCoord, Point),
        Settlement(&'static str, u32),
    }
    use Candidate::Named;
    let mut best: Option<(Candidate<'_>, f64, f64, f64)> = None;
    let mut consider = |label, tx: f64, ty: f64| {
        let dx = tx - f64::from(p.x);
        let dy = ty - f64::from(p.y);
        let dist = dx.hypot(dy);
        if dist.is_finite() && best.as_ref().is_none_or(|b| dist < b.3) {
            best = Some((label, dx, dy, dist));
        }
    };

    // 1. Mapped regional third places & operational megaprojects.
    for site in destinations(region) {
        consider(
            Named(site.label),
            f64::from(site.point.x),
            f64::from(site.point.y),
        );
    }

    // 2. Named venues_v2, rotated urban ribbon interiors, transit stops, and airports.
    for v in region.venues_v2() {
        let lbl = match v.category {
            VenueCategory::R2(R2VenueKind::Gym) => "Fitness gym",
            VenueCategory::R2(R2VenueKind::SportsCourt) => "Sports court",
            VenueCategory::R2(R2VenueKind::KaraokeLounge) => "Karaoke lounge",
            VenueCategory::R2(R2VenueKind::Restaurant) => "Neighborhood restaurant",
            VenueCategory::R2(R2VenueKind::PartyHall) => "Event & party hall",
            VenueCategory::Civic(CivicArchetypeKind::Supermarket) => "Supermarket",
            VenueCategory::Civic(CivicArchetypeKind::School) => "Public school",
            VenueCategory::Civic(CivicArchetypeKind::Church) => "Neighborhood church",
            VenueCategory::Civic(CivicArchetypeKind::GasStation) => "Service station",
            VenueCategory::Civic(CivicArchetypeKind::FireStation) => "Fire station",
            VenueCategory::Civic(CivicArchetypeKind::Cemetery) => "Cemetery grounds",
            VenueCategory::Civic(CivicArchetypeKind::Substation) => "Power substation",
        };
        consider(Named(lbl), f64::from(v.id.x), f64::from(v.id.y));
    }
    for u in region.urban_ribbon_atlas().interiors() {
        consider(
            Named(u.archetype.label()),
            u.frame.obb.center[0],
            u.frame.obb.center[1],
        );
    }
    for line in region.bus_loops() {
        for stop in &line.stops {
            let lbl = match stop.kind {
                BusStopKind::Homes => "Neighborhood bus stop",
                BusStopKind::Fieldhouse => "Park Fieldhouse stop",
                BusStopKind::CommunityServices => "Community Services stop",
            };
            consider(
                Named(lbl),
                f64::from(stop.boarding.x),
                f64::from(stop.boarding.y),
            );
        }
    }
    for stop in region.surface_rail_stops() {
        consider(
            Named("Surface rail station"),
            f64::from(stop.id.x),
            f64::from(stop.id.y),
        );
    }
    for route in region.ferry_routes() {
        consider(
            Named("Ferry pier"),
            f64::from(route.pier_a.x),
            f64::from(route.pier_a.y),
        );
        if route.pier_b != route.pier_a {
            consider(
                Named("Ferry pier"),
                f64::from(route.pier_b.x),
                f64::from(route.pier_b.y),
            );
        }
    }
    for ap in region.airports() {
        consider(
            Named("Prairie Air Terminal"),
            f64::from(ap.id.x),
            f64::from(ap.id.y),
        );
    }

    // 3. Nearby chunk buildings (shops, clinics, hotels, non-grid storefronts) when standing right outside.
    let c = p.chunk();
    for dy in -1..=1 {
        for dx in -1..=1 {
            let cc = worldgen::ChunkCoord::new(c.x + dx, c.y + dy);
            for b in region.building_envelopes_in_chunk(cc) {
                if matches!(b.kind, worldgen::BuildingKind::House) {
                    continue;
                }
                consider(
                    Candidate::Building(cc, b.id),
                    f64::from(b.door.x),
                    f64::from(b.door.y),
                );
            }
            for ng in region.non_grid_buildings_in_chunk(cc) {
                let lbl = match ng.use_kind {
                    ParcelUse::Commercial => "Town storefront",
                    ParcelUse::Civic => "Civic hall",
                    ParcelUse::PocketPark => "Pocket park",
                    ParcelUse::Industrial => "Industrial works",
                    ParcelUse::Residential => continue,
                };
                consider(Named(lbl), ng.obb.center[0], ng.obb.center[1]);
            }
        }
    }

    // 4. Regional settlements (always present on any RegionalWorld as regional orientation fallback).
    if best.as_ref().is_none_or(|b| b.3 > 250.0) {
        for s in region.atlas().settlements() {
            let lbl = match s.kind {
                SettlementKind::Metro => "Metro center",
                SettlementKind::Regional => "Regional town",
                SettlementKind::Town => "Town center",
                SettlementKind::Village => "Village",
            };
            let dx = f64::from(s.center.x) - f64::from(p.x);
            let dy = f64::from(s.center.y) - f64::from(p.y);
            let dist = dx.hypot(dy);
            if dist.is_finite() && best.as_ref().is_none_or(|b| dist < b.3) {
                best = Some((Candidate::Settlement(lbl, s.id), dx, dy, dist));
            }
        }
    }

    let (candidate, dx, dy, distance) = best?;
    let label = match candidate {
        Named(label) => label.to_owned(),
        Candidate::Settlement(kind, id) => format!("{kind} #{id}"),
        Candidate::Building(chunk, id) => {
            // Shop stock, civic programs and fittings can affect the name.
            let building = region
                .buildings_in_chunk(chunk)
                .into_iter()
                .find(|b| b.id == id)?;
            building_landmark_label(world, region, &building)
        }
    };
    Some((label, dx, dy, distance))
}

type CompassCacheKey = (u64, Point, crate::CameraMode, Option<Point>, bool);

/// `v47` In-world corner Compass Mini-HUD visible whenever `[M]` is closed and HUD is unhidden.
fn sync_worldview_compass_mini_hud(
    expedition: Res<Expedition>,
    state: Res<RegionMapState>,
    hud_vis: Option<Res<hud::HudVisibility>>,
    hud_layout: Option<Res<hud::HudLayout>>,
    mut last_key: Local<Option<CompassCacheKey>>,
    mut root_q: Query<(&mut Visibility, &mut Node), With<CompassMiniHudRoot>>,
    mut text_q: Query<&mut Text, With<CompassMiniHudText>>,
) {
    let hud_visible = hud_vis.is_none_or(|v| v.0 != Visibility::Hidden);
    let show = !state.open
        && state.show_mini_compass
        && !crate::shop_encounter::in_shop(&expedition)
        && !crate::shop_encounter::performing(&expedition)
        && hud_visible
        && matches!(expedition.world.worldgen(), WorldSource::Region(_));
    let target_vis = if show {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for (mut v, mut node) in &mut root_q {
        v.set_if_neq(target_vis);
        if let Some(layout) = hud_layout.as_deref() {
            let safe_x = layout.safe_column_ui[0];
            let safe_w = layout.safe_column_ui[2];
            let desired_left = px(safe_x + (safe_w * 0.26).min(372.0));
            let desired_right = px(safe_x + (safe_w * 0.22).min(314.0));
            if node.left != desired_left {
                node.left = desired_left;
            }
            if node.right != desired_right {
                node.right = desired_right;
            }
        }
    }
    if !show {
        return;
    }
    let WorldSource::Region(region) = expedition.world.worldgen() else {
        return;
    };
    let p = expedition.world.player();
    let cache_key = (
        expedition.world.seed(),
        p,
        expedition.camera_mode,
        expedition.world.active_building_plan().map(|b| b.id),
        region.features().non_grid_towns,
    );
    if last_key.as_ref() == Some(&cache_key) {
        return;
    }
    *last_key = Some(cache_key);
    let nearest = nearest_compass_landmark(&expedition.world, region);
    let atlas_tag = if region.features().non_grid_towns {
        "v400"
    } else if region.atlas().is_macro_v2() || region.atlas().is_pcg_v2() {
        "v300"
    } else {
        "v215"
    };
    if let Ok(mut t) = text_q.single_mut() {
        let near_str = if let Some((lbl, dx, dy, dist)) = nearest {
            if dist < 1.0 {
                format!("{lbl} (here)")
            } else {
                let dir = compass_bearing_label(dx, dy);
                if dist >= 1000.0 {
                    format!("{lbl} {dir} {:.1}km", dist / 1000.0)
                } else {
                    format!("{lbl} {dir} {:.0}m", dist)
                }
            }
        } else {
            "Open country".to_owned()
        };
        let mode_badge = expedition.camera_mode.badge();
        t.0 = format!(
            "ATLAS {atlas_tag} | MODE: {mode_badge} | ({:.1}, {:.1}) km\nNear: {near_str} | [V] Mode [M] Map [Shift+N] Hide",
            f64::from(p.x) / 1000.0,
            f64::from(p.y) / 1000.0,
        );
    }
}

/// Clamp projected Horizon Beacon pill coordinates strictly inside the viewport (leaving full
/// right-edge margin for long landmark titles and keeping below both the Horizon Bearing Strip
/// and the centered `ATLAS` mode status pill).
pub fn clamp_horizon_beacon_screen_pos(
    vp: Vec2,
    ui_scale: f32,
    win_w: f32,
    win_h: f32,
    label_len: usize,
) -> (f32, f32) {
    let scale = ui_scale.max(0.5);
    let eff_w = (win_w / scale).max(320.0);
    let eff_h = (win_h / scale).max(240.0);
    let est_pill_w = (label_len as f32 * 7.8 + 28.0).clamp(180.0, 280.0);
    let max_x = (eff_w - 280.0).max(16.0);
    let x_ui = (vp.x / scale - est_pill_w * 0.5).clamp(16.0, max_x);
    let y_ui = (vp.y / scale - 22.0).clamp(158.0, (eff_h - 92.0).max(158.0));
    (x_ui, y_ui)
}

/// Sync the top-center Horizon Bearing Strip and diegetic projected 3D Horizon Beacon pill,
/// honoring `HudVisibility` (`F2`), `hud::layers`, and `HudLayout`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_horizon_bearing_and_beacon(
    expedition: Res<Expedition>,
    horizon_nav: Option<Res<HorizonNavState>>,
    state: Res<RegionMapState>,
    hud_vis: Option<Res<hud::HudVisibility>>,
    hud_layout: Option<Res<hud::HudLayout>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut strip_q: Query<
        (&mut Visibility, &mut Node),
        (
            With<HorizonBearingStripRoot>,
            Without<HorizonBeaconHudRoot>,
            Without<CompassMiniHudRoot>,
        ),
    >,
    mut tape_q: Query<
        &mut Text,
        (
            With<HorizonBearingTapeText>,
            Without<HorizonBearingTargetText>,
            Without<HorizonBeaconHudText>,
        ),
    >,
    mut target_q: Query<
        &mut Text,
        (
            With<HorizonBearingTargetText>,
            Without<HorizonBearingTapeText>,
            Without<HorizonBeaconHudText>,
        ),
    >,
    mut beacon_q: Query<
        (&mut Visibility, &mut Node),
        (
            With<HorizonBeaconHudRoot>,
            Without<HorizonBearingStripRoot>,
            Without<CompassMiniHudRoot>,
        ),
    >,
    mut beacon_txt_q: Query<
        &mut Text,
        (
            With<HorizonBeaconHudText>,
            Without<HorizonBearingTapeText>,
            Without<HorizonBearingTargetText>,
        ),
    >,
) {
    let hud_visible = hud_vis.is_none_or(|v| v.0 != Visibility::Hidden);
    let show_strip = !state.open
        && hud_visible
        && !crate::shop_encounter::quiet_hud(&expedition)
        && matches!(expedition.world.worldgen(), WorldSource::Region(_));
    let target_vis = if show_strip {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for (mut vis, mut node) in &mut strip_q {
        vis.set_if_neq(target_vis);
        if let Some(layout) = hud_layout.as_deref() {
            let safe_x = layout.safe_column_ui[0];
            let safe_w = layout.safe_column_ui[2];
            let desired_left = px(safe_x + (safe_w * 0.25).min(360.0));
            let desired_right = px(safe_x + (safe_w * 0.22).min(314.0));
            if node.left != desired_left {
                node.left = desired_left;
            }
            if node.right != desired_right {
                node.right = desired_right;
            }
        }
    }
    if !show_strip {
        for (mut vis, _) in &mut beacon_q {
            vis.set_if_neq(Visibility::Hidden);
        }
        return;
    }

    let WorldSource::Region(region) = expedition.world.worldgen() else {
        return;
    };
    let player = crate::streaming::live_stream_point(&expedition.world, expedition.render_origin);
    let cam_fwd_xz = cameras
        .single()
        .ok()
        .map(|(_, gtf)| {
            let f = gtf.forward().as_vec3();
            Vec2::new(f.x, f.z).normalize_or_zero()
        })
        .filter(|v| v.length_squared() > 1e-4)
        .or_else(|| {
            crate::vehicle_seat_heading(&expedition.world).map(|h| Vec2::new(h.sin(), h.cos()))
        })
        .unwrap_or_else(|| Vec2::new(-crate::CAMERA_OFFSET.x, -crate::CAMERA_OFFSET.z).normalize());
    let cam_az = compass_azimuth_deg(cam_fwd_xz);

    let pinned_ref = horizon_nav
        .as_deref()
        .and_then(|n| n.pinned_landmark.as_ref());
    let long_route_ref = horizon_nav.as_deref().and_then(|n| n.long_route.as_ref());
    let pinned_info = pinned_ref.map(|pin| {
        let dx = f64::from(pin.anchor.x - player.x);
        let dy = f64::from(pin.anchor.y - player.y);
        let direct_dist = dx.hypot(dy);
        let route_dist =
            long_route_ref.map_or(direct_dist, |lr| f64::from(lr.remaining_distance_m(player)));
        let rel = relative_bearing_deg(cam_fwd_xz, Vec2::new(dx as f32, dy as f32));
        (pin.title.as_str(), rel, route_dist)
    });
    let nearest_major = if pinned_info.is_none() {
        region.nearest_horizon_site(player, 80).map(|lm| {
            let dx = f64::from(lm.anchor.x - player.x);
            let dy = f64::from(lm.anchor.y - player.y);
            let rel = relative_bearing_deg(cam_fwd_xz, Vec2::new(dx as f32, dy as f32));
            (lm.title.as_str(), rel, dx.hypot(dy))
        })
    } else {
        None
    };

    let (tape_str, target_str) = format_horizon_bearing_strip(cam_az, pinned_info, nearest_major);
    if let Ok(mut t) = tape_q.single_mut()
        && t.0 != tape_str
    {
        t.0 = tape_str;
    }
    if let Ok(mut t) = target_q.single_mut()
        && t.0 != target_str
    {
        t.0 = target_str;
    }

    // Project pinned 3D Horizon Beacon onto screen space when visible in front of the camera.
    let mut show_beacon = false;
    if let Some(pin) = pinned_ref
        && let Ok((camera, cam_gtf)) = cameras.single()
    {
        let mut rel_pos = ground_rel(pin.anchor, expedition.render_origin);
        rel_pos.y = pin.elevation_m + pin.silhouette_height_m + 14.0;
        let cam_pos = cam_gtf.translation();
        let to_pin = rel_pos - cam_pos;
        let dist_3d = to_pin.length();
        // Clamp projection proxy strictly inside far plane so 20+ km beacons project accurately.
        let proj_pos = if dist_3d > 14_000.0 && dist_3d.is_finite() {
            cam_pos + to_pin * (14_000.0 / dist_3d)
        } else {
            rel_pos
        };
        if to_pin.dot(cam_gtf.forward().as_vec3()) > 0.0
            && let Ok(vp) = camera.world_to_viewport(cam_gtf, proj_pos)
            && vp.is_finite()
        {
            let ui_scale = hud_layout.as_deref().map_or(1.0, |l| l.ui_scale.max(0.5));
            let (win_w, win_h) = windows
                .single()
                .map_or((1440.0, 900.0), |w| (w.width(), w.height()));
            let dist_m =
                f64::from(pin.anchor.x - player.x).hypot(f64::from(pin.anchor.y - player.y));
            let label = format!("* {}  {}", pin.title, format_horizon_distance(dist_m));
            let (x_ui, y_ui) =
                clamp_horizon_beacon_screen_pos(vp, ui_scale, win_w, win_h, label.len());
            for (mut vis, mut node) in &mut beacon_q {
                vis.set_if_neq(Visibility::Visible);
                node.left = px(x_ui);
                node.top = px(y_ui);
            }
            if let Ok(mut txt) = beacon_txt_q.single_mut()
                && txt.0 != label
            {
                txt.0 = label;
            }
            show_beacon = true;
        }
    }
    if !show_beacon {
        for (mut vis, _) in &mut beacon_q {
            vis.set_if_neq(Visibility::Hidden);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compass_uses_world_axis_directions() {
        assert_eq!(compass_bearing_label(100.0, 0.0), "E");
        assert_eq!(compass_bearing_label(0.0, -100.0), "N");
        assert_eq!(compass_bearing_label(-100.0, 100.0), "SW");
    }

    fn map_shell(open_on_start: bool) -> App {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .insert_resource(RegionMapLaunch {
                open_on_start,
                zoom_tier: 2,
            })
            .init_resource::<RegionMapState>()
            .add_systems(Startup, setup_region_map_ui)
            .add_systems(
                Update,
                mount_region_map.run_if(hud::needs_panel::<RegionMapState, RegionMapRoot>(|s| {
                    s.open
                })),
            );
        app.update();
        app
    }

    #[test]
    fn region_map_layers_sit_above_shop_overlays_without_z_collision() {
        let mut app = map_shell(false);
        assert!(app.world().resource::<RegionMapState>().image.is_none());
        assert!(app.world().resource::<Assets<Image>>().is_empty());
        let toggle = |app: &mut App, open| {
            app.world_mut().resource_mut::<RegionMapState>().open = open;
            app.update();
        };
        toggle(&mut app, true);
        let first = app.world().resource::<RegionMapState>().image.clone();
        assert!(first.is_some());
        toggle(&mut app, false);
        toggle(&mut app, true);
        assert_eq!(app.world().resource::<RegionMapState>().image, first);

        let world = app.world_mut();
        let map_z = world
            .query_filtered::<&GlobalZIndex, With<RegionMapRoot>>()
            .single(world)
            .expect("RegionMapRoot")
            .0;
        let compass_z = world
            .query_filtered::<&GlobalZIndex, With<CompassMiniHudRoot>>()
            .single(world)
            .expect("CompassMiniHudRoot")
            .0;
        assert_eq!(map_z, hud::layers::Z_REGION_MAP);
        assert_eq!(compass_z, hud::layers::Z_COMPASS_MINI);
        assert_ne!(map_z, hud::layers::Z_SHOP_PROMPT);
        assert!(map_z > hud::layers::Z_SHOP_MENU);
    }

    #[test]
    fn region_map_interactive_controls_meet_44px_hit_targets_and_focus_rings() {
        let mut app = map_shell(true);

        let val_px = |v: Val| match v {
            Val::Px(p) => p,
            _ => 0.0,
        };
        let world = app.world_mut();
        let mut layer_count = 0;
        for (node, _outline) in world
            .query_filtered::<(&Node, &Outline), With<LayerToggle>>()
            .iter(world)
        {
            assert!(val_px(node.min_width) >= hud::MIN_TOUCH_TARGET_PX);
            assert!(val_px(node.min_height) >= hud::MIN_TOUCH_TARGET_PX);
            layer_count += 1;
        }
        assert_eq!(layer_count, 9);

        let mut action_count = 0;
        let mut focused_actions = 0;
        for (node, outline) in world
            .query_filtered::<(&Node, &Outline), With<MapAction>>()
            .iter(world)
        {
            assert!(val_px(node.min_width) >= hud::MIN_TOUCH_TARGET_PX);
            assert!(val_px(node.min_height) >= hud::MIN_TOUCH_TARGET_PX);
            if outline.color != Color::NONE {
                focused_actions += 1;
            }
            action_count += 1;
        }
        assert_eq!(action_count, 9);
        assert_eq!(focused_actions, 1);

        let compass = world
            .query_filtered::<&Node, With<CompassRoseChip>>()
            .single(world)
            .expect("CompassRoseChip");
        assert!(val_px(compass.width) >= hud::MIN_TOUCH_TARGET_PX);
        assert!(val_px(compass.height) >= hud::MIN_TOUCH_TARGET_PX);
    }

    #[test]
    fn nearest_compass_landmark_resolves_real_settlement_or_site_never_empty() {
        let world = sandbox_world::Sandbox::new_region(573_114).expect("regional world");
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("expected regional world");
        };
        let hit = nearest_compass_landmark(&world, region);
        assert!(
            hit.is_some(),
            "regional world must always resolve a nearby landmark or settlement"
        );
        let (label, _, _, dist) = hit.expect("landmark present");
        assert!(!label.is_empty());
        assert!(!label.contains("No mapped destination"));
        assert!(dist.is_finite() && dist >= 0.0);
    }

    #[test]
    fn horizon_bearing_strip_formats_km_to_m_and_route_polyline_draws_pixels() {
        assert_eq!(format_horizon_distance(14_250.0), "14.2 km");
        assert_eq!(format_horizon_distance(3_420.0), "3.42 km");
        assert_eq!(format_horizon_distance(420.0), "420 m");
        assert_eq!(format_horizon_distance(0.0), "0 m");

        // Dead-ahead landmark north of camera looking north -> 0 deg & LOCKED.
        let rel = relative_bearing_deg(Vec2::new(0.0, -1.0), Vec2::new(0.0, -500.0));
        assert!(rel.abs() < 1e-3);
        let (tape, target) = format_horizon_bearing_strip(
            compass_azimuth_deg(Vec2::new(0.0, -1.0)),
            Some(("Downtown High-Rise Skyline", rel, 2_850.0)),
            None,
        );
        assert!(tape.contains('N') && tape.contains('*'));
        assert!(target.contains("Downtown High-Rise Skyline"));
        assert!(target.contains("2.85 km"));
        assert!(target.contains("LOCKED"));

        // Live route polyline rasterizes visible pixels on the `[M]` atlas RGBA canvas.
        let mut rgba = vec![200_u8; 64 * 64 * 4];
        let drawn = draw_route_polyline_rgba(
            &mut rgba,
            64,
            64,
            (-100.0, -100.0, 100.0, 100.0),
            &[Point::new(-50, 0), Point::new(0, 0), Point::new(50, 20)],
        );
        assert!(
            drawn > 50,
            "expected route polyline to draw pixels, got {drawn}"
        );
        assert!(rgba.iter().any(|&b| b != 200));

        // HorizonBearingStripRoot & HorizonBeaconHudRoot both honor Z_COMPASS_MINI layer.
        let mut app = map_shell(false);
        let world = app.world_mut();
        let strip_z = world
            .query_filtered::<&GlobalZIndex, With<HorizonBearingStripRoot>>()
            .single(world)
            .expect("HorizonBearingStripRoot")
            .0;
        let beacon_z = world
            .query_filtered::<&GlobalZIndex, With<HorizonBeaconHudRoot>>()
            .single(world)
            .expect("HorizonBeaconHudRoot")
            .0;
        assert_eq!(strip_z, hud::layers::Z_COMPASS_MINI);
        assert_eq!(beacon_z, hud::layers::Z_COMPASS_MINI);

        // Projected Horizon Beacon pill clamps strictly inside [16, viewport_w - 280] and below
        // both the Horizon Bearing Strip and the centered ATLAS mode pill (`top >= 158.0`).
        let (rx, ry) =
            clamp_horizon_beacon_screen_pos(Vec2::new(1425.0, 40.0), 1.0, 1440.0, 900.0, 36);
        assert!((16.0..=(1440.0 - 280.0)).contains(&rx));
        assert!(ry >= 158.0);
    }

    #[test]
    fn wave5_atlas_y_trajectory_and_s_supply_toggles_and_rasterization() {
        use sandbox_world::{
            agents::{TrajectorySample, venue_tag},
            economy::{
                FacilityRole, FreightReplenishmentOrder, SupplySkuFamily, VenueDemandSnapshot,
                WorldSupplySnapshot,
            },
        };

        let world = sandbox_world::Sandbox::new_region_v2(42).expect("v300 regional sandbox");
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<Assets<Image>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .add_message::<MouseWheel>()
            .insert_resource(RegionMapLaunch {
                open_on_start: false,
                zoom_tier: 3,
            })
            .init_resource::<RegionMapState>()
            .insert_resource(Expedition::test_instance(world))
            .add_systems(Startup, setup_region_map_ui)
            .add_systems(Update, map_controls());
        app.update();

        assert!(app.world().resource::<RegionMapState>().image.is_none());
        app.world_mut()
            .resource_scope(|world, mut expedition: Mut<Expedition>| {
                let mut map = world.resource_mut::<RegionMapState>();
                handle_m_key(&ButtonInput::default(), &mut expedition, Some(&mut map));
            });
        let center_before = app.world().resource::<RegionMapState>().center_m;
        assert!(app.world().resource::<RegionMapState>().show_trajectory);
        assert!(app.world().resource::<RegionMapState>().show_supply_demand);

        // Press [Y] and [S] while Atlas is open -> toggles layers without panning South.
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.press(KeyCode::KeyY);
            keys.press(KeyCode::KeyS);
        }
        app.update();
        let st = app.world().resource::<RegionMapState>();
        assert!(st.image.is_some());
        assert!(!st.show_trajectory, "[Y] must toggle Trajectory layer off");
        assert!(
            !st.show_supply_demand,
            "[S] must toggle Supply/Demand layer off"
        );
        assert_eq!(
            st.center_m, center_before,
            "[S] must not pan the Atlas viewport"
        );

        // Rasterize both [Y] 24h NPC trajectory and [S] Supply/Demand into the 960x600 RGBA buffer.
        let bbox = (-200.0, -200.0, 200.0, 200.0);
        let mut rgba = vec![210u8; TEX_W * TEX_H * 4];
        let samples = [
            TrajectorySample {
                tick: 420,
                x: -100,
                y: -80,
                level: 0,
                atomic: 2,
                desire: 3,
                venue_tag: venue_tag::HOME,
            },
            TrajectorySample {
                tick: 600,
                x: 80,
                y: -60,
                level: 0,
                atomic: 12,
                desire: 5,
                venue_tag: venue_tag::WORKPLACE,
            },
            TrajectorySample {
                tick: 1120,
                x: 90,
                y: 80,
                level: 0,
                atomic: 30,
                desire: 6,
                venue_tag: venue_tag::SHOP,
            },
            TrajectorySample {
                tick: 1200,
                x: -40,
                y: 95,
                level: 0,
                atomic: 2,
                desire: 3,
                venue_tag: venue_tag::RESTROOM,
            },
        ];
        let traj_px = draw_npc_trajectory_rgba(
            &mut rgba,
            TEX_W,
            TEX_H,
            bbox,
            &samples,
            Some(Point::new(-100, -80)),
            Some(Point::new(80, -60)),
            Some(Point::new(90, 80)),
        );
        assert!(
            traj_px > 200,
            "trajectory layer must rasterize into 960x600 RGBA"
        );

        let supply = WorldSupplySnapshot {
            tick: 720,
            minute_of_day: 720,
            active_deliveries: vec![FreightReplenishmentOrder {
                id: 7,
                origin: Point::new(-120, 40),
                dest: Point::new(110, 40),
                sku_family: SupplySkuFamily::Soap,
                qty: 16,
                progress_01: 0.4,
                in_transit: true,
            }],
            venues: vec![
                VenueDemandSnapshot {
                    site: Point::new(-120, 40),
                    role: FacilityRole::SoapPaperWorks,
                    open_now: true,
                    staffed_now: true,
                    stock_ratio_01: 0.9,
                    stockout_count_7d: 0,
                    visits_7d: 10,
                    utilization_01: 0.6,
                    restroom_load_01: 0.2,
                    avg_price_bps: 10_000,
                    restock_batch_size: 16,
                    hiring_demand: 0,
                    net_margin_cents_7d: 3_000,
                },
                VenueDemandSnapshot {
                    site: Point::new(110, 40),
                    role: FacilityRole::PublicRestroom,
                    open_now: true,
                    staffed_now: true,
                    stock_ratio_01: 0.18,
                    stockout_count_7d: 1,
                    visits_7d: 64,
                    utilization_01: 0.85,
                    restroom_load_01: 0.88,
                    avg_price_bps: 10_000,
                    restock_batch_size: 20,
                    hiring_demand: 1,
                    net_margin_cents_7d: 0,
                },
            ],
            ..Default::default()
        };
        let sup_px = draw_supply_demand_rgba(&mut rgba, TEX_W, TEX_H, bbox, &supply);
        assert!(
            sup_px > 200,
            "supply/demand layer must rasterize arrows and badges"
        );

        // Verify [S] Supply & Labor inspector formatting includes live LaborMarketSnapshot data.
        let mut labor_supply = supply;
        labor_supply.open_venues_count = 10;
        labor_supply.low_stock_venues_count = 2;
        labor_supply.mean_price_index_bps = 11_200;
        labor_supply.labor = sandbox_world::economy::LaborMarketSnapshot {
            sectors: vec![
                sandbox_world::economy::SectorLaborSnapshot {
                    sector: LaborSector::SanitationUtilities,
                    employed: 4,
                    open_vacancies: 2,
                    avg_wage_cents_per_hour: 2_200,
                    wage_index_bps: 13_500,
                    pressure_01: 0.72,
                },
                sandbox_world::economy::SectorLaborSnapshot {
                    sector: LaborSector::HealthcarePharmacy,
                    employed: 3,
                    open_vacancies: 1,
                    avg_wage_cents_per_hour: 3_100,
                    wage_index_bps: 11_800,
                    pressure_01: 0.48,
                },
            ],
            total_employed: 34,
            total_unemployed_adults: 5,
            total_vacancies: 7,
            youth_in_school: 8,
            retirees_on_pension: 3,
            mean_wage_index_bps: 11_900,
            dirty_restrooms_count: 2,
            restrooms_cleaned_total: 9,
            sick_agents_count: 1,
            clinic_patients_treated_total: 6,
            apparel_purchases_total: 4,
            utility_outages_count: 1,
            utility_repairs_total: 2,
            total_hires: 11,
            total_job_transfers: 3,
            total_household_relocations: 2,
            total_pensions_paid_cents: 18_000,
            freight_staffing_ratio_01: 0.85,
            active_deliveries_count: 1,
        };
        let panel = format_atlas_supply_and_labor(&labor_supply);
        for token in [
            "Supply & Labor [S]",
            "34 emp / 7 open",
            "Wage 119%",
            "Hires 11 Xfer 3 Reloc 2",
            "WC 2 dirty (9 clean, 4 san)",
            "Clinic 1 sick (6 cured, 3 doc)",
            "Outages 1 (2 fixed)",
        ] {
            assert!(panel.contains(token), "missing '{token}' in:\n{panel}");
        }
    }
}
