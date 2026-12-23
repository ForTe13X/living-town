//! Camera-relative rain precipitation streak renderer with indoor/shelter culling
//! and zero per-frame CPU mesh reallocation (single static prebuilt periodic volume).
#![warn(clippy::unwrap_used)]

use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use sandbox_world::{PrecipitationState, VehicleCutawayKind, WeatherKind};
use worldgen::Terrain;

use crate::{
    Expedition, SimSet, assembly_view::SyncParallelViews, lighting_cycle::CircadianLightingState,
};

const STREAK_COUNT: usize = 540;
const BASE_STREAK_COUNT: usize = STREAK_COUNT / 2;
const VOLUME_HALF_XZ: f32 = 17.5;
const VOLUME_HEIGHT: f32 = 13.0;
const BASE_SLANT_X: f32 = 0.14;
const BASE_SLANT_Z: f32 = 0.07;

#[derive(Component)]
struct RainStreakLayer;

#[derive(Resource, Default)]
struct RainState {
    entity: Option<Entity>,
    mesh: Option<Handle<Mesh>>,
    material: Option<Handle<StandardMaterial>>,
    phase: f32,
    mesh_builds: u64,
}

/// Inspect the cached static rain volume [`AssetId<Mesh>`] (stable across frames; zero swaps).
pub fn active_rain_mesh_id(world: &World) -> Option<AssetId<Mesh>> {
    world
        .get_resource::<RainState>()
        .and_then(|s| s.mesh.as_ref().map(Handle::id))
}

/// Inspect the cached rain [`AssetId<StandardMaterial>`] (stable across frames; zero swaps).
pub fn active_rain_material_id(world: &World) -> Option<AssetId<StandardMaterial>> {
    world
        .get_resource::<RainState>()
        .and_then(|s| s.material.as_ref().map(Handle::id))
}

/// Total number of rain volume meshes built since startup (`<= 1` across the entire session).
pub fn rain_mesh_build_count(world: &World) -> u64 {
    world
        .get_resource::<RainState>()
        .map_or(0, |s| s.mesh_builds)
}

pub fn should_render_rain(
    weather: WeatherKind,
    player_level: i8,
    indoors: bool,
    cutaway: Option<VehicleCutawayKind>,
    terrain: Terrain,
) -> bool {
    matches!(weather, WeatherKind::Rain | WeatherKind::Storm)
        && player_level <= 0
        && !indoors
        && cutaway.is_none()
        && terrain != Terrain::Floor
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct RainSyncSet;

/// Live per-world surface weather drying tracker that dirties loaded chunks whenever
/// snowpack or wet-puddle visual regimes transition during ordinary gameplay.
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct SurfaceWeatherState {
    pub hours_since_rain: Option<f32>,
    last_tick: Option<u64>,
    last_surface_sig: Option<(bool, u8, u16)>,
}

#[derive(Default)]
pub struct RainPlugin;

impl Plugin for RainPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RainState>()
            .init_resource::<SurfaceWeatherState>()
            .add_systems(
                Update,
                (
                    sync_surface_weather_chunks
                        .in_set(SimSet::Rebase)
                        .after(crate::streaming::rebase_origin)
                        .run_if(resource_exists::<Expedition>)
                        .run_if(crate::native_movie::fixed::gameplay_step),
                    sync.in_set(RainSyncSet)
                        .in_set(SimSet::SyncViews)
                        .after(SyncParallelViews)
                        .after(crate::lighting_cycle::sync)
                        .run_if(resource_exists::<Expedition>),
                ),
            );
    }
}

fn sync_surface_weather_chunks(
    mut expedition: ResMut<Expedition>,
    mut surface: ResMut<SurfaceWeatherState>,
) {
    let weather = expedition.world.weather();
    let tick = expedition.world.inhabitant_tick();
    let delta_ticks = surface
        .last_tick
        .map_or(0, |prev| tick.saturating_sub(prev));
    surface.last_tick = Some(tick);

    let is_liquid_rain = matches!(
        weather.precipitation_state,
        PrecipitationState::LightRain | PrecipitationState::Rain | PrecipitationState::HeavyStorm
    );
    if is_liquid_rain {
        surface.hours_since_rain = Some(0.0);
    } else if weather.precipitation_state == PrecipitationState::Snow
        || weather.kind == WeatherKind::ColdSnap
        || weather.ambient_temp_c() <= 0.0
    {
        surface.hours_since_rain = None;
    } else if let Some(hours) = surface.hours_since_rain.as_mut() {
        // `60` simulation ticks = `1` simulated hour (`TICKS_PER_WEATHER_STEP`).
        *hours += (delta_ticks as f32) / 60.0;
        if *hours >= 18.0 {
            surface.hours_since_rain = None;
        }
    }

    let snow_active =
        crate::assembly_view::non_grid::evaluate_active_winter_snow(&expedition.world, 24.0, 0)
            .active;
    let puddle_bucket = (crate::assembly_view::non_grid::evaluate_active_wet_puddles_with_drying(
        &expedition.world,
        surface.hours_since_rain,
    )
    .coverage_01
        * 5.0)
        .round() as u8;
    let sig = (snow_active, puddle_bucket, weather.season_day);
    if surface.last_surface_sig.is_some_and(|prev| prev != sig) {
        let loaded: Vec<_> = expedition.views.keys().copied().collect();
        expedition.dirty.extend(loaded);
    }
    surface.last_surface_sig = Some(sig);
}

fn hash_u32(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x & 0x00ff_ffff) as f32 / 16_777_216.0
}

/// Build ONE static periodic rain volume mesh tiled twice along the fall vector
/// `(BASE_SLANT_X, 1.0, BASE_SLANT_Z) * VOLUME_HEIGHT`.
/// Scrolling `Transform` by `-phase * fall_vec` loops seamlessly with zero CPU allocations per frame.
fn build_static_rain_mesh() -> Mesh {
    let total_streaks = BASE_STREAK_COUNT * 2;
    let mut positions = Vec::with_capacity(total_streaks * 6);
    let mut normals = Vec::with_capacity(total_streaks * 6);
    let mut uvs = Vec::with_capacity(total_streaks * 6);
    let mut colors = Vec::with_capacity(total_streaks * 6);
    let mut indices = Vec::with_capacity(total_streaks * 12);

    let base_len = 0.86_f32;
    let half_w = 0.0046_f32;
    let peak_alpha = 0.38_f32;
    let tile_step = Vec3::new(
        BASE_SLANT_X * VOLUME_HEIGHT,
        VOLUME_HEIGHT,
        BASE_SLANT_Z * VOLUME_HEIGHT,
    );

    let mut streak_cursor = 0u32;
    for tile in 0..2 {
        let tile_offset = tile_step * (tile as f32);
        for i in 0..BASE_STREAK_COUNT {
            let base = streak_cursor * 6;
            streak_cursor += 1;

            let rx = (hash_u32(i as u32 * 3 + 1) * 2.0 - 1.0) * VOLUME_HALF_XZ;
            let rz = (hash_u32(i as u32 * 3 + 2) * 2.0 - 1.0) * VOLUME_HALF_XZ;
            let y_off = hash_u32(i as u32 * 3 + 3) * VOLUME_HEIGHT - 1.0;
            let len_jit = 0.78 + 0.44 * hash_u32(i as u32 * 7 + 11);
            let streak_len = base_len * len_jit;

            let bottom = Vec3::new(rx, y_off, rz) + tile_offset;
            let top = bottom
                + Vec3::new(
                    BASE_SLANT_X * streak_len,
                    streak_len,
                    BASE_SLANT_Z * streak_len,
                );
            let mid = bottom.lerp(top, 0.26);
            let side_mid = Vec3::new(-half_w, 0.0, half_w);
            let side_tip = side_mid * 0.28;
            let a = peak_alpha * (0.72 + 0.28 * hash_u32(i as u32 * 11 + 19));

            positions.extend([
                (bottom + side_tip).to_array(),
                (bottom - side_tip).to_array(),
                (mid + side_mid).to_array(),
                (mid - side_mid).to_array(),
                (top + side_tip).to_array(),
                (top - side_tip).to_array(),
            ]);
            normals.extend([[0.0, 0.707, 0.707]; 6]);
            uvs.extend([
                [0.0, 0.0],
                [1.0, 0.0],
                [0.0, 0.26],
                [1.0, 0.26],
                [0.0, 1.0],
                [1.0, 1.0],
            ]);
            let tint_clear = [0.76, 0.85, 0.96, 0.0];
            let tint_core = [0.80, 0.88, 0.98, a];
            colors.extend([
                tint_clear, tint_clear, tint_core, tint_core, tint_clear, tint_clear,
            ]);
            indices.extend([
                base,
                base + 1,
                base + 3,
                base,
                base + 3,
                base + 2,
                base + 2,
                base + 3,
                base + 5,
                base + 2,
                base + 5,
                base + 4,
            ]);
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

fn sync(
    mut commands: Commands,
    time: Res<Time>,
    expedition: Res<Expedition>,
    lighting: Option<Res<CircadianLightingState>>,
    server: Option<Res<AssetServer>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut state: ResMut<RainState>,
    mut layer_q: Query<(&mut Transform, &mut Visibility), With<RainStreakLayer>>,
) {
    let world = &expedition.world;
    let weather = lighting
        .as_deref()
        .map_or_else(|| world.weather().kind, |l| l.weather_kind);
    let visible = should_render_rain(
        weather,
        world.player_level(),
        world.active_building_plan().is_some(),
        world.vehicle_cutaway_target(),
        world.tile(world.player()).terrain,
    );

    if !visible {
        if let Some(entity) = state.entity
            && let Ok((_, mut vis)) = layer_q.get_mut(entity)
        {
            vis.set_if_neq(Visibility::Hidden);
        }
        return;
    }

    let storm = weather == WeatherKind::Storm;
    let speed = if storm { 1.85 } else { 1.35 };
    state.phase = (state.phase + time.delta_secs() * speed).rem_euclid(1.0);

    let focus =
        crate::vehicle_rider_position(world, expedition.render_origin).unwrap_or_else(|| {
            crate::explorer_position(world) - crate::ground(expedition.render_origin)
        });

    // Build once and reuse forever: zero per-frame Assets<Mesh> reallocations or handle swaps.
    let mesh_handle = if let Some(ref handle) = state.mesh {
        handle.clone()
    } else {
        state.mesh_builds += 1;
        let handle = meshes.add(build_static_rain_mesh());
        state.mesh = Some(handle.clone());
        handle
    };

    let mat_handle = state
        .material
        .get_or_insert_with(|| {
            let streak_tex = server.as_deref().map_or_else(Handle::default, |s| {
                s.load("kits/surfaces/alpine-neve-snow-Diffuse.ktx2")
            });
            materials.add(StandardMaterial {
                base_color: Color::srgba(0.76, 0.85, 0.96, 0.85),
                base_color_texture: Some(streak_tex),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                cull_mode: None,
                ..default()
            })
        })
        .clone();

    let fall_dist = state.phase * VOLUME_HEIGHT;
    let local_scroll = Vec3::new(
        -BASE_SLANT_X * fall_dist,
        -fall_dist,
        -BASE_SLANT_Z * fall_dist,
    );
    let rotation = if storm {
        Quat::from_euler(EulerRot::YXZ, 0.0, 0.04, -0.09)
    } else {
        Quat::IDENTITY
    };
    let scale = if storm {
        Vec3::new(1.0, 1.32, 1.0)
    } else {
        Vec3::ONE
    };
    let translation = focus + rotation * (local_scroll * scale);

    if let Some(entity) = state.entity
        && let Ok((mut tf, mut vis)) = layer_q.get_mut(entity)
    {
        tf.translation = translation;
        tf.rotation = rotation;
        tf.scale = scale;
        vis.set_if_neq(Visibility::Inherited);
    } else {
        let entity = commands
            .spawn((
                RainStreakLayer,
                Mesh3d(mesh_handle),
                MeshMaterial3d(mat_handle),
                NotShadowCaster,
                Transform {
                    translation,
                    rotation,
                    scale,
                },
                Visibility::Inherited,
            ))
            .id();
        state.entity = Some(entity);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandbox_world::Sandbox;

    #[test]
    fn rain_uses_single_static_mesh_with_zero_per_frame_allocations_or_handle_swaps() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<RainState>();
        let mut world = Sandbox::new(42);
        let start = world.player();
        let _ = world.move_near_outdoor(start, 16);
        world.set_weather_override(Some(WeatherKind::Rain));
        app.insert_resource(Expedition::test_instance(world));
        app.insert_resource(CircadianLightingState {
            weather_kind: WeatherKind::Rain,
            ..default()
        });
        app.add_systems(Update, sync);

        app.update();
        let first_mesh_id = active_rain_mesh_id(app.world()).expect("static rain mesh created");
        let first_mat_id = active_rain_material_id(app.world()).expect("rain material created");
        let mesh_len_after_first = app.world().resource::<Assets<Mesh>>().len();
        let mat_len_after_first = app.world().resource::<Assets<StandardMaterial>>().len();
        assert_eq!(rain_mesh_build_count(app.world()), 1);

        let mut prev_y: Option<f32> = None;
        let mut moved = false;
        for frame in 0..30 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
            if frame == 15 {
                app.world_mut()
                    .resource_mut::<CircadianLightingState>()
                    .weather_kind = WeatherKind::Storm;
            }
            app.update();

            assert_eq!(
                active_rain_mesh_id(app.world()),
                Some(first_mesh_id),
                "rain mesh handle must never swap on frame {frame}"
            );
            assert_eq!(
                active_rain_material_id(app.world()),
                Some(first_mat_id),
                "rain material handle must never swap on frame {frame}"
            );
            assert_eq!(
                app.world().resource::<Assets<Mesh>>().len(),
                mesh_len_after_first,
                "Assets<Mesh> must not grow during rain ticks"
            );
            assert_eq!(
                app.world().resource::<Assets<StandardMaterial>>().len(),
                mat_len_after_first,
                "Assets<StandardMaterial> must not grow during rain ticks"
            );
            assert_eq!(rain_mesh_build_count(app.world()), 1);

            let mut q = app
                .world_mut()
                .query_filtered::<&Transform, With<RainStreakLayer>>();
            let tf = q.single(app.world()).expect("rain layer entity");
            if let Some(py) = prev_y
                && (tf.translation.y - py).abs() > 1e-4
            {
                moved = true;
            }
            prev_y = Some(tf.translation.y);
        }
        assert!(moved, "static rain volume must scroll via Transform");
    }
}
