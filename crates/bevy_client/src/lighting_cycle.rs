//! P5.2 Dynamic circadian lighting, physical sun arc, weather fog/lux, auto streetlights,
//! and night window/interior lamp modulation coupled to `WorldClock` and `WeatherState`.
#![warn(clippy::unwrap_used)]

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::{
    camera::Exposure,
    light::AtmosphereEnvironmentMapLight,
    pbr::{DistanceFog, FogFalloff},
    post_process::bloom::Bloom,
    prelude::*,
    render::view::ColorGrading,
};
use sandbox_world::{
    PrecipitationState, Season, WeatherKind, WeatherState, WorldSource, clock::WorldClock,
};
use worldgen::{Point, regional::UtilityKind};

use crate::{
    Expedition, LaunchVisuals, SimSet,
    assembly_view::{FLOOR, SyncParallelViews, quality::QualityTier, subway},
    ground, native_movie,
};

const MAX_STREET_LAMPS: usize = 32;
const STREET_LAMP_HEIGHT: f32 = 3.30;
const STREET_LAMP_LUMENS: f32 = 46_000.0;
const STREET_LAMP_RANGE: f32 = 19.5;

#[derive(Component, Clone, Copy, Debug)]
pub struct StreetLamp {
    pub base_intensity: f32,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct NightWindowLamp {
    pub base_intensity: f32,
}

#[derive(Component, Clone, Copy, Debug)]
struct ManagedStreetLamp {
    point: Point,
}

#[derive(Resource, Default)]
struct StreetLampPool {
    origin: Option<Point>,
    anchor_chunk: Option<worldgen::ChunkCoord>,
    curbside_count: usize,
    entities: Vec<Entity>,
}

/// Live computed lighting and atmospheric telemetry for the current `WorldClock` + `WeatherState`.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct CircadianLightingState {
    pub minute_of_day: u16,
    pub daylight_factor: f32,
    pub sun_elevation_deg: f32,
    pub sun_azimuth_deg: f32,
    pub sun_direction: Vec3,
    pub sun_illuminance: f32,
    pub sun_color: Color,
    pub ambient_brightness: f32,
    pub ambient_color: Color,
    pub atmosphere_ibl_intensity: f32,
    pub exposure_ev100: f32,
    pub fog_color: Color,
    pub fog_visibility_m: f32,
    pub streetlights_on: bool,
    pub street_lamp_factor: f32,
    pub interior_lamps_on: bool,
    pub power_on: bool,
    pub ambient_temp_c: f32,
    pub weather_kind: WeatherKind,
    pub season: Season,
    pub studio_override: bool,
}

impl Default for CircadianLightingState {
    fn default() -> Self {
        compute_circadian_lighting(
            WorldClock::default(),
            WeatherState {
                kind: WeatherKind::Clear,
                season: Season::Spring,
                season_day: 90,
                ambient_temp_c_tenths: 165,
                wind_exposure: 200,
                precipitation: 0,
                precipitation_state: PrecipitationState::None,
                solar_aspect_deg: 180,
                insolation: 850,
                lake_moderation: 0,
                runoff_factor: 400,
                moisture: 400,
            },
            QualityTier::Balanced,
            None,
            false,
            true,
        )
    }
}

pub struct CircadianLightingPlugin;

impl Plugin for CircadianLightingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CircadianLightingState>()
            .init_resource::<StreetLampPool>()
            .add_systems(
                Update,
                (sync, sync_street_lamp_pool)
                    .chain()
                    .in_set(SimSet::SyncViews)
                    .after(SyncParallelViews)
                    .run_if(resource_exists::<Expedition>)
                    .run_if(native_movie::fixed::gameplay_step),
            );
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        lerp(a[0], b[0], t),
        lerp(a[1], b[1], t),
        lerp(a[2], b[2], t),
    ]
}

fn weather_lux_scale(kind: WeatherKind, insolation: u16) -> f32 {
    let base = match kind {
        WeatherKind::Clear => 1.0,
        WeatherKind::ColdSnap => 0.92,
        WeatherKind::Overcast => 0.34,
        WeatherKind::Fog => 0.28,
        WeatherKind::Rain => 0.23,
        WeatherKind::Storm => 0.14,
    };
    let insolation_norm = (f32::from(insolation) / 1000.0).clamp(0.0, 1.0);
    base * (0.55 + 0.45 * insolation_norm)
}

fn weather_fog_visibility(kind: WeatherKind, day_presence: f32) -> f32 {
    let clear_vis = lerp(190.0, 360.0, day_presence);
    match kind {
        WeatherKind::Clear | WeatherKind::ColdSnap => clear_vis,
        WeatherKind::Overcast => clear_vis.min(220.0),
        WeatherKind::Rain => 145.0,
        WeatherKind::Storm => 92.0,
        WeatherKind::Fog => 52.0,
    }
}

/// Pure deterministic computation of sun arc, lux, Kelvin color, atmosphere IBL, exposure,
/// fog visibility, and streetlight/interior lamp state from `WorldClock` + `WeatherState`.
pub fn compute_circadian_lighting(
    clock: WorldClock,
    weather: WeatherState,
    tier: QualityTier,
    studio_sunlight: Option<Vec3>,
    below_street: bool,
    power_on: bool,
) -> CircadianLightingState {
    let minute = clock.minute_of_day % 1_440;
    let hour = f32::from(minute) / 60.0;
    let daylight_factor = clock.daylight_factor();

    // Solar elevation peaks at 13:00 (+61.7 deg), crosses horizon around 06:00 & 20:00,
    // and reaches -36.3 deg at 01:00.
    let noon_angle = ((hour - 13.0) / 24.0) * TAU;
    let sun_elevation_deg = ((noon_angle.cos() + 0.26) * 49.0).clamp(-38.0, 62.0);
    let sun_azimuth_deg = (((hour - 6.0) / 24.0) * 360.0 + 90.0).rem_euclid(360.0);

    let shadow_elev_deg = if sun_elevation_deg >= 0.0 {
        sun_elevation_deg.clamp(6.0, 75.0)
    } else {
        (-sun_elevation_deg).clamp(18.0, 48.0)
    };
    let elev_rad = shadow_elev_deg.to_radians();
    let az_rad = sun_azimuth_deg.to_radians() - FRAC_PI_2;
    let sun_direction = if let Some(studio) = studio_sunlight {
        studio.normalize_or(Vec3::new(-0.47, 0.78, 0.37))
    } else {
        Vec3::new(
            elev_rad.cos() * az_rad.sin(),
            elev_rad.sin(),
            elev_rad.cos() * az_rad.cos(),
        )
        .normalize()
    };

    // Normalized solar presence across twilight -> day -> twilight -> night.
    let solar_presence = ((sun_elevation_deg + 6.0) / 36.0).clamp(0.0, 1.0);
    let horizon_warmth = (1.0 - ((sun_elevation_deg - 4.0).abs() / 16.0)).clamp(0.0, 1.0);

    let weather_scale = weather_lux_scale(weather.kind, weather.insolation);
    let elev_lux_curve = (sun_elevation_deg.max(0.0) / 56.0)
        .clamp(0.0, 1.0)
        .powf(0.62);
    let day_lux = tier.sun_illuminance() * elev_lux_curve * weather_scale;
    let moonlight_lux = if sun_elevation_deg < 0.0 {
        220.0
    } else {
        lerp(220.0, 0.0, (sun_elevation_deg / 6.0).clamp(0.0, 1.0))
    };
    let sun_illuminance = if below_street {
        270.0
    } else if sun_elevation_deg <= -2.0 {
        moonlight_lux
    } else {
        day_lux.max(moonlight_lux)
    };

    // Kelvin color temperature ramp: warm dawn/dusk amber -> daylight 5600K -> cool moonlight/storm.
    let noon_rgb = [1.0, 0.95, 0.88];
    let golden_rgb = [1.0, 0.69, 0.42];
    let night_rgb = [0.54, 0.67, 0.94];
    let storm_tint = [0.80, 0.86, 0.95];

    let day_rgb = lerp_rgb(noon_rgb, golden_rgb, horizon_warmth * 0.88);
    let mut sun_rgb = lerp_rgb(night_rgb, day_rgb, solar_presence);
    if matches!(
        weather.kind,
        WeatherKind::Overcast | WeatherKind::Rain | WeatherKind::Storm | WeatherKind::Fog
    ) && solar_presence > 0.1
    {
        sun_rgb = lerp_rgb(sun_rgb, storm_tint, 0.42);
    }
    let sun_color = Color::srgb(sun_rgb[0], sun_rgb[1], sun_rgb[2]);

    // Rich cool-sky shadow bounce contrasts warm sunlight on clear days and brings Overcast/Rain
    // direct-to-ambient ratio from ~12:1 down toward a natural ~3:1 without crushed black shadows.
    let ambient_rgb = match weather.kind {
        WeatherKind::Overcast | WeatherKind::Fog => {
            lerp_rgb([0.66, 0.72, 0.82], [0.84, 0.89, 0.96], solar_presence)
        }
        WeatherKind::Rain | WeatherKind::Storm => {
            lerp_rgb([0.58, 0.65, 0.77], [0.76, 0.83, 0.93], solar_presence)
        }
        _ => lerp_rgb([0.60, 0.72, 0.90], [0.74, 0.86, 1.00], solar_presence),
    };
    let ambient_color = Color::srgb(ambient_rgb[0], ambient_rgb[1], ambient_rgb[2]);
    // v45/w3 Indirect Sky-Bounce Calibration: lift dawn & night storm ambient floor so
    // low-sun backlit foliage (`07:16`) and dark twilight/night scenes (`21:31` storm) keep
    // legible shadow detail (`vp_p10_luma > 8.0`, `0 dead_black` tiles) while staying moody.
    let ambient_brightness = lerp(420.0, 1_080.0, solar_presence)
        * match weather.kind {
            WeatherKind::Storm => lerp(1.18, 1.52, solar_presence),
            WeatherKind::Rain | WeatherKind::Fog | WeatherKind::Overcast => {
                lerp(1.16, 1.56, solar_presence)
            }
            _ => lerp(1.12, 1.20, solar_presence),
        };

    let ibl_cloud_boost = match weather.kind {
        WeatherKind::Overcast | WeatherKind::Fog => lerp(1.04, 1.28, solar_presence),
        WeatherKind::Rain => lerp(1.04, 1.25, solar_presence),
        WeatherKind::Storm => lerp(1.06, 1.18, solar_presence),
        _ => 1.0,
    };
    let atmosphere_ibl_intensity = lerp(0.85, 1.62, solar_presence) * ibl_cloud_boost;

    // Couple EV100 smoothly to effective scene luminance so overcast dawn/midday lift cleanly
    // while clear noon preserves texture relief on bright sunlit limestone and concrete.
    let peak_lux = tier.sun_illuminance().max(1.0);
    let effective_lux = (day_lux + ambient_brightness * 2.15).max(240.0);
    let lux_ev_offset = (effective_lux / (peak_lux + 840.0 * 1.20 * 2.15))
        .clamp(0.05, 1.0)
        .log2()
        * 0.56;
    let clear_noon_ev = tier.sun_exposure_ev100() - 0.24;
    let night_ev = 7.35;
    let target_day_ev = (clear_noon_ev + lux_ev_offset).clamp(night_ev + 0.85, clear_noon_ev);
    let exposure_ev100 = lerp(night_ev, target_day_ev, solar_presence.powf(0.45));

    let night_fog = [0.12, 0.17, 0.27];
    let dawn_fog = [0.84, 0.67, 0.56];
    let day_fog = match weather.kind {
        WeatherKind::Clear | WeatherKind::ColdSnap => [0.68, 0.77, 0.87],
        WeatherKind::Overcast | WeatherKind::Rain => [0.58, 0.63, 0.70],
        WeatherKind::Storm => [0.42, 0.47, 0.55],
        WeatherKind::Fog => [0.74, 0.78, 0.82],
    };
    let twilight_day_fog = lerp_rgb(day_fog, dawn_fog, horizon_warmth * 0.55);
    let fog_rgb = lerp_rgb(night_fog, twilight_day_fog, solar_presence);
    let fog_color = Color::srgba(fog_rgb[0], fog_rgb[1], fog_rgb[2], 1.0);
    let fog_visibility_m = weather_fog_visibility(weather.kind, solar_presence);

    let overcast_twilight = weather.kind == WeatherKind::Overcast && sun_elevation_deg < 18.0;
    let dark_streets = sun_elevation_deg < 8.0
        || overcast_twilight
        || matches!(
            weather.kind,
            WeatherKind::Rain | WeatherKind::Storm | WeatherKind::Fog
        );
    let streetlights_on = power_on && dark_streets;
    let street_lamp_factor = if streetlights_on {
        if matches!(
            weather.kind,
            WeatherKind::Rain | WeatherKind::Storm | WeatherKind::Fog
        ) {
            1.0
        } else if overcast_twilight {
            ((18.0 - sun_elevation_deg) / 10.0).clamp(0.75, 1.0)
        } else {
            ((8.0 - sun_elevation_deg) / 8.0).clamp(0.55, 1.0)
        }
    } else {
        0.0
    };
    let interior_lamps_on = power_on
        && (sun_elevation_deg < 14.0
            || matches!(
                weather.kind,
                WeatherKind::Overcast | WeatherKind::Rain | WeatherKind::Storm | WeatherKind::Fog
            ));

    CircadianLightingState {
        minute_of_day: minute,
        daylight_factor,
        sun_elevation_deg,
        sun_azimuth_deg,
        sun_direction,
        sun_illuminance,
        sun_color,
        ambient_brightness,
        ambient_color,
        atmosphere_ibl_intensity,
        exposure_ev100,
        fog_color,
        fog_visibility_m,
        streetlights_on,
        street_lamp_factor,
        interior_lamps_on,
        power_on,
        ambient_temp_c: weather.ambient_temp_c(),
        weather_kind: weather.kind,
        season: weather.season,
        studio_override: studio_sunlight.is_some(),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sync(
    expedition: Res<Expedition>,
    visuals: Option<Res<LaunchVisuals>>,
    quality: Option<Res<QualityTier>>,
    view_assets: Option<Res<crate::ViewAssets>>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut state: ResMut<CircadianLightingState>,
    mut applied: Local<Option<(CircadianLightingState, bool, bool)>>,
    mut applied_bulb_gain: Local<Option<f32>>,
    mut sun_query: Query<
        (&mut DirectionalLight, &mut Transform),
        With<crate::assembly_view::subway::StreetSun>,
    >,
    mut camera_query: Query<
        (
            Option<&mut Exposure>,
            Option<&mut DistanceFog>,
            Option<&mut AtmosphereEnvironmentMapLight>,
            Option<&mut ColorGrading>,
            Option<&mut Bloom>,
        ),
        With<Camera3d>,
    >,
    mut ambient: Option<ResMut<GlobalAmbientLight>>,
    dx12_compat: Option<Res<crate::assembly_view::quality::Dx12ForwardCompat>>,
    mut street_lamps: Query<(&StreetLamp, &mut PointLight), Without<NightWindowLamp>>,
    mut window_lamps: Query<(&NightWindowLamp, &mut PointLight), Without<StreetLamp>>,
    added_street_lamps: Query<(), Added<StreetLamp>>,
    added_window_lamps: Query<(), Added<NightWindowLamp>>,
) {
    let world = &expedition.world;
    let tier = quality.as_deref().copied().unwrap_or_default();
    let studio_sunlight = visuals.as_deref().and_then(|v| v.studio_sunlight);
    let below_street = subway::below_street(world);
    let indoors = world.active_building_plan().is_some();
    let archviz = expedition.is_archviz();
    let power_on = world.district_utilities_at(world.player()).power_on;

    let next = compute_circadian_lighting(
        world.world_clock(),
        world.weather(),
        tier,
        studio_sunlight,
        below_street,
        power_on,
    );
    let street_ev_scale = 2.0_f32.powf(next.exposure_ev100 - 5.5).clamp(1.0, 48.0);
    let desired_bulb_gain = next.street_lamp_factor * street_ev_scale;
    if applied.as_ref() == Some(&(next, indoors, archviz))
        && applied_bulb_gain.is_some_and(|prev| (prev - desired_bulb_gain).abs() < 1e-2)
        && added_street_lamps.is_empty()
        && added_window_lamps.is_empty()
    {
        return;
    }
    *applied = Some((next, indoors, archviz));
    *state = next;

    if let Ok((mut light, mut transform)) = sun_query.single_mut()
        && !below_street
        && !next.studio_override
    {
        if (light.illuminance - next.sun_illuminance).abs() > 1.0 {
            light.illuminance = next.sun_illuminance;
        }
        if light.color != next.sun_color {
            light.color = next.sun_color;
        }
        let dist = 48.0;
        let next_tf =
            Transform::from_translation(next.sun_direction * dist).looking_at(Vec3::ZERO, Vec3::Y);
        if !transform.translation.abs_diff_eq(next_tf.translation, 1e-3)
            || !transform.rotation.abs_diff_eq(next_tf.rotation, 1e-3)
        {
            *transform = next_tf;
        }
    }

    if let Some(ref mut global_ambient) = ambient
        && !next.studio_override
    {
        let dx12_boost = if dx12_compat.as_deref().is_some_and(|c| c.0) {
            1.45
        } else {
            1.0
        };
        let target_brightness = next.ambient_brightness * dx12_boost;
        if (global_ambient.brightness - target_brightness).abs() > 0.5 {
            global_ambient.brightness = target_brightness;
        }
        if global_ambient.color != next.ambient_color {
            global_ambient.color = next.ambient_color;
        }
    }

    if !next.studio_override {
        let dir_color = Color::srgba(
            next.sun_color.to_srgba().red,
            next.sun_color.to_srgba().green,
            next.sun_color.to_srgba().blue,
            if next.daylight_factor > 0.1 {
                0.32
            } else {
                0.08
            },
        );
        // Orthographic camera sits ~68.9 m from the player focus plane; start fog past the
        // foreground in ortho mode, push far out inside enclosed ArchViz rooms, and use natural
        // perspective aerial haze outdoors in ArchViz mode.
        let geology_v3 = matches!(
            world.worldgen(),
            WorldSource::Region(r) if r.features().geology_v3
        );
        let (fog_start, fog_end) = if archviz && indoors {
            (5_000.0, 10_000.0)
        } else if geology_v3 && archviz {
            // Long-range alpine/desert clarity so distant peaks, badlands mesas, and canyon walls read sharply.
            (380.0, 4_400.0)
        } else if geology_v3 {
            // Elevated geology ortho camera sits ~305 m from target; keep foreground crisp with soft alpine haze.
            (680.0, 5_200.0)
        } else if archviz {
            (55.0, 55.0 + next.fog_visibility_m * 1.8)
        } else {
            (108.0, 108.0 + next.fog_visibility_m * 1.4)
        };
        let next_falloff = FogFalloff::Linear {
            start: fog_start,
            end: fog_end,
        };
        let dusk = (1.0 - next.daylight_factor).clamp(0.0, 1.0);
        let golden = (1.0 - ((next.sun_elevation_deg - 10.0).abs() / 12.0)).clamp(0.0, 1.0)
            * (1.0 - dusk * 0.45);
        let wet_overcast = matches!(
            next.weather_kind,
            WeatherKind::Overcast | WeatherKind::Rain | WeatherKind::Storm | WeatherKind::Fog
        );
        // Gentle indoor cutaway midday exposure lift (-0.32 EV) keeps timber, terrazzo, and
        // domestic furniture rich and luminous without washing out sunlit exterior masonry.
        let target_ev = if indoors && !below_street {
            next.exposure_ev100 - 0.32 * next.daylight_factor
        } else {
            next.exposure_ev100
        };
        let target_temp =
            0.012 + 0.030 * golden + if indoors { 0.018 * dusk } else { -0.022 * dusk }
                - if wet_overcast { 0.010 } else { 0.0 };
        let target_sat = 1.09 + 0.04 * golden
            - if wet_overcast { 0.04 } else { 0.0 }
            - if indoors { 0.0 } else { 0.03 * dusk };
        let target_mid_contrast =
            1.12 + 0.03 * golden - 0.08 * dusk - if wet_overcast { 0.03 } else { 0.0 };
        let target_shadow_contrast = lerp(1.02, 0.92, dusk);
        let target_shadow_gain = lerp(1.01, 1.12, dusk) + 0.04 * golden;
        let target_shadow_sat = 1.03 + 0.04 * dusk;
        let target_bloom = 0.10 + 0.020 * golden + 0.035 * dusk;
        for (exposure, fog, ibl, grading, bloom) in &mut camera_query {
            if let Some(mut exp) = exposure
                && (exp.ev100 - target_ev).abs() > 1e-3
            {
                exp.ev100 = target_ev;
            }
            if let Some(mut fog) = fog {
                fog.color = next.fog_color;
                fog.directional_light_color = dir_color;
                fog.falloff = next_falloff.clone();
            }
            if let Some(mut env_ibl) = ibl
                && (env_ibl.intensity - next.atmosphere_ibl_intensity).abs() > 1e-3
            {
                env_ibl.intensity = next.atmosphere_ibl_intensity;
            }
            if let Some(mut grade) = grading {
                grade.global.temperature = target_temp;
                grade.global.post_saturation = target_sat;
                grade.midtones.contrast = target_mid_contrast;
                grade.shadows.contrast = target_shadow_contrast;
                grade.shadows.gain = target_shadow_gain;
                grade.shadows.saturation = target_shadow_sat;
            }
            if let Some(mut bloom) = bloom
                && (bloom.intensity - target_bloom).abs() > 1e-3
            {
                bloom.intensity = target_bloom;
            }
        }
    }

    let street_gain = next.street_lamp_factor;
    if let (Some(assets), Some(mats)) = (view_assets.as_deref(), materials.as_deref_mut()) {
        crate::assembly_view::surfaces::apply_weather_wetness(assets, mats, next.weather_kind);
        if let Some(mut bulb_mat) = mats.get_mut(&assets.lamp_bulb) {
            // Scale luminaire emissive relative to active camera EV100 so dawn/overcast bulbs remain
            // visibly warm-amber against brighter overcast skies without blowing out deep night frames.
            let glow = desired_bulb_gain;
            bulb_mat.emissive = LinearRgba::rgb(34.0 * glow, 22.0 * glow, 8.5 * glow);
            *applied_bulb_gain = Some(desired_bulb_gain);
        }
    }
    let dawn_lumen_boost = street_lamp_exposure_boost(next.exposure_ev100);
    for (lamp, mut light) in &mut street_lamps {
        let target = lamp.base_intensity * street_gain * dawn_lumen_boost;
        if (light.intensity - target).abs() > 1e-2 {
            light.intensity = target;
        }
    }

    let window_gain = if next.interior_lamps_on { 1.0 } else { 0.0 };
    for (lamp, mut light) in &mut window_lamps {
        let target = lamp.base_intensity * window_gain;
        if (light.intensity - target).abs() > 1e-2 {
            light.intensity = target;
        }
    }
}

fn street_lamp_exposure_boost(exposure_ev100: f32) -> f32 {
    // Preserve <= 38_000 lm (under the 60_000 lm cap) during night scenes while keeping warm
    // street pools readable underfoot during bright overcast twilight (EV100 ~ 9.5..10.3).
    2.0_f32.powf(exposure_ev100 - 8.2).clamp(1.0, 5.5)
}

fn sync_street_lamp_pool(
    mut commands: Commands,
    expedition: Res<Expedition>,
    state: Res<CircadianLightingState>,
    mut pool: ResMut<StreetLampPool>,
    curbside_lamps: Query<&crate::assembly_view::CurbsideLampAnchor>,
    added_curbside: Query<(), Added<crate::assembly_view::CurbsideLampAnchor>>,
    mut lamps: Query<(
        &mut ManagedStreetLamp,
        &mut Transform,
        &mut PointLight,
        &mut Visibility,
    )>,
) {
    let world = &expedition.world;
    let player = world.player();
    let coord = player.chunk();
    let origin = expedition.render_origin;

    if pool.entities.is_empty() {
        for _ in 0..MAX_STREET_LAMPS {
            let entity = commands
                .spawn((
                    ManagedStreetLamp {
                        point: Point::new(0, 0),
                    },
                    StreetLamp {
                        base_intensity: STREET_LAMP_LUMENS,
                    },
                    PointLight {
                        color: Color::srgb(1.0, 0.82, 0.56),
                        intensity: 0.0,
                        range: STREET_LAMP_RANGE,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::IDENTITY,
                    Visibility::Hidden,
                ))
                .id();
            pool.entities.push(entity);
        }
    }

    let intensity = STREET_LAMP_LUMENS
        * state.street_lamp_factor
        * street_lamp_exposure_boost(state.exposure_ev100);
    let curbside_count = curbside_lamps.iter().count();
    let needs_reanchor = pool.anchor_chunk != Some(coord)
        || pool.origin != Some(origin)
        || pool.curbside_count != curbside_count
        || !added_curbside.is_empty();
    if !needs_reanchor {
        for &entity in &pool.entities {
            if let Ok((_, _, mut light, vis)) = lamps.get_mut(entity)
                && *vis != Visibility::Hidden
                && (light.intensity - intensity).abs() > 1e-2
            {
                light.intensity = intensity;
            }
        }
        return;
    }
    pool.anchor_chunk = Some(coord);
    pool.origin = Some(origin);
    pool.curbside_count = curbside_count;

    let player_vec = ground(player);
    let sort_by_dist = |list: &mut Vec<Vec3>| {
        list.sort_unstable_by(|a, b| {
            let da = (a.x - player_vec.x).powi(2) + (a.z - player_vec.z).powi(2);
            let db = (b.x - player_vec.x).powi(2) + (b.z - player_vec.z).powi(2);
            da.total_cmp(&db)
        });
    };
    // Prioritize actual curbside streetlamps with emissive diffusers over bulb-less power poles.
    let mut anchors: Vec<Vec3> = curbside_lamps.iter().map(|anchor| anchor.0).collect();
    sort_by_dist(&mut anchors);
    if anchors.len() < MAX_STREET_LAMPS
        && let WorldSource::Region(region) = world.worldgen()
    {
        let mut poles: Vec<Vec3> = Vec::new();
        for dy in -1..=1 {
            for dx in -1..=1 {
                let c = worldgen::ChunkCoord::new(coord.x + dx, coord.y + dy);
                for util in region.utilities_in_chunk(c) {
                    if util.kind == UtilityKind::PowerPole {
                        poles.push(ground(util.point) + Vec3::Y * (FLOOR + STREET_LAMP_HEIGHT));
                    }
                }
            }
        }
        sort_by_dist(&mut poles);
        anchors.extend(poles.into_iter().take(MAX_STREET_LAMPS - anchors.len()));
    }
    anchors.truncate(MAX_STREET_LAMPS);

    let origin_vec = ground(origin);
    for (idx, entity) in pool.entities.iter().copied().enumerate() {
        let Ok((mut managed, mut transform, mut light, mut vis)) = lamps.get_mut(entity) else {
            continue;
        };
        if let Some(&world_pos) = anchors.get(idx) {
            managed.point = Point::new(world_pos.x.round() as i32, world_pos.z.round() as i32);
            let pos = world_pos - origin_vec;
            *transform = Transform::from_translation(pos);
            light.intensity = intensity;
            *vis = Visibility::Inherited;
        } else {
            light.intensity = 0.0;
            *vis = Visibility::Hidden;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_weather(kind: WeatherKind, insolation: u16) -> WeatherState {
        WeatherState {
            kind,
            season: Season::Spring,
            season_day: 90,
            ambient_temp_c_tenths: 185,
            wind_exposure: 200,
            precipitation: 0,
            precipitation_state: PrecipitationState::None,
            solar_aspect_deg: 180,
            insolation,
            lake_moderation: 0,
            runoff_factor: 400,
            moisture: 400,
        }
    }

    #[test]
    fn circadian_lighting_cycles_dawn_noon_dusk_night_and_toggles_streetlights() {
        let clear = sample_weather(WeatherKind::Clear, 900);
        let dawn = compute_circadian_lighting(
            WorldClock::new(6 * 60, 90),
            clear,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        let noon = compute_circadian_lighting(
            WorldClock::new(13 * 60, 90),
            clear,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        let dusk = compute_circadian_lighting(
            WorldClock::new(20 * 60, 90),
            clear,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        let midnight = compute_circadian_lighting(
            WorldClock::new(60, 90),
            clear,
            QualityTier::Balanced,
            None,
            false,
            true,
        );

        assert!(noon.sun_elevation_deg > 50.0);
        assert!(noon.sun_illuminance > 30_000.0);
        assert!(!noon.streetlights_on);
        assert!(dawn.streetlights_on);
        assert!(dusk.streetlights_on);
        assert!(midnight.sun_elevation_deg < -20.0);
        assert!(midnight.streetlights_on);
        assert!(midnight.sun_illuminance < 300.0);
    }

    #[test]
    fn power_outage_disables_streetlights_and_storm_reduces_lux_and_fog() {
        let storm = sample_weather(WeatherKind::Storm, 180);
        let powered_storm = compute_circadian_lighting(
            WorldClock::new(13 * 60, 90),
            storm,
            QualityTier::High,
            None,
            false,
            true,
        );
        let blackout_night = compute_circadian_lighting(
            WorldClock::new(23 * 60, 90),
            storm,
            QualityTier::High,
            None,
            false,
            false,
        );
        assert!(powered_storm.sun_illuminance < 12_000.0);
        assert!(powered_storm.fog_visibility_m < 120.0);
        assert!(powered_storm.streetlights_on);
        assert!(!blackout_night.streetlights_on);
        assert!(!blackout_night.interior_lamps_on);
    }

    #[test]
    fn overcast_dawn_enables_streetlights_with_exposure_boost() {
        let overcast = sample_weather(WeatherKind::Overcast, 320);
        let morning = compute_circadian_lighting(
            WorldClock::new(7 * 60 + 6, 15),
            overcast,
            QualityTier::High,
            None,
            false,
            true,
        );
        assert!(morning.streetlights_on);
        assert!(morning.street_lamp_factor >= 0.75);
        assert!(street_lamp_exposure_boost(morning.exposure_ev100) > 1.5);
        assert!((street_lamp_exposure_boost(7.6) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn dawn_and_night_storm_preserve_minimum_ambient_and_ibl_fill() {
        let clear = sample_weather(WeatherKind::Clear, 850);
        let dawn_0716 = compute_circadian_lighting(
            WorldClock::new(7 * 60 + 16, 1),
            clear,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        assert!(
            dawn_0716.ambient_brightness >= 900.0,
            "07:16 dawn must maintain sky-bounce shadow fill for backlit foliage (got {})",
            dawn_0716.ambient_brightness
        );
        assert!(
            dawn_0716.atmosphere_ibl_intensity >= 1.25,
            "07:16 dawn IBL too dim: {}",
            dawn_0716.atmosphere_ibl_intensity
        );

        let storm = sample_weather(WeatherKind::Storm, 180);
        let storm_2131 = compute_circadian_lighting(
            WorldClock::new(21 * 60 + 31, 1),
            storm,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        assert!(
            storm_2131.ambient_brightness >= 480.0,
            "21:31 night storm ambient floor must prevent dead-black crush (got {})",
            storm_2131.ambient_brightness
        );
        assert!(
            storm_2131.atmosphere_ibl_intensity >= 0.85,
            "21:31 night storm IBL floor too dim: {}",
            storm_2131.atmosphere_ibl_intensity
        );
        assert!(
            (200.0..300.0).contains(&storm_2131.sun_illuminance),
            "night moonlight lux should lift deep silhouettes without exceeding 300 lux (got {})",
            storm_2131.sun_illuminance
        );
        assert!(
            storm_2131.exposure_ev100 <= 7.5,
            "night storm EV100 should stay legible (got {})",
            storm_2131.exposure_ev100
        );
    }
}
