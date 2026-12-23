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
use sandbox_world::WorldSource;
use worldgen::{
    Point,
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
    Expedition, OVERVIEW_ZOOM, STANDARD_ZOOM, hud,
    map_observations::{
        PIN_LIMIT, SiteKey, blend_observed_density, destinations, sample_residents,
    },
};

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
    last_diplomacy_sig: (usize, usize, usize),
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
            last_diplomacy_sig: (0, 0, 0),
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

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum LayerToggle {
    Roads,
    Chords,
    Rivers,
    LandUse,
    Pois,
    Sites,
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

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct RegionMapHudSet;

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
                    .in_set(RegionMapHudSet)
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
                        (LayerToggle::Pois, "POIs"),
                        (LayerToggle::Sites, "Sites [G]"),
                        (LayerToggle::Heatmap, "Sample [H]"),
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
                    "Drag/WASD: Pan | Scroll: Zoom | G: Sites | Enter: Teleport",
                    9.4,
                    muted,
                ));
            });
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
    if state.zoom_tier == 3 || (state.show_heatmap && state.zoom_tier >= 1) {
        state.z4_refresh_accum_s += time.delta_secs();
        if state.z4_refresh_accum_s >= 0.75 {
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
                        .map(|site| (site, distance(site.point)))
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
                Some((site.point, site.label.to_owned()))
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
        }
    };
    for (node, tf, &toggle, mut bg, _outline, children) in &mut layer_q {
        let key_pressed = match toggle {
            LayerToggle::Roads => keys.just_pressed(KeyCode::KeyR),
            LayerToggle::Chords => keys.just_pressed(KeyCode::KeyC),
            LayerToggle::Rivers => keys.just_pressed(KeyCode::KeyV),
            LayerToggle::LandUse => keys.just_pressed(KeyCode::KeyT),
            LayerToggle::Pois => keys.just_pressed(KeyCode::KeyP),
            LayerToggle::Sites => keys.just_pressed(KeyCode::KeyG),
            LayerToggle::Heatmap => keys.just_pressed(KeyCode::KeyH),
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
                MapAction::FastTravel => {
                    if state.show_sites
                        && let Some(key) = state.selected_site
                        && let Some(site) = destinations(region).find(|site| site.key == key)
                    {
                        pending_fast_travel = Some((site.point, site.label.to_owned()));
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
            pins.push(MapPin {
                world_pos: site.point,
                color: match site.key {
                    SiteKey::ThirdPlace(_) => [16, 152, 102],
                    SiteKey::Infrastructure(_) => [245, 196, 48],
                },
                ring: if selected {
                    [255, 255, 255]
                } else {
                    [15, 23, 42]
                },
                radius: if selected { 7 } else { 4 },
            });
        }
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
    state.refresh_sample = false;
    if !state.dirty && state.last_player == Some(player) && state.last_sample == live_actor_pts {
        return;
    }
    let pins = collect_pins(region, &state, player, &live_actor_pts);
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
        title.0 = if let Some(site) = selected {
            site.label.to_owned()
        } else if let Some(s) = settlement {
            format!("{:?} #{}", s.kind, s.id)
        } else {
            "Region overview".into()
        }
    }
    if let Ok(mut t) = texts.insp_body_q.single_mut() {
        let mut body = String::new();
        if let Some(point) = selected
            .map(|s| s.point)
            .or_else(|| settlement.map(|s| s.center))
        {
            body.push_str(&format!(
                "({:.1}, {:.1}) km  |  Enter to travel\n",
                f64::from(point.x) / 1000.0,
                f64::from(point.y) / 1000.0
            ));
        } else {
            body.push_str("Select a settlement or a marked site\n");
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
            lt.0 = "DISTRICT & RESIDENT SAMPLE".into();
            lb.0 = "Amber: Arterial   Yellow: Collector\nPeach: Commercial   Blue: Civic\nGreen: Park   Grey: Residential\nBright green: Observed residents\nEmerald/Gold: Destinations\nBlue: Player   Shift+Click: Travel".into();
        } else {
            lt.0 = "REGIONAL ATLAS".into();
            lb.0 = "Amber: Highway   Teal: Gravity chord\nCrimson: Metro   Coral: Regional\nGold: Infrastructure   Emerald: Venue\nViolet: Point of interest\nBlue: Player   Shift+Click: Travel".into();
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
    state.last_sample = live_actor_pts;
    state.last_diplomacy_sig = diplomacy_sig;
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

    let mut best: Option<(String, f64, f64, f64)> = None;
    let mut consider = |label: String, tx: f64, ty: f64| {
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
            site.label.to_owned(),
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
        consider(lbl.to_owned(), f64::from(v.id.x), f64::from(v.id.y));
    }
    for u in region.urban_ribbon_atlas().interiors() {
        consider(
            u.archetype.label().to_owned(),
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
                lbl.to_owned(),
                f64::from(stop.boarding.x),
                f64::from(stop.boarding.y),
            );
        }
    }
    for stop in region.surface_rail_stops() {
        consider(
            "Surface rail station".to_owned(),
            f64::from(stop.id.x),
            f64::from(stop.id.y),
        );
    }
    for route in region.ferry_routes() {
        consider(
            "Ferry pier".to_owned(),
            f64::from(route.pier_a.x),
            f64::from(route.pier_a.y),
        );
        if route.pier_b != route.pier_a {
            consider(
                "Ferry pier".to_owned(),
                f64::from(route.pier_b.x),
                f64::from(route.pier_b.y),
            );
        }
    }
    for ap in region.airports() {
        consider(
            "Prairie Air Terminal".to_owned(),
            f64::from(ap.id.x),
            f64::from(ap.id.y),
        );
    }

    // 3. Nearby chunk buildings (shops, clinics, hotels, non-grid storefronts) when standing right outside.
    let c = p.chunk();
    for dy in -1..=1 {
        for dx in -1..=1 {
            let cc = worldgen::ChunkCoord::new(c.x + dx, c.y + dy);
            for b in region.buildings_in_chunk(cc) {
                if matches!(b.kind, worldgen::BuildingKind::House) {
                    continue;
                }
                let lbl = building_landmark_label(world, region, &b);
                consider(lbl, f64::from(b.door.x), f64::from(b.door.y));
            }
            for ng in region.non_grid_buildings_in_chunk(cc) {
                let lbl = match ng.use_kind {
                    ParcelUse::Commercial => "Town storefront",
                    ParcelUse::Civic => "Civic hall",
                    ParcelUse::PocketPark => "Pocket park",
                    ParcelUse::Residential => continue,
                };
                consider(lbl.to_owned(), ng.obb.center[0], ng.obb.center[1]);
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
                best = Some((format!("{lbl} #{}", s.id), dx, dy, dist));
            }
        }
    }

    best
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compass_uses_world_axis_directions() {
        assert_eq!(compass_bearing_label(100.0, 0.0), "E");
        assert_eq!(compass_bearing_label(0.0, -100.0), "N");
        assert_eq!(compass_bearing_label(-100.0, 100.0), "SW");
    }

    #[test]
    fn region_map_layers_sit_above_shop_overlays_without_z_collision() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<RegionMapLaunch>()
            .init_resource::<RegionMapState>()
            .add_systems(Startup, setup_region_map_ui);
        app.update();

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
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<RegionMapLaunch>()
            .init_resource::<RegionMapState>()
            .add_systems(Startup, setup_region_map_ui);
        app.update();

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
        assert_eq!(layer_count, 7);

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
        assert_eq!(action_count, 8);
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
}
