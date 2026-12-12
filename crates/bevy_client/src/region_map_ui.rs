//! Interactive in-game `[M]` Google-Maps-style slippy regional atlas (`map-v1`).
//! Reuses `worldgen::regional::overview_map` directly so offline exported plates and the live
//! UI share one authoritative cartographic rasterizer.

use bevy::{
    asset::RenderAssetUsages,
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
        MapLayers, MapPin, NonGridTownPlan, RegionalWorld, overlay_town_arterials,
        render_region_bbox, render_town_z4,
    },
};

use crate::{Expedition, OVERVIEW_ZOOM, STANDARD_ZOOM, hud};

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
    pub layers: MapLayers,
    pub show_pois: bool,
    pub selected_settlement: Option<u32>,
    pub dirty: bool,
    pub initialized: bool,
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
            layers: MapLayers::default(),
            show_pois: true,
            selected_settlement: None,
            dirty: true,
            initialized: false,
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
        let span_y = ZOOM_SPAN_Y_M[self.zoom_tier.min(3) as usize];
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

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum LayerToggle {
    Roads,
    Chords,
    Rivers,
    LandUse,
    Pois,
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum MapAction {
    Zoom(u8),
    FocusMetro,
    FocusPlayer,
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
                    "Drag/WASD: Pan | Scroll/+/-: Zoom | M: Close",
                    9.6,
                    muted,
                ));
            });
        });
}

fn handle_map_hotkey_and_nav(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut wheel: MessageReader<MouseWheel>,
    windows: Query<&Window>,
    expedition: Res<Expedition>,
    mut state: ResMut<RegionMapState>,
) {
    if !state.open {
        state.dragging = false;
        state.last_cursor = None;
        return;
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
    let zoom_in = wheel_delta > 0.0
        || keys.just_pressed(KeyCode::Equal)
        || keys.just_pressed(KeyCode::NumpadAdd);
    let zoom_out = wheel_delta < 0.0
        || keys.just_pressed(KeyCode::Minus)
        || keys.just_pressed(KeyCode::NumpadSubtract);
    if zoom_in && state.zoom_tier < 3 {
        let was_state = state.zoom_tier == 0;
        state.zoom_tier += 1;
        if was_state
            && let Some(sel) = state.selected_settlement
            && let Some(s) = region.atlas().settlements().iter().find(|s| s.id == sel)
        {
            state.center_m = DVec2::new(f64::from(s.center.x), f64::from(s.center.y));
        }
        state.clamp_center();
        state.dirty = true;
    } else if zoom_out && state.zoom_tier > 0 {
        state.zoom_tier -= 1;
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
            if let Some(hit) = region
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
                .map(|(s, _)| s.id)
            {
                state.selected_settlement = Some(hit);
                state.dirty = true;
            }
        }
    }
}

fn handle_map_buttons(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window>,
    expedition: Res<Expedition>,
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
        }
    };
    for (node, tf, &toggle, mut bg) in &mut layer_q {
        let key_pressed = match toggle {
            LayerToggle::Roads => keys.just_pressed(KeyCode::KeyR),
            LayerToggle::Chords => keys.just_pressed(KeyCode::KeyC),
            LayerToggle::Rivers => keys.just_pressed(KeyCode::KeyV),
            LayerToggle::LandUse => keys.just_pressed(KeyCode::KeyT),
            LayerToggle::Pois => keys.just_pressed(KeyCode::KeyP),
        };
        let clicked = click_phys.is_some_and(|pt| node.contains_point(*tf, pt));
        if key_pressed || clicked {
            bg.0 = chip_bg(toggle_hit(&mut state, toggle));
            state.dragging = false;
            state.dirty = true;
        }
    }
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
            MapAction::Close => {
                state.open = false;
            }
        }
    }
}

fn collect_pins(region: &RegionalWorld, state: &RegionMapState, player: Point) -> Vec<MapPin> {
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
        for mega in region.megaprojects() {
            pins.push(MapPin {
                world_pos: mega.anchor,
                color: [224, 158, 18],
                ring: [32, 24, 12],
                radius: 6,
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

fn sync_and_render_region_map(
    expedition: Res<Expedition>,
    windows: Query<&Window>,
    mut images: ResMut<Assets<Image>>,
    mut state: ResMut<RegionMapState>,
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
    let pins = collect_pins(region, &state, player);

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

    if let Some(handle) = &state.image
        && let Some(mut img) = images.get_mut(handle)
    {
        img.data = Some(canvas.to_rgba());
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
            body.push_str(&format!(
                "Region: {} sites | {} lakes | {} roads\nPOIs: {} 3rd places | {} venues | {} mega",
                atlas.settlements().len(),
                atlas.lakes().len() + inland_lakes,
                atlas.roads().len() + region.gravity_road_links().len(),
                region.third_places().len(),
                region.modular_variants().len(),
                region.megaprojects().len(),
            ));
            t.0 = body;
        }
    }

    if let (Ok(mut lt), Ok(mut lb)) = (leg_title_q.single_mut(), leg_body_q.single_mut()) {
        if state.zoom_tier == 3 {
            lt.0 = "DISTRICT ZONING LEGEND (Z4)".into();
            lb.0 = "Amber: Arterial / Beltway\nYellow: Collector   White: Local\nTaupe: Mid-block Alley\nPeach: Commercial   Blue: Civic\nGreen: Pocket Park   Grey: Residential\nCrimson: Core Heart   Blue: Satellite".into();
        } else {
            lt.0 = "TERRAIN & NETWORK LEGEND".into();
            lb.0 = "Amber: Highway   Yellow: Collector\nTeal: Curved v8a Gravity Chord\nSage: Wetland   Green: Woodland\nBlue: Great Lake / Kettles / Rivers\nCrimson: Metro   Coral: Regional\nCyan: Player   Violet: v9a | Gold: Mega".into();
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
