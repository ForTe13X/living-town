//! v18b Physical Rayleigh+Mie Sky Dome & Soft FBM Cumulus Hemisphere coupled to
//! `CircadianLightingState`, `WeatherKind`, and `ClearColor`.
//!
//! Renders an inward-facing smooth UV-sphere (`radius = 10.5 km`) centered on the active
//! `Camera3d` every frame (so it surrounds the viewer seamlessly at any altitude from sea level
//! up to `2,400 m` glaciated alpine peaks) with a `512x256` procedural physical sky + multi-octave
//! soft FBM cumulus cloud texture. Strictly hidden in Orthographic mode (`near = -2000 m`), while
//! dynamically syncing `ClearColor` to the sky horizon tint in Perspective/ArchViz mode so zero
//! black sky void pixels can ever appear.
#![warn(clippy::unwrap_used)]

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    light::{NotShadowCaster, NotShadowReceiver},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use sandbox_world::WeatherKind;
use std::f32::consts::{PI, TAU};

use crate::{Expedition, SimSet, lighting_cycle::CircadianLightingState, rain::RainSyncSet};

#[derive(Component)]
struct SkyCloudCanopy;

#[derive(Resource, Default)]
struct CloudCanopyState {
    entity: Option<Entity>,
    material: Option<Handle<StandardMaterial>>,
    drift: f32,
}

#[derive(Default)]
pub struct CloudsPlugin;

impl Plugin for CloudsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CloudCanopyState>().add_systems(
            Update,
            sync.in_set(SimSet::SyncViews)
                .after(RainSyncSet)
                .run_if(resource_exists::<Expedition>),
        );
    }
}

#[inline]
fn hash2(ix: i32, iy: i32) -> f32 {
    let mut n = (ix.wrapping_mul(374_761_393)).wrapping_add(iy.wrapping_mul(668_265_263)) as u32;
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) & 0x00ff_ffff) as f32 / 16_777_216.0
}

fn value_noise_periodic(x: f32, y: f32, period_x: i32) -> f32 {
    let fx = x.floor();
    let fy = y.floor();
    let tx = x - fx;
    let ty = y - fy;
    let sx = tx * tx * (3.0 - 2.0 * tx);
    let sy = ty * ty * (3.0 - 2.0 * ty);
    let ix0 = (fx as i32).rem_euclid(period_x);
    let ix1 = (ix0 + 1).rem_euclid(period_x);
    let iy0 = fy as i32;
    let iy1 = iy0 + 1;
    let a = hash2(ix0, iy0);
    let b = hash2(ix1, iy0);
    let c = hash2(ix0, iy1);
    let d = hash2(ix1, iy1);
    let top = a + (b - a) * sx;
    let bot = c + (d - c) * sx;
    top + (bot - top) * sy
}

fn fbm_sky(u: f32, v: f32) -> f32 {
    // Seamlessly tileable across longitude `u in [0, 1)`.
    let mut sum = 0.0_f32;
    let mut amp = 0.52_f32;
    let mut freq = 6;
    for oct in 0..5 {
        let px = freq;
        let x = u * px as f32 + oct as f32 * 1.73;
        let y = v * (px as f32 * 0.55) + oct as f32 * 3.19;
        sum += value_noise_periodic(x, y, px) * amp;
        amp *= 0.50;
        freq *= 2;
    }
    sum
}

/// Builds a high-resolution equirectangular (`512x256`) procedural Rayleigh + Mie sky gradient
/// with soft multi-octave FBM cumulus bands that blend cleanly into the atmospheric horizon.
fn build_sky_dome_image() -> Image {
    const W: usize = 512;
    const H: usize = 256;
    let mut rgba = vec![255u8; W * H * 4];
    for py in 0..H {
        // v = 0 at zenith (+Y), v = 0.5 at horizon (Y = 0), v = 1 at nadir (-Y).
        let v = (py as f32 + 0.5) / H as f32;
        let elev = ((0.5 - v) * 2.0).clamp(-1.0, 1.0); // +1 zenith, 0 horizon, -1 nadir
        let above = elev.max(0.0);
        // Physical Rayleigh zenith -> warm bright Mie horizon haze.
        let zenith = [0.22_f32, 0.45, 0.80];
        let mid_sky = [0.46_f32, 0.68, 0.90];
        let horizon = [0.80_f32, 0.87, 0.93];
        let nadir = [0.66_f32, 0.72, 0.78];

        let sky_rgb = if elev >= 0.0 {
            let t_low = (above / 0.28).clamp(0.0, 1.0);
            let t_high = ((above - 0.22) / 0.78).clamp(0.0, 1.0);
            let low = [
                horizon[0] + (mid_sky[0] - horizon[0]) * t_low.powf(0.68),
                horizon[1] + (mid_sky[1] - horizon[1]) * t_low.powf(0.68),
                horizon[2] + (mid_sky[2] - horizon[2]) * t_low.powf(0.68),
            ];
            [
                low[0] + (zenith[0] - low[0]) * t_high.powf(0.85),
                low[1] + (zenith[1] - low[1]) * t_high.powf(0.85),
                low[2] + (zenith[2] - low[2]) * t_high.powf(0.85),
            ]
        } else {
            let t = (-elev).clamp(0.0, 1.0);
            [
                horizon[0] + (nadir[0] - horizon[0]) * t,
                horizon[1] + (nadir[1] - horizon[1]) * t,
                horizon[2] + (nadir[2] - horizon[2]) * t,
            ]
        };

        // Soft cumulus cloud belt concentrated between 8 deg and 68 deg above horizon.
        let cloud_band = ((above - 0.05) / 0.16).clamp(0.0, 1.0)
            * (1.0 - ((above - 0.72) / 0.28).clamp(0.0, 1.0));

        for px in 0..W {
            let u = px as f32 / W as f32;
            let n_base = fbm_sky(u, v * 1.65);
            let n_detail = fbm_sky(u * 2.0 + 0.17, v * 3.10 + 0.41);
            let density = ((n_base * 0.76 + n_detail * 0.24 - 0.49) / 0.26).clamp(0.0, 1.0);
            let wisp = density * density * (3.0 - 2.0 * density) * cloud_band * 0.84;
            // Subtle sunlit top vs soft silver-blue base shading inside each cumulus puff.
            let puff_light = (0.86 + 0.14 * n_detail).clamp(0.82, 1.0);
            let cloud_rgb = [0.99 * puff_light, 0.98 * puff_light, 0.97 * puff_light];

            let r = (sky_rgb[0] + (cloud_rgb[0] - sky_rgb[0]) * wisp).clamp(0.0, 1.0);
            let g = (sky_rgb[1] + (cloud_rgb[1] - sky_rgb[1]) * wisp).clamp(0.0, 1.0);
            let b = (sky_rgb[2] + (cloud_rgb[2] - sky_rgb[2]) * wisp).clamp(0.0, 1.0);

            let idx = (py * W + px) * 4;
            rgba[idx] = (r * 255.0).round() as u8;
            rgba[idx + 1] = (g * 255.0).round() as u8;
            rgba[idx + 2] = (b * 255.0).round() as u8;
            rgba[idx + 3] = 255;
        }
    }
    let mut img = Image::new(
        Extent3d {
            width: W as u32,
            height: H as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    img
}

fn build_sky_dome_mesh(radius: f32) -> Mesh {
    const SEG_U: usize = 48;
    const SEG_V: usize = 24;
    let mut positions = Vec::with_capacity((SEG_U + 1) * (SEG_V + 1));
    let mut normals = Vec::with_capacity((SEG_U + 1) * (SEG_V + 1));
    let mut uvs = Vec::with_capacity((SEG_U + 1) * (SEG_V + 1));
    let mut indices = Vec::with_capacity(SEG_U * SEG_V * 6);

    for iv in 0..=SEG_V {
        let v = iv as f32 / SEG_V as f32;
        let theta = v * PI; // 0 = zenith (+Y), PI = nadir (-Y)
        let sin_t = theta.sin();
        let cos_t = theta.cos();
        for iu in 0..=SEG_U {
            let u = iu as f32 / SEG_U as f32;
            let phi = u * TAU;
            let dir = Vec3::new(sin_t * phi.cos(), cos_t, sin_t * phi.sin());
            positions.push((dir * radius).to_array());
            normals.push((-dir).to_array());
            uvs.push([u, v]);
        }
    }

    let stride = (SEG_U + 1) as u32;
    for iv in 0..SEG_V as u32 {
        for iu in 0..SEG_U as u32 {
            let a = iv * stride + iu;
            let b = a + 1;
            let c = (iv + 1) * stride + iu;
            let d = c + 1;
            // Inward-facing winding visible from inside the dome.
            indices.extend([a, b, d, a, d, c]);
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

#[allow(clippy::too_many_arguments)]
fn sync(
    mut commands: Commands,
    time: Res<Time>,
    expedition: Res<Expedition>,
    lighting: Option<Res<CircadianLightingState>>,
    mut clear_color: Option<ResMut<ClearColor>>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut state: ResMut<CloudCanopyState>,
    camera_q: Query<&GlobalTransform, With<Camera3d>>,
    mut canopy_q: Query<(&mut Transform, &mut Visibility), With<SkyCloudCanopy>>,
) {
    let (Some(meshes), Some(images), Some(materials)) = (
        meshes.as_deref_mut(),
        images.as_deref_mut(),
        materials.as_deref_mut(),
    ) else {
        return;
    };
    let weather = lighting
        .as_deref()
        .map_or_else(|| expedition.world.weather().kind, |l| l.weather_kind);
    let daylight = lighting.as_deref().map_or(1.0, |l| l.daylight_factor);
    let sun_elev = lighting.as_deref().map_or(45.0, |l| l.sun_elevation_deg);
    let golden = (1.0 - ((sun_elev - 9.0).abs() / 13.0)).clamp(0.0, 1.0) * (0.25 + 0.75 * daylight);

    let weather_tint = match weather {
        WeatherKind::Clear | WeatherKind::ColdSnap => [1.0, 1.0, 1.0],
        WeatherKind::Overcast => [0.76, 0.79, 0.84],
        WeatherKind::Fog => [0.82, 0.85, 0.89],
        WeatherKind::Rain => [0.60, 0.64, 0.70],
        WeatherKind::Storm => [0.42, 0.46, 0.54],
    };
    let dusk = (1.0 - daylight).clamp(0.0, 1.0);
    // Physical exposure scaling so the unlit sky dome stays luminous under AgX EV100 (~12.5-14.5).
    let ev100 = lighting.as_deref().map_or(13.0, |l| l.exposure_ev100);
    let sky_gain = (2.0_f32.powf((ev100 - 11.2).clamp(-2.0, 4.0))).clamp(0.55, 8.5);
    let r = (weather_tint[0] * (1.0 - dusk * 0.84) + golden * 0.26).clamp(0.05, 1.15);
    let g = (weather_tint[1] * (1.0 - dusk * 0.82) + golden * 0.11).clamp(0.06, 1.10);
    let b = (weather_tint[2] * (1.0 - dusk * 0.70) - golden * 0.08).clamp(0.10, 1.10);
    let sky_tint = Color::linear_rgb(r * sky_gain, g * sky_gain, b * sky_gain);

    let speed = match weather {
        WeatherKind::Storm => 0.0028,
        WeatherKind::Rain => 0.0016,
        _ => 0.0007,
    };
    state.drift = (state.drift + time.delta_secs() * speed) % TAU;

    let cam_pos = camera_q.single().map_or_else(
        |_| crate::explorer_position(&expedition.world) - crate::ground(expedition.render_origin),
        |gt| gt.translation(),
    );
    let show_sky = expedition.is_archviz();
    let geo_outdoor = matches!(
        expedition.world.worldgen(),
        sandbox_world::WorldSource::Region(region) if region.features().geology_v3
    ) && expedition.world.active_building_plan().is_none();
    if let Some(cc) = clear_color.as_deref_mut() {
        cc.0 = if show_sky || geo_outdoor {
            Color::srgb(
                (0.56 * r).clamp(0.04, 0.92),
                (0.70 * g).clamp(0.06, 0.94),
                (0.84 * b).clamp(0.10, 0.98),
            )
        } else {
            Color::srgb(0.035, 0.075, 0.075)
        };
    }

    let desired_vis = if show_sky {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    let desired_tf =
        Transform::from_translation(cam_pos).with_rotation(Quat::from_rotation_y(state.drift));

    if let (Some(entity), Some(mat_h)) = (state.entity, state.material.as_ref()) {
        if let Some(mut mat) = materials.get_mut(mat_h) {
            mat.base_color = sky_tint;
        }
        if let Ok((mut tf, mut vis)) = canopy_q.get_mut(entity) {
            *tf = desired_tf;
            vis.set_if_neq(desired_vis);
            return;
        }
    }

    let mesh = meshes.add(build_sky_dome_mesh(10_500.0));
    let tex = images.add(build_sky_dome_image());
    let material = materials.add(StandardMaterial {
        base_color: sky_tint,
        base_color_texture: Some(tex),
        unlit: true,
        fog_enabled: false,
        cull_mode: None,
        ..default()
    });
    let entity = commands
        .spawn((
            SkyCloudCanopy,
            Mesh3d(mesh),
            MeshMaterial3d(material.clone()),
            desired_tf,
            desired_vis,
            NotShadowCaster,
            NotShadowReceiver,
        ))
        .id();
    state.entity = Some(entity);
    state.material = Some(material);
}
