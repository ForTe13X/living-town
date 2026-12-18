//! Camera-relative rain precipitation streak renderer with indoor/shelter culling.
#![warn(clippy::unwrap_used)]

use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use sandbox_world::{VehicleCutawayKind, WeatherKind};
use worldgen::Terrain;

use crate::{
    Expedition, SimSet, assembly_view::SyncParallelViews, lighting_cycle::CircadianLightingState,
};

const STREAK_COUNT: usize = 540;
const VOLUME_HALF_XZ: f32 = 17.5;
const VOLUME_HEIGHT: f32 = 13.0;

#[derive(Component)]
struct RainStreakLayer;

#[derive(Resource, Default)]
struct RainState {
    entity: Option<Entity>,
    mesh: Option<Handle<Mesh>>,
    material: Option<Handle<StandardMaterial>>,
    phase: f32,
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

#[derive(Default)]
pub struct RainPlugin;

impl Plugin for RainPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RainState>().add_systems(
            Update,
            sync.in_set(RainSyncSet)
                .in_set(SimSet::SyncViews)
                .after(SyncParallelViews)
                .after(crate::lighting_cycle::sync)
                .run_if(resource_exists::<Expedition>),
        );
    }
}

fn hash_u32(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x & 0x00ff_ffff) as f32 / 16_777_216.0
}

fn build_rain_mesh(phase: f32, storm: bool) -> Mesh {
    // 6-vertex tapered ribbon per droplet so both ends feather to zero alpha cleanly
    // instead of drawing chunky, blunt opaque vertical sticks.
    let mut positions = Vec::with_capacity(STREAK_COUNT * 6);
    let mut normals = Vec::with_capacity(STREAK_COUNT * 6);
    let mut colors = Vec::with_capacity(STREAK_COUNT * 6);
    let mut indices = Vec::with_capacity(STREAK_COUNT * 12);

    let base_len = if storm { 1.12 } else { 0.80 };
    let slant_x = if storm { 0.28 } else { 0.13 };
    let slant_z = if storm { 0.14 } else { 0.06 };
    let half_w = if storm { 0.0054_f32 } else { 0.0042_f32 };
    let peak_alpha = if storm { 0.42 } else { 0.34 };

    for i in 0..STREAK_COUNT {
        let base = i as u32 * 6;
        let rx = (hash_u32(i as u32 * 3 + 1) * 2.0 - 1.0) * VOLUME_HALF_XZ;
        let rz = (hash_u32(i as u32 * 3 + 2) * 2.0 - 1.0) * VOLUME_HALF_XZ;
        let y_off = hash_u32(i as u32 * 3 + 3);
        let len_jit = 0.78 + 0.44 * hash_u32(i as u32 * 7 + 11);
        let streak_len = base_len * len_jit;
        let speed = 1.0 + 0.38 * hash_u32(i as u32 * 5 + 7);
        let y = (1.0 - (y_off + phase * speed).fract()) * VOLUME_HEIGHT - 1.0;

        let bottom = Vec3::new(rx, y, rz);
        let top = Vec3::new(
            rx + slant_x * streak_len,
            y + streak_len,
            rz + slant_z * streak_len,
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

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

fn sync(
    mut commands: Commands,
    time: Res<Time>,
    expedition: Res<Expedition>,
    lighting: Option<Res<CircadianLightingState>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut state: ResMut<RainState>,
    mut layer_q: Query<(&mut Transform, &mut Visibility), With<RainStreakLayer>>,
) {
    let world = &expedition.world;
    let weather = if crate::assembly_view::non_grid::weather_showcase_override()
        == crate::assembly_view::non_grid::WEATHER_SHOWCASE_WET_PUDDLES
    {
        WeatherKind::Rain
    } else {
        lighting
            .as_deref()
            .map_or_else(|| world.weather().kind, |l| l.weather_kind)
    };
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
    state.phase = (state.phase + time.delta_secs() * speed) % 100.0;

    let focus =
        crate::vehicle_rider_position(world, expedition.render_origin).unwrap_or_else(|| {
            crate::explorer_position(world) - crate::ground(expedition.render_origin)
        });

    let phase = state.phase;
    let mesh_handle = state
        .mesh
        .get_or_insert_with(|| meshes.add(build_rain_mesh(phase, storm)))
        .clone();
    if let Some(mut mesh) = meshes.get_mut(&mesh_handle) {
        *mesh = build_rain_mesh(phase, storm);
    }

    let mat_handle = state
        .material
        .get_or_insert_with(|| {
            materials.add(StandardMaterial {
                base_color: Color::srgba(0.76, 0.85, 0.96, 0.85),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                cull_mode: None,
                ..default()
            })
        })
        .clone();

    if let Some(entity) = state.entity
        && let Ok((mut tf, mut vis)) = layer_q.get_mut(entity)
    {
        tf.translation = focus;
        vis.set_if_neq(Visibility::Inherited);
    } else {
        let entity = commands
            .spawn((
                RainStreakLayer,
                Mesh3d(mesh_handle),
                MeshMaterial3d(mat_handle),
                NotShadowCaster,
                Transform::from_translation(focus),
                Visibility::Inherited,
            ))
            .id();
        state.entity = Some(entity);
    }
}
