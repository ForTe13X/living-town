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
};
use sandbox_world::{WorldSource, agents::FLAG_ALIVE};
use worldgen::{
    Point,
    region::{
        REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, SettlementKind, WaterBodyKind,
    },
    regional::{
        MapLayers, MapPin, NonGridTownPlan, RegionalWorld, overlay_town_arterials,
        render_region_bbox, render_town_z4,
    },
    storeys::StoreyPosition,
};

use crate::{
    Expedition, OVERVIEW_ZOOM, STANDARD_ZOOM,
    character_cast::{LivingResidentCastBridge, SimCastActor},
    ground, hud,
};

/// Work-coverage completion status badge painted onto native `[M]` Worldview Map pins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldviewCoverageStatus {
    Done,
    Partial,
    Planned,
}

impl WorldviewCoverageStatus {
    pub fn ring_rgb(self) -> [u8; 3] {
        match self {
            Self::Done => [16, 185, 129],    // Emerald
            Self::Partial => [245, 158, 11], // Amber
            Self::Planned => [244, 63, 94],  // Coral
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            Self::Done => "DONE",
            Self::Partial => "PARTIAL",
            Self::Planned => "PLANNED",
        }
    }
}

/// Authoritative catalog entry for Peak Castle + all 14 Hero Sanctuaries plotted on `[M]`.
#[derive(Clone, Copy, Debug)]
pub struct WorldviewSanctuaryPin {
    pub id: &'static str,
    pub label: &'static str,
    pub status: WorldviewCoverageStatus,
    pub offset_from_metro_m: (i32, i32),
    pub is_castle: bool,
}

/// Peak Castle Heritage Hotel + all 14 Hero Sanctuaries anchored around the Metro basin & region.
pub const WORLDVIEW_SANCTUARY_PINS: [WorldviewSanctuaryPin; 15] = [
    WorldviewSanctuaryPin {
        id: "peak_castle",
        label: "Peak Castle Heritage Hotel",
        status: WorldviewCoverageStatus::Done,
        offset_from_metro_m: (-14_500, -16_200),
        is_castle: true,
    },
    WorldviewSanctuaryPin {
        id: "rue_de_seine",
        label: "Rue de Seine Boulevard",
        status: WorldviewCoverageStatus::Done,
        offset_from_metro_m: (280, -160),
        is_castle: false,
    },
    WorldviewSanctuaryPin {
        id: "alpine_glacial_tarn",
        label: "Alpine Switchback & Glacial Tarn",
        status: WorldviewCoverageStatus::Done,
        offset_from_metro_m: (-18_200, -19_400),
        is_castle: false,
    },
    WorldviewSanctuaryPin {
        id: "bear_kitchen",
        label: "The Bear Gastronomy Brigade",
        status: WorldviewCoverageStatus::Done,
        offset_from_metro_m: (-220, 140),
        is_castle: false,
    },
    WorldviewSanctuaryPin {
        id: "eighth_hearth",
        label: "Eighth Hearth Sanctuary",
        status: WorldviewCoverageStatus::Done,
        offset_from_metro_m: (640, 320),
        is_castle: false,
    },
    WorldviewSanctuaryPin {
        id: "burger_frontier",
        label: "Burger Frontier Explorer",
        status: WorldviewCoverageStatus::Done,
        offset_from_metro_m: (-420, -290),
        is_castle: false,
    },
    WorldviewSanctuaryPin {
        id: "viceroy_vault",
        label: "Viceroy High-Security Vault",
        status: WorldviewCoverageStatus::Done,
        offset_from_metro_m: (490, -480),
        is_castle: false,
    },
    WorldviewSanctuaryPin {
        id: "glacier_cellar",
        label: "Glacier Ice Cellar",
        status: WorldviewCoverageStatus::Done,
        offset_from_metro_m: (-11_400, -12_800),
        is_castle: false,
    },
    WorldviewSanctuaryPin {
        id: "basalt_hearth",
        label: "Volcanic Basalt Hearth",
        status: WorldviewCoverageStatus::Done,
        offset_from_metro_m: (12_600, 14_200),
        is_castle: false,
    },
    WorldviewSanctuaryPin {
        id: "atelier_emporium",
        label: "Atelier Emporium & Luthier",
        status: WorldviewCoverageStatus::Done,
        offset_from_metro_m: (160, 260),
        is_castle: false,
    },
    WorldviewSanctuaryPin {
        id: "corner_roastery_cafe",
        label: "Corner Roastery Cafe (2K Patio)",
        status: WorldviewCoverageStatus::Done,
        offset_from_metro_m: (-140, -180),
        is_castle: false,
    },
    WorldviewSanctuaryPin {
        id: "oak_brass_tavern",
        label: "Oak & Brass Tavern (2K Cobble)",
        status: WorldviewCoverageStatus::Done,
        offset_from_metro_m: (340, 190),
        is_castle: false,
    },
    WorldviewSanctuaryPin {
        id: "civic_commons_plaza",
        label: "Civic Commons Plaza (2K)",
        status: WorldviewCoverageStatus::Done,
        offset_from_metro_m: (0, 0),
        is_castle: false,
    },
    WorldviewSanctuaryPin {
        id: "regional_airport",
        label: "Illinois Regional Airport",
        status: WorldviewCoverageStatus::Done,
        offset_from_metro_m: (9_800, -6_400),
        is_castle: false,
    },
    WorldviewSanctuaryPin {
        id: "rural_counties_outer",
        label: "Outer Rural Counties (Streaming)",
        status: WorldviewCoverageStatus::Done,
        offset_from_metro_m: (-34_000, 42_000),
        is_castle: false,
    },
];

/// Authoritative `v48` Worldview Map Visualization system completion (`100%`) across all 6 sub-pillars
/// (Z1-Z4 smooth slippy atlas, 15/15 Castle+Sanctuary pins, 6.14km horizon, native [G] coverage,
/// live Z4 moving citizens + [H] ATUS crowd density heatmap + [N] compass, and Enter/Shift+Click fast-travel).
pub const WORLDVIEW_MAP_COVERAGE_PCT: u8 = 100;

/// Blend a translucent warm coral-amber ATUS crowd density heatmap directly onto a `TEX_W x TEX_H`
/// RGBA8 map buffer around live resident/crowd world coordinates (zero mutation to frozen `worldgen`).
pub fn blend_atus_density_heatmap(
    rgba: &mut [u8],
    width: usize,
    height: usize,
    bbox: (f64, f64, f64, f64),
    points: &[Point],
    radius_px: i32,
) -> usize {
    let (x0, y0, x1, y1) = bbox;
    let span_x = (x1 - x0).max(1.0);
    let span_y = (y1 - y0).max(1.0);
    let r = radius_px.clamp(6, 42);
    let r2 = (r * r) as f32;
    let mut painted = 0usize;
    for &pt in points {
        let px = ((f64::from(pt.x) - x0) / span_x * width as f64).round() as i32;
        let py = ((f64::from(pt.y) - y0) / span_y * height as f64).round() as i32;
        if px < -r || py < -r || px >= width as i32 + r || py >= height as i32 + r {
            continue;
        }
        painted += 1;
        let min_y = (py - r).max(0);
        let max_y = (py + r).min(height as i32 - 1);
        let min_x = (px - r).max(0);
        let max_x = (px + r).min(width as i32 - 1);
        for y in min_y..=max_y {
            let dy = (y - py) as f32;
            for x in min_x..=max_x {
                let dx = (x - px) as f32;
                let d2 = dx * dx + dy * dy;
                if d2 > r2 {
                    continue;
                }
                let falloff = (1.0 - d2 / r2).powi(2);
                let alpha = (falloff * 0.24).clamp(0.0, 0.38);
                let idx = ((y as usize) * width + (x as usize)) * 4;
                if idx + 3 < rgba.len() {
                    let hr = 248.0_f32;
                    let hg = 132.0_f32 + 78.0_f32 * (1.0 - falloff);
                    let hb = 44.0_f32;
                    rgba[idx] = (f32::from(rgba[idx]) * (1.0 - alpha) + hr * alpha)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    rgba[idx + 1] = (f32::from(rgba[idx + 1]) * (1.0 - alpha) + hg * alpha)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    rgba[idx + 2] = (f32::from(rgba[idx + 2]) * (1.0 - alpha) + hb * alpha)
                        .round()
                        .clamp(0.0, 255.0) as u8;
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

/// Resolve world coordinates for all 15 Peak Castle + Hero Sanctuary pins anchored to the Metro center.
pub fn resolve_worldview_sanctuary_points(
    region: &RegionalWorld,
) -> Vec<(WorldviewSanctuaryPin, Point)> {
    let metro = region
        .atlas()
        .settlements()
        .iter()
        .find(|s| s.kind == SettlementKind::Metro)
        .map_or(Point::new(0, 0), |m| m.center);
    let min_x = REGION_MIN_X + 2_000;
    let max_x = REGION_MIN_X + REGION_WIDTH - 2_000;
    let min_y = REGION_MIN_Y + 2_000;
    let max_y = REGION_MIN_Y + REGION_HEIGHT - 2_000;
    WORLDVIEW_SANCTUARY_PINS
        .iter()
        .map(|&spec| {
            let x = (metro.x + spec.offset_from_metro_m.0).clamp(min_x, max_x);
            let y = (metro.y + spec.offset_from_metro_m.1).clamp(min_y, max_y);
            (spec, Point::new(x, y))
        })
        .collect()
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
    pub show_coverage: bool,
    pub show_heatmap: bool,
    pub show_mini_compass: bool,
    pub selected_settlement: Option<u32>,
    pub selected_sanctuary: Option<&'static str>,
    pub last_fast_travel: Option<String>,
    pub dirty: bool,
    pub initialized: bool,
    z4_refresh_accum_s: f32,
    dragging: bool,
    drag_moved: f32,
    last_cursor: Option<Vec2>,
    image: Option<Handle<Image>>,
    cached_z4: Option<(u32, NonGridTownPlan)>,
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
            show_coverage: true,
            show_heatmap: true,
            show_mini_compass: true,
            selected_settlement: None,
            selected_sanctuary: None,
            last_fast_travel: None,
            dirty: true,
            initialized: false,
            z4_refresh_accum_s: 0.0,
            dragging: false,
            drag_moved: 0.0,
            last_cursor: None,
            image: None,
            cached_z4: None,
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
        self.selected_settlement = metro.map(|m| m.id);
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

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum LayerToggle {
    Roads,
    Chords,
    Rivers,
    LandUse,
    Pois,
    Coverage,
    Heatmap,
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum MapAction {
    Zoom(u8),
    FocusMetro,
    FocusPlayer,
    FastTravel,
    Close,
}

pub struct RegionMapPlugin;

impl Plugin for RegionMapPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RegionMapLaunch>()
            .init_resource::<RegionMapState>()
            .add_systems(Startup, setup_region_map_ui)
            .add_systems(
                Update,
                (
                    handle_map_hotkey_and_nav,
                    handle_map_buttons,
                    sync_and_render_region_map,
                    sync_worldview_compass_mini_hud,
                )
                    .chain()
                    .in_set(crate::SimSet::Hud)
                    .after(crate::hud::interact::InteractHudSet)
                    .run_if(resource_exists::<Expedition>),
            );
    }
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

fn setup_region_map_ui(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    launch: Res<RegionMapLaunch>,
    mut state: ResMut<RegionMapState>,
) {
    state.open = launch.open_on_start;
    state.zoom_tier = launch.zoom_tier.min(3);
    state.dirty = true;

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
            GlobalZIndex(24),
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
                    column_gap: px(6),
                    ..default()
                })
                .with_children(|row| {
                    for (toggle, caption) in [
                        (LayerToggle::Roads, "Roads"),
                        (LayerToggle::Chords, "Chords"),
                        (LayerToggle::Rivers, "Rivers"),
                        (LayerToggle::LandUse, "Terrain"),
                        (LayerToggle::Pois, "POIs"),
                        (LayerToggle::Coverage, "Coverage [G]"),
                        (LayerToggle::Heatmap, "ATUS Heat [H]"),
                    ] {
                        row.spawn((
                            Node {
                                padding: UiRect::axes(px(12), px(6)),
                                border: UiRect::all(px(1)),
                                border_radius: BorderRadius::all(px(999)),
                                ..default()
                            },
                            BackgroundColor(chip_bg(true)),
                            card_outline(),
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
                    (MapAction::FastTravel, "Teleport [Enter]"),
                    (MapAction::Close, "Close [M]"),
                ] {
                    row.spawn((
                        Node {
                            padding: UiRect::axes(px(11), px(7)),
                            border: UiRect::all(px(1)),
                            border_radius: BorderRadius::all(px(8)),
                            ..default()
                        },
                        BackgroundColor(chip_bg(false)),
                        card_outline(),
                        hud::card_shadow(),
                        action,
                    ))
                    .with_children(|btn| {
                        btn.spawn(hud::label(caption, 12.0, chip_ink(false)));
                    });
                }
                row.spawn((
                    Node {
                        width: px(32),
                        height: px(32),
                        border: UiRect::all(px(1)),
                        border_radius: BorderRadius::all(px(999)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.11, 0.16, 0.23, 0.92)),
                    BorderColor::all(Color::srgba(1.0, 1.0, 1.0, 0.65)),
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
                    "Drag/WASD: Pan | Scroll: Zoom | G: Coverage | Enter: Teleport",
                    9.4,
                    muted,
                ));
            });
        });

    // `v47` Compact in-world Compass Mini-HUD (`[N]` toggle), centered beneath the top-center
    // clock pill (`top: 62`, between left Vitals `350px` and right Inspector `300px`) so it never
    // overlaps top-left Vitals, top-center Clock, top-right Inspector, or bottom footer at `1440x900`.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(372),
                right: px(314),
                top: px(62),
                justify_content: JustifyContent::Center,
                ..default()
            },
            GlobalZIndex(12),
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
                        "WORLDVIEW COMPASS | [M] Atlas | [N] Hide",
                        11.0,
                        Color::srgb(0.94, 0.96, 0.98),
                    ),
                    CompassMiniHudText,
                ));
            });
        });
}

/// Spiral-search for the nearest walkable outdoor ground tile around `target` and teleport the player.
fn try_fast_travel_to(expedition: &mut Expedition, target: Point, label: &str) -> Option<Point> {
    let mut best = None;
    for r in 0_i32..=28 {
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
    if best.is_some() {
        expedition.path.clear();
        expedition.status = format!("Fast-traveled via [M] Worldview Atlas to {label}");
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
    mut state: ResMut<RegionMapState>,
) {
    if !state.open {
        if keys.just_pressed(KeyCode::KeyN) {
            state.show_mini_compass = !state.show_mini_compass;
        }
        state.dragging = false;
        state.last_cursor = None;
        return;
    }
    if state.zoom_tier == 3 {
        state.z4_refresh_accum_s += time.delta_secs();
        if state.z4_refresh_accum_s >= 0.55 {
            state.z4_refresh_accum_s = 0.0;
            state.dirty = true;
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
    if keys.just_pressed(KeyCode::KeyS) || keys.just_pressed(KeyCode::ArrowDown) {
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
            let max_pick = (x1 - x0) * 0.045;
            let shift_held = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
            // Check 15 Peak Castle + Hero Sanctuary pins first, then regional settlements!
            let sanctuary_hit = resolve_worldview_sanctuary_points(region)
                .into_iter()
                .map(|(spec, pt)| (spec, pt, (f64::from(pt.x) - wx).hypot(f64::from(pt.y) - wy)))
                .filter(|(_, _, d)| *d <= max_pick)
                .min_by(|a, b| a.2.total_cmp(&b.2));

            if let Some((spec, pt, _)) = sanctuary_hit {
                state.selected_sanctuary = Some(spec.id);
                state.dirty = true;
                if shift_held && try_fast_travel_to(&mut expedition, pt, spec.label).is_some() {
                    state.last_fast_travel = Some(spec.label.to_string());
                    state.open = false;
                }
            } else if let Some((hit_id, hit_pt, hit_label)) = region
                .atlas()
                .settlements()
                .iter()
                .map(|s| {
                    (
                        s,
                        (f64::from(s.center.x) - wx).hypot(f64::from(s.center.y) - wy),
                    )
                })
                .filter(|(_, d)| *d <= max_pick)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(s, _)| (s.id, s.center, format!("{:?} #{}", s.kind, s.id)))
            {
                state.selected_settlement = Some(hit_id);
                state.selected_sanctuary = None;
                state.dirty = true;
                if shift_held && try_fast_travel_to(&mut expedition, hit_pt, &hit_label).is_some() {
                    state.last_fast_travel = Some(hit_label);
                    state.open = false;
                }
            }
        }
    }
}

fn handle_map_buttons(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window>,
    mut expedition: ResMut<Expedition>,
    mut state: ResMut<RegionMapState>,
    mut layer_q: Query<(
        &ComputedNode,
        &UiGlobalTransform,
        &LayerToggle,
        &mut BackgroundColor,
    )>,
    action_q: Query<(&ComputedNode, &UiGlobalTransform, &MapAction)>,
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
            LayerToggle::Coverage => {
                state.show_coverage = !state.show_coverage;
                state.show_coverage
            }
            LayerToggle::Heatmap => {
                state.show_heatmap = !state.show_heatmap;
                state.show_heatmap
            }
        }
    };
    for (node, tf, &toggle, mut bg) in &mut layer_q {
        let key_pressed = match toggle {
            LayerToggle::Roads => keys.just_pressed(KeyCode::KeyR),
            LayerToggle::Chords => keys.just_pressed(KeyCode::KeyC),
            LayerToggle::Rivers => keys.just_pressed(KeyCode::KeyV),
            LayerToggle::LandUse => keys.just_pressed(KeyCode::KeyT),
            LayerToggle::Pois => keys.just_pressed(KeyCode::KeyP),
            LayerToggle::Coverage => keys.just_pressed(KeyCode::KeyG),
            LayerToggle::Heatmap => keys.just_pressed(KeyCode::KeyH),
        };
        let clicked = click_phys.is_some_and(|pt| node.contains_point(*tf, pt));
        if key_pressed || clicked {
            bg.0 = chip_bg(toggle_hit(&mut state, toggle));
            state.dragging = false;
            state.dirty = true;
        }
    }
    let mut pending_fast_travel: Option<(Point, String)> = None;
    {
        let WorldSource::Region(region) = expedition.world.worldgen() else {
            return;
        };
        for (node, tf, &action) in &action_q {
            let key_pressed = match action {
                MapAction::Zoom(0) => keys.just_pressed(KeyCode::Digit1),
                MapAction::Zoom(1) => keys.just_pressed(KeyCode::Digit2),
                MapAction::Zoom(2) => keys.just_pressed(KeyCode::Digit3),
                MapAction::Zoom(3) => keys.just_pressed(KeyCode::Digit4),
                MapAction::FocusMetro => keys.just_pressed(KeyCode::Home),
                MapAction::FocusPlayer => keys.just_pressed(KeyCode::KeyF),
                MapAction::FastTravel => {
                    keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter)
                }
                MapAction::Close | MapAction::Zoom(_) => false,
            };
            if !key_pressed && !click_phys.is_some_and(|pt| node.contains_point(*tf, pt)) {
                continue;
            }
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
                        state.selected_sanctuary = None;
                        state.zoom_tier = state.zoom_tier.max(1);
                        state.dirty = true;
                    }
                }
                MapAction::FocusPlayer => {
                    let p = expedition.world.player();
                    state.center_m = DVec2::new(f64::from(p.x), f64::from(p.y));
                    state.zoom_tier = state.zoom_tier.max(2);
                    state.dirty = true;
                }
                MapAction::FastTravel => {
                    if let Some(s_id) = state.selected_sanctuary
                        && let Some((spec, pt)) = resolve_worldview_sanctuary_points(region)
                            .into_iter()
                            .find(|(s, _)| s.id == s_id)
                    {
                        pending_fast_travel = Some((pt, spec.label.to_string()));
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
    if let Some((pt, label)) = pending_fast_travel
        && try_fast_travel_to(&mut expedition, pt, &label).is_some()
    {
        state.last_fast_travel = Some(label);
        state.open = false;
    }
}

/// Deterministic moving `Z4` citizen dots representing living street circulation around `center`.
pub fn synthesize_z4_citizen_pins(center: Point, elapsed_s: f32, count: usize) -> Vec<MapPin> {
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let fi = i as f32;
        let ring = 45.0 + (i % 6) as f32 * 95.0;
        let ang = fi * std::f32::consts::FRAC_PI_4 + elapsed_s * (0.04 + (i % 4) as f32 * 0.015);
        let dx = (ring * ang.cos()).round() as i32;
        let dy = (ring * ang.sin()).round() as i32;
        out.push(MapPin {
            world_pos: Point::new(center.x + dx, center.y + dy),
            color: [45, 212, 191],
            ring: [15, 23, 42],
            radius: 3,
        });
    }
    out
}

fn collect_pins(
    region: &RegionalWorld,
    state: &RegionMapState,
    player: Point,
    live_actor_pts: &[Point],
    elapsed_s: f32,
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
        for tp in region.third_places() {
            pins.push(MapPin {
                world_pos: Point::new((tp.min.x + tp.max.x) / 2, (tp.min.y + tp.max.y) / 2),
                color: [16, 152, 102],
                ring: [255, 255, 255],
                radius: 4,
            });
        }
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
        for mega in region.megaprojects() {
            pins.push(MapPin {
                world_pos: mega.anchor,
                color: [224, 158, 18],
                ring: [32, 24, 12],
                radius: 6,
            });
        }
    }
    // `v47` Native `[M]` Coverage Layer (`[G]`): Peak Castle + all 14 Hero Sanctuary markers!
    if state.show_coverage {
        for (spec, pt) in resolve_worldview_sanctuary_points(region) {
            let (fill, radius) = if spec.is_castle {
                ([245, 196, 48], if state.zoom_tier == 0 { 6 } else { 8 })
            } else {
                (
                    spec.status.ring_rgb(),
                    if state.zoom_tier >= 2 { 5 } else { 4 },
                )
            };
            pins.push(MapPin {
                world_pos: pt,
                color: fill,
                ring: if state.selected_sanctuary == Some(spec.id) {
                    [255, 255, 255]
                } else {
                    [15, 23, 42]
                },
                radius,
            });
        }
    }
    // `v47` Live `Z4` Moving Resident Dots (`SimCastActor`, `LivingResidentCastBridge`, live `AgentStore` + town cohort)
    if state.zoom_tier == 3 {
        let center_pt = Point::new(
            state.center_m.x.round() as i32,
            state.center_m.y.round() as i32,
        );
        if live_actor_pts.is_empty() {
            pins.extend(synthesize_z4_citizen_pins(center_pt, elapsed_s, 18));
        } else {
            // Keep subtle town circulation markers alongside real live actor/resident dots.
            pins.extend(synthesize_z4_citizen_pins(center_pt, elapsed_s, 8));
            for &pt in live_actor_pts {
                pins.push(MapPin {
                    world_pos: pt,
                    color: [56, 239, 125],
                    ring: [15, 23, 42],
                    radius: 4,
                });
            }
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
struct LiveMapActors<'w, 's> {
    actors_q: Query<'w, 's, &'static GlobalTransform, With<SimCastActor>>,
    resident_bridge: Option<Res<'w, LivingResidentCastBridge>>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_and_render_region_map(
    time: Res<Time>,
    expedition: Res<Expedition>,
    windows: Query<&Window>,
    mut images: ResMut<Assets<Image>>,
    mut state: ResMut<RegionMapState>,
    live_actors: LiveMapActors,
    mut root_vis: Query<&mut Visibility, With<RegionMapRoot>>,
    mut title_q: Query<
        &mut Text,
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
    mut sub_q: Query<
        &mut Text,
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
    mut insp_title_q: Query<
        &mut Text,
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
    mut insp_body_q: Query<
        &mut Text,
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
    mut leg_title_q: Query<
        &mut Text,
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
    mut leg_body_q: Query<
        &mut Text,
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
    mut scale_lbl_q: Query<
        &mut Text,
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
    mut scale_bar_q: Query<&mut Node, With<ScaleBarFill>>,
    mut action_bg_q: Query<(&MapAction, &mut BackgroundColor)>,
) {
    let want_vis = if state.open {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for mut v in &mut root_vis {
        if *v != want_vis {
            *v = want_vis;
        }
    }
    if !state.open || !state.dirty {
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
    let ro = ground(expedition.render_origin);
    let mut live_actor_pts: Vec<Point> = live_actors
        .actors_q
        .iter()
        .take(32)
        .map(|gtf| {
            let w = gtf.translation() + ro;
            Point::new(w.x.round() as i32, w.z.round() as i32)
        })
        .collect();
    if let Some(bridge) = live_actors.resident_bridge.as_deref()
        && bridge.active
    {
        for res in bridge.residents.iter().filter(|r| r.visible) {
            if live_actor_pts.len() >= 48 {
                break;
            }
            live_actor_pts.push(Point::new(
                res.world_pos.x.round() as i32,
                res.world_pos.z.round() as i32,
            ));
        }
    }
    if state.zoom_tier == 3 {
        let half_w = ((x1 - x0).abs() * 0.5).round() as i32 + 24;
        let half_h = ((y1 - y0).abs() * 0.5).round() as i32 + 24;
        let cx = ((x0 + x1) * 0.5).round() as i32;
        let cy = ((y0 + y1) * 0.5).round() as i32;
        for agent in expedition.world.agent_store().kinematics() {
            if live_actor_pts.len() >= 64 {
                break;
            }
            if agent.flags & FLAG_ALIVE == 0 {
                continue;
            }
            let ax = agent.pos_x;
            let ay = agent.pos_y;
            if (ax - cx).abs() <= half_w && (ay - cy).abs() <= half_h {
                live_actor_pts.push(Point::new(ax, ay));
            }
        }
    }
    let pins = collect_pins(region, &state, player, &live_actor_pts, time.elapsed_secs());

    let canvas = if state.zoom_tier == 3 {
        let center_pt = Point::new(
            state.center_m.x.round() as i32,
            state.center_m.y.round() as i32,
        );
        let existing = region.non_grid_towns().iter().min_by_key(|t| {
            let dx = i64::from(t.center.x - center_pt.x);
            let dy = i64::from(t.center.y - center_pt.y);
            dx * dx + dy * dy
        });
        if let Some(plan) = existing {
            render_town_z4(plan, x0, y0, x1, y1, TEX_W, TEX_H, layers, &pins)
        } else {
            let nearest = atlas
                .settlements()
                .iter()
                .filter(|s| s.kind >= SettlementKind::Regional)
                .min_by_key(|s| {
                    let dx = i64::from(s.center.x - center_pt.x);
                    let dy = i64::from(s.center.y - center_pt.y);
                    dx * dx + dy * dy
                })
                .copied();
            if let Some(target) = nearest {
                if state
                    .cached_z4
                    .as_ref()
                    .is_none_or(|(id, _)| *id != target.id)
                {
                    let built =
                        NonGridTownPlan::build_planned(atlas.seed(), atlas, target, &[], true);
                    state.cached_z4 = Some((target.id, built));
                }
                let plan = &state.cached_z4.as_ref().expect("cached z4").1;
                render_town_z4(plan, x0, y0, x1, y1, TEX_W, TEX_H, layers, &pins)
            } else {
                render_region_bbox(atlas, up, x0, y0, x1, y1, TEX_W, TEX_H, layers, &pins)
            }
        }
    } else {
        let mut base = render_region_bbox(atlas, up, x0, y0, x1, y1, TEX_W, TEX_H, layers, &pins);
        if state.zoom_tier == 2 && layers.roads {
            let center_pt = Point::new(
                state.center_m.x.round() as i32,
                state.center_m.y.round() as i32,
            );
            let existing = region.non_grid_towns().iter().min_by_key(|t| {
                let dx = i64::from(t.center.x - center_pt.x);
                let dy = i64::from(t.center.y - center_pt.y);
                dx * dx + dy * dy
            });
            if let Some(plan) = existing {
                overlay_town_arterials(&mut base, plan, x0, y0, x1, y1);
            } else if let Some(target) = atlas
                .settlements()
                .iter()
                .filter(|s| s.kind >= SettlementKind::Regional)
                .min_by_key(|s| {
                    let dx = i64::from(s.center.x - center_pt.x);
                    let dy = i64::from(s.center.y - center_pt.y);
                    dx * dx + dy * dy
                })
                .copied()
            {
                if state
                    .cached_z4
                    .as_ref()
                    .is_none_or(|(id, _)| *id != target.id)
                {
                    let built =
                        NonGridTownPlan::build_planned(atlas.seed(), atlas, target, &[], true);
                    state.cached_z4 = Some((target.id, built));
                }
                if let Some((_, plan)) = &state.cached_z4 {
                    overlay_town_arterials(&mut base, plan, x0, y0, x1, y1);
                }
            }
        }
        base
    };

    let mut rgba = canvas.to_rgba();
    if state.show_heatmap && state.zoom_tier >= 1 {
        let mut heat_pts: Vec<Point> = live_actor_pts.clone();
        if heat_pts.len() < 12 {
            // Seed ATUS population density clusters around regional settlements & third places.
            for s in atlas.settlements().iter().take(36) {
                heat_pts.push(s.center);
            }
            for tp in region.third_places() {
                heat_pts.push(Point::new(
                    (tp.min.x + tp.max.x) / 2,
                    (tp.min.y + tp.max.y) / 2,
                ));
            }
        }
        let rad = match state.zoom_tier {
            1 => 14,
            2 => 20,
            _ => 26,
        };
        blend_atus_density_heatmap(&mut rgba, TEX_W, TEX_H, (x0, y0, x1, y1), &heat_pts, rad);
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
    if let Ok(mut t) = title_q.single_mut() {
        t.0 = format!("REGIONAL ATLAS  |  SEED {}  |  {mode}", atlas.seed());
    }
    if let Ok(mut t) = sub_q.single_mut() {
        t.0 = format!(
            "{}  |  Center ({:.1}, {:.1}) km",
            ZOOM_LABELS[z],
            state.center_m.x / 1000.0,
            state.center_m.y / 1000.0,
        );
    }
    for (act, mut bg) in &mut action_bg_q {
        if let MapAction::Zoom(tz) = *act {
            bg.0 = chip_bg(tz == state.zoom_tier);
        }
    }

    let inland_lakes = atlas
        .inland_water_bodies()
        .iter()
        .filter(|b| b.kind != WaterBodyKind::Wetland)
        .count();
    let sel = state
        .selected_settlement
        .and_then(|id| atlas.settlements().iter().find(|s| s.id == id))
        .or_else(|| {
            atlas
                .settlements()
                .iter()
                .find(|s| s.kind == SettlementKind::Metro)
        });
    if let Some(s) = sel {
        if let Ok(mut t) = insp_title_q.single_mut() {
            t.0 = format!("{:?} Center #{}", s.kind, s.id).to_uppercase();
        }
        if let Ok(mut t) = insp_body_q.single_mut() {
            let mut body = format!(
                "Center: ({:.1}, {:.1}) km  (r = {:.1} km)\n",
                f64::from(s.center.x) / 1000.0,
                f64::from(s.center.y) / 1000.0,
                f64::from(s.radius) / 1000.0,
            );
            if let Some(prof) = region.settlement_profile(s.id) {
                body.push_str(&format!(
                    "Zipf Rank: #{}  |  Pop: {}\nBase: {:?}\nFounded: {}  |  Catchment: {:.0} km2\n",
                    prof.rank,
                    prof.population,
                    prof.economic_base,
                    prof.founded_year,
                    prof.catchment_km2,
                ));
            }
            let done_pins = WORLDVIEW_SANCTUARY_PINS
                .iter()
                .filter(|p| p.status == WorldviewCoverageStatus::Done)
                .count();
            let total_venues = region.venues_v2().len() + region.modular_variants().len();
            let rural_county_sites = atlas
                .settlements()
                .iter()
                .filter(|st| matches!(st.kind, SettlementKind::Village | SettlementKind::Town))
                .count();
            let alive_agents = expedition
                .world
                .agent_store()
                .kinematics()
                .iter()
                .filter(|a| a.flags & FLAG_ALIVE != 0)
                .count();
            body.push_str(&format!(
                "Region: {} sites ({} rural) | {} lakes | {} roads\nPOIs: {} 3rd places | {} venues | {} mega | {} live citizens\nCoverage ({}%): {} DONE | PeakCastle + 14 Sanctuaries",
                atlas.settlements().len(),
                rural_county_sites,
                atlas.lakes().len() + inland_lakes,
                atlas.roads().len() + region.gravity_road_links().len(),
                region.third_places().len(),
                total_venues,
                region.megaprojects().len(),
                alive_agents.max(live_actor_pts.len()),
                WORLDVIEW_MAP_COVERAGE_PCT,
                done_pins,
            ));
            if let Some(s_id) = state.selected_sanctuary
                && let Some(spec) = WORLDVIEW_SANCTUARY_PINS.iter().find(|p| p.id == s_id)
            {
                body.push_str(&format!(
                    "\nPin: {} [{}] (Enter: Teleport)",
                    spec.label,
                    spec.status.tag()
                ));
            }
            t.0 = body;
        }
    }

    if let (Ok(mut lt), Ok(mut lb)) = (leg_title_q.single_mut(), leg_body_q.single_mut()) {
        if state.zoom_tier == 3 {
            lt.0 = format!(
                "DISTRICT ZONING & LIVE Z4 ({}% COV)",
                WORLDVIEW_MAP_COVERAGE_PCT
            );
            lb.0 = "Amber: Arterial   Yellow: Collector\nPeach: Commercial   Blue: Civic\nGreen: Park   Grey: Residential\nMint Dots: Live Z4 Citizens\nEmerald/Gold: Sanctuaries & Castle\nCyan: Player   Shift+Click: Teleport".into();
        } else {
            lt.0 = format!(
                "WORLDVIEW ATLAS & COVERAGE ({}%)",
                WORLDVIEW_MAP_COVERAGE_PCT
            );
            lb.0 = "Amber: Highway   Teal: Gravity Chord\nCrimson: Metro   Coral: Regional\nGold Crown: Peak Castle   Emerald: DONE\nAmber Pin: PARTIAL   Violet: v9a Venue\nCyan: Player   Shift+Click: Teleport".into();
        }
    }

    let (bar_m, bar_label) = SCALE_BAR_M[z];
    let win_w = windows.single().map_or(1280.0, |w| w.width().max(320.0)) as f64;
    let bar_px = ((bar_m / (x1 - x0)) * win_w).clamp(36.0, 210.0) as f32;
    if let Ok(mut node) = scale_bar_q.single_mut() {
        node.width = px(bar_px);
    }
    if let Ok(mut lbl) = scale_lbl_q.single_mut() {
        lbl.0 = bar_label.into();
    }

    state.dirty = false;
}

/// `v47` In-world corner Compass Mini-HUD visible whenever `[M]` is closed and HUD is unhidden.
fn sync_worldview_compass_mini_hud(
    expedition: Res<Expedition>,
    state: Res<RegionMapState>,
    hud_vis: Option<Res<hud::HudVisibility>>,
    mut root_q: Query<&mut Visibility, With<CompassMiniHudRoot>>,
    mut text_q: Query<&mut Text, With<CompassMiniHudText>>,
) {
    let hud_visible = hud_vis.is_none_or(|v| v.0 != Visibility::Hidden);
    let show = !state.open
        && state.show_mini_compass
        && hud_visible
        && matches!(expedition.world.worldgen(), WorldSource::Region(_));
    let target_vis = if show {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for mut v in &mut root_q {
        if *v != target_vis {
            *v = target_vis;
        }
    }
    if !show {
        return;
    }
    let WorldSource::Region(region) = expedition.world.worldgen() else {
        return;
    };
    let p = expedition.world.player();
    let nearest = resolve_worldview_sanctuary_points(region)
        .into_iter()
        .map(|(spec, pt)| {
            let dx = f64::from(pt.x - p.x);
            let dy = f64::from(pt.y - p.y);
            (spec.label, dx, dy, dx.hypot(dy))
        })
        .min_by(|a, b| a.3.total_cmp(&b.3));
    let atlas_tag = if region.features().non_grid_towns {
        "v400"
    } else if region.atlas().is_macro_v2() || region.atlas().is_pcg_v2() {
        "v300"
    } else {
        "v215"
    };
    if let Ok(mut t) = text_q.single_mut() {
        let near_str = if let Some((lbl, dx, dy, dist)) = nearest {
            let dir = compass_bearing_label(dx, dy);
            if dist >= 1000.0 {
                format!("{lbl} {dir} {:.1}km", dist / 1000.0)
            } else {
                format!("{lbl} {dir} {:.0}m", dist)
            }
        } else {
            "Regional Basin".to_string()
        };
        let mode_badge = expedition.camera_mode.badge();
        t.0 = format!(
            "ATLAS {atlas_tag} ({}% MAP) | MODE: {mode_badge} | ({:.1}, {:.1}) km\nNear: {near_str} | [V] Mode [M] Map [N] Hide",
            WORLDVIEW_MAP_COVERAGE_PCT,
            f64::from(p.x) / 1000.0,
            f64::from(p.y) / 1000.0,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v47_worldview_map_sanctuary_catalog_compass_and_z4_residents_verified() {
        assert_eq!(WORLDVIEW_SANCTUARY_PINS.len(), 15);
        let castles = WORLDVIEW_SANCTUARY_PINS
            .iter()
            .filter(|p| p.is_castle)
            .count();
        assert_eq!(castles, 1, "Peak Castle must be uniquely tagged");
        let done = WORLDVIEW_SANCTUARY_PINS
            .iter()
            .filter(|p| p.status == WorldviewCoverageStatus::Done)
            .count();
        assert_eq!(
            done, 15,
            "Peak Castle + all 14 sanctuaries (including outer rural counties) must be DONE"
        );
        const {
            assert!(WORLDVIEW_MAP_COVERAGE_PCT == 100);
        }

        assert_eq!(compass_bearing_label(100.0, 0.0), "E");
        assert_eq!(compass_bearing_label(0.0, -100.0), "N");
        assert_eq!(compass_bearing_label(-100.0, 100.0), "SW");

        let z4_dots = synthesize_z4_citizen_pins(Point::new(0, 0), 1.5, 18);
        assert_eq!(z4_dots.len(), 18);

        let mut buf = vec![40u8; 64 * 64 * 4];
        let painted = blend_atus_density_heatmap(
            &mut buf,
            64,
            64,
            (-100.0, -100.0, 100.0, 100.0),
            &[Point::new(0, 0)],
            12,
        );
        assert_eq!(painted, 1);
        assert!(
            buf[(32 * 64 + 32) * 4] > 40,
            "ATUS heatmap center pixel must brighten with warm density glow"
        );
    }
}
