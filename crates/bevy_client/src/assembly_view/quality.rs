//! Photorealistic P2 rendering quality tiers, atmosphere, IBL, post-processing, and AO helpers.

use bevy::{
    anti_alias::{
        contrast_adaptive_sharpening::ContrastAdaptiveSharpening,
        smaa::{Smaa, SmaaPreset},
    },
    camera::{Exposure, Hdr},
    core_pipeline::{
        prepass::{DeferredPrepass, DepthPrepass, MotionVectorPrepass, NormalPrepass},
        tonemapping::Tonemapping,
    },
    light::{
        Atmosphere, AtmosphereEnvironmentMapLight, CascadeShadowConfig, CascadeShadowConfigBuilder,
        DirectionalLightShadowMap, PointLightShadowMap, ShadowFilteringMethod, SunDisk,
        VolumetricFog, VolumetricLight, atmosphere::ScatteringMedium,
    },
    pbr::{
        ContactShadows, DefaultOpaqueRendererMethod, DistanceFog, FogFalloff,
        ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel,
        ScreenSpaceReflections,
    },
    post_process::bloom::Bloom,
    prelude::*,
    render::view::ColorGrading,
};
use std::str::FromStr;

/// Active visual quality tier configured via `--quality balanced|high|path-traced`.
#[derive(Resource, Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum QualityTier {
    #[default]
    Balanced,
    High,
    PathTraced,
}

impl FromStr for QualityTier {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "balanced" => Ok(Self::Balanced),
            "high" => Ok(Self::High),
            "path-traced" | "pathtraced" | "path_traced" => Ok(Self::PathTraced),
            _ => Err(format!(
                "Invalid quality tier '{value}' (expected balanced, high, or path-traced)"
            )),
        }
    }
}

impl QualityTier {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Balanced => "balanced",
            Self::High => "high",
            Self::PathTraced => "path-traced",
        }
    }

    pub const fn max_shadowed_interior_lamps(self) -> usize {
        match self {
            Self::Balanced => 4,
            Self::High | Self::PathTraced => 10,
        }
    }

    pub const fn decal_cap(self) -> usize {
        match self {
            Self::Balanced => 128,
            Self::High | Self::PathTraced => 512,
        }
    }

    pub const fn pom_steps(self) -> f32 {
        match self {
            Self::Balanced => 4.0,
            Self::High | Self::PathTraced => 8.0,
        }
    }

    /// Physical sun illuminance in lux (`35_000..=80_000`).
    pub const fn sun_illuminance(self) -> f32 {
        match self {
            Self::Balanced => 48_000.0,
            Self::High | Self::PathTraced => 56_000.0,
        }
    }

    pub const fn sun_exposure_ev100(self) -> f32 {
        match self {
            Self::Balanced => 11.7,
            Self::High | Self::PathTraced => 11.9,
        }
    }

    /// Offscreen & orthographic capture on Bevy 0.20 suffers a periodic 4-frame temporal
    /// jitter wobble under TAA, so both live tiers use jitter-free SMAA + CAS instead.
    pub const fn uses_taa(self) -> bool {
        let _ = self;
        false
    }

    pub const fn uses_pcss(self) -> bool {
        matches!(self, Self::High)
    }

    pub const fn uses_ssr(self) -> bool {
        matches!(self, Self::Balanced | Self::High)
    }

    pub const fn uses_volumetric_fog(self) -> bool {
        matches!(self, Self::High)
    }
}

/// When running on Windows `Backends::DX12` (e.g. AMD Radeon 8060S), route opaque PBR through
/// Bevy's Forward pipeline (`DefaultOpaqueRendererMethod::forward()`) instead of DeferredPrepass,
/// preventing blackened interior/roof shading on DX12 headless offscreen `RenderTarget::Image`
/// while preserving full Deferred + SSR on NVIDIA Vulkan.
#[derive(Resource, Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Dx12ForwardCompat(pub bool);

pub struct QualityPlugin;

impl Plugin for QualityPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<QualityTier>() {
            app.init_resource::<QualityTier>();
        }
        let tier = *app.world().resource::<QualityTier>();
        let dx12_forward = app
            .world()
            .get_resource::<Dx12ForwardCompat>()
            .is_some_and(|c| c.0);
        if tier.uses_ssr() && !dx12_forward {
            app.insert_resource(DefaultOpaqueRendererMethod::deferred());
        } else {
            app.insert_resource(DefaultOpaqueRendererMethod::forward());
        }
        app.add_systems(PostUpdate, tighten_near_shadow_cascade);
    }
}

/// Tighten perspective near-cascade frustum bounds (`14.0 -> 9.5 m`) so architectural cornices,
/// courtyard trees, and foreground furniture receive crisp high-density near-field shadows.
fn tighten_near_shadow_cascade(
    tier: Res<QualityTier>,
    mut cascades: Query<&mut CascadeShadowConfig, With<DirectionalLight>>,
) {
    if *tier == QualityTier::PathTraced {
        return;
    }
    let desired = CascadeShadowConfigBuilder {
        num_cascades: 4,
        minimum_distance: 0.10,
        first_cascade_far_bound: 9.5,
        maximum_distance: 195.0,
        ..default()
    }
    .build();
    for mut cfg in &mut cascades {
        // Perspective cascades have minimum_distance <= 0.25 (ISO ortho uses >= 1.5).
        if cfg.minimum_distance <= 0.25
            && cfg
                .bounds
                .first()
                .is_some_and(|&far| (far - 9.5).abs() > 0.1)
        {
            *cfg = desired.clone();
        }
    }
}

/// Apply P2.2/P2.3 HDR, AgX tone mapping, Atmosphere IBL, GTAO, ContactShadows, SSR, AA & fog
/// to the primary 3D camera.
pub(crate) fn configure_camera(
    commands: &mut Commands,
    camera: Entity,
    tier: QualityTier,
    scattering_mediums: &mut Assets<ScatteringMedium>,
    studio_camera: bool,
    dx12_forward: bool,
) {
    // v17 Filmic AgX calibration: natural architectural/CS2 color gamut without cartoon
    // over-saturation, preserving crisp shadow depth and clean highlight roll-off.
    let mut grading = ColorGrading::default();
    grading.global.post_saturation = 1.09;
    grading.global.temperature = 0.012;
    grading.shadows.contrast = 1.04;
    grading.shadows.gain = 0.98;
    grading.shadows.saturation = 1.03;
    grading.midtones.contrast = 1.14;
    grading.midtones.gamma = 0.97;
    grading.midtones.saturation = 1.04;
    grading.highlights.gain = 1.05;
    grading.highlights.saturation = 1.02;

    let mut entity = commands.entity(camera);
    entity.insert((
        Msaa::Off,
        Hdr,
        Exposure {
            ev100: tier.sun_exposure_ev100(),
        },
        Tonemapping::AgX,
        grading,
        Bloom {
            intensity: 0.11,
            ..Bloom::NATURAL
        },
        ContrastAdaptiveSharpening {
            enabled: true,
            sharpening_strength: 0.28,
            denoise: true,
        },
        DistanceFog {
            color: Color::srgba(0.68, 0.77, 0.87, 0.86),
            directional_light_color: Color::srgba(1.0, 0.92, 0.78, 0.28),
            directional_light_exponent: 12.0,
            falloff: FogFalloff::ExponentialSquared { density: 0.00026 },
        },
    ));

    if !studio_camera {
        let medium = scattering_mediums.add(ScatteringMedium::default());
        entity.insert((
            Atmosphere::earth(medium),
            AtmosphereEnvironmentMapLight {
                intensity: 1.0,
                affects_lightmapped_mesh_diffuse: true,
                size: UVec2::new(128, 128),
            },
        ));
    }

    match tier {
        QualityTier::Balanced => {
            entity.insert((
                Smaa {
                    preset: SmaaPreset::High,
                },
                ShadowFilteringMethod::Gaussian,
            ));
            if !dx12_forward {
                entity.insert((
                    DepthPrepass,
                    NormalPrepass,
                    ScreenSpaceAmbientOcclusion {
                        quality_level: ScreenSpaceAmbientOcclusionQualityLevel::Medium,
                        radius: 0.65,
                        constant_object_thickness: 0.25,
                    },
                    ContactShadows {
                        linear_steps: 12,
                        thickness: 0.08,
                        length: 0.28,
                    },
                    DeferredPrepass,
                    ScreenSpaceReflections {
                        min_perceptual_roughness: 0.0..0.0,
                        max_perceptual_roughness: 0.16..0.26,
                        linear_steps: 12,
                        bisection_steps: 4,
                        use_secant: true,
                        thickness: 0.25,
                        linear_march_exponent: 1.0,
                        edge_fadeout: 0.0..0.05,
                    },
                ));
            }
        }
        QualityTier::High => {
            entity.insert((
                MotionVectorPrepass,
                // SMAA Ultra + Gaussian PCF avoids the 4-frame orthographic jitter cycle and
                // foliage softening observed under TAA + Temporal shadow filtering.
                Smaa {
                    preset: SmaaPreset::Ultra,
                },
                ShadowFilteringMethod::Gaussian,
            ));
            if !dx12_forward {
                entity.insert((
                    DepthPrepass,
                    NormalPrepass,
                    ScreenSpaceAmbientOcclusion {
                        quality_level: ScreenSpaceAmbientOcclusionQualityLevel::High,
                        radius: 0.72,
                        constant_object_thickness: 0.25,
                    },
                    ContactShadows {
                        linear_steps: 16,
                        thickness: 0.08,
                        length: 0.35,
                    },
                    DeferredPrepass,
                    ScreenSpaceReflections {
                        min_perceptual_roughness: 0.0..0.0,
                        max_perceptual_roughness: 0.14..0.22,
                        linear_steps: 20,
                        bisection_steps: 6,
                        use_secant: true,
                        thickness: 0.25,
                        linear_march_exponent: 1.0,
                        edge_fadeout: 0.0..0.05,
                    },
                ));
            }
            if tier.uses_volumetric_fog() {
                entity.insert(VolumetricFog {
                    ambient_intensity: 0.08,
                    ..default()
                });
            }
        }
        QualityTier::PathTraced => {
            entity.insert((MotionVectorPrepass, ShadowFilteringMethod::Gaussian));
            #[cfg(feature = "solari")]
            super::solari::configure_camera(&mut entity);
        }
    }
}

/// Configure the physical sun directional light and optional volumetric/PCSS attributes.
pub(crate) fn configure_sun(
    commands: &mut Commands,
    sun: Entity,
    tier: QualityTier,
    studio_camera: bool,
) {
    let shadow_size = match tier {
        QualityTier::High => 4096,
        QualityTier::Balanced => 4096,
        QualityTier::PathTraced => 2048,
    };
    commands.insert_resource(DirectionalLightShadowMap { size: shadow_size });
    commands.insert_resource(PointLightShadowMap { size: 1024 });
    let light = DirectionalLight {
        color: Color::srgb(1.0, 0.95, 0.88),
        illuminance: tier.sun_illuminance(),
        shadow_maps_enabled: tier != QualityTier::PathTraced,
        shadow_depth_bias: 0.022,
        shadow_normal_bias: 0.76,
        contact_shadows_enabled: true,
        soft_shadow_size: tier.uses_pcss().then_some(0.032),
        ..default()
    };

    let mut entity = commands.entity(sun);
    entity.insert(light);
    if !studio_camera {
        entity.insert(SunDisk::EARTH);
    }
    if tier.uses_volumetric_fog() {
        entity.insert(VolumetricLight);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quality_tier_variants_and_budgets() {
        assert_eq!(
            "balanced".parse::<QualityTier>().unwrap(),
            QualityTier::Balanced
        );
        assert_eq!("HIGH".parse::<QualityTier>().unwrap(), QualityTier::High);
        assert_eq!(
            "path-traced".parse::<QualityTier>().unwrap(),
            QualityTier::PathTraced
        );
        assert!("ultra".parse::<QualityTier>().is_err());

        assert_eq!(QualityTier::Balanced.max_shadowed_interior_lamps(), 4);
        assert_eq!(QualityTier::High.max_shadowed_interior_lamps(), 10);
        assert_eq!(QualityTier::Balanced.decal_cap(), 128);
        assert_eq!(QualityTier::High.decal_cap(), 512);
        assert!((35_000.0..=80_000.0).contains(&QualityTier::Balanced.sun_illuminance()));
        assert!((35_000.0..=80_000.0).contains(&QualityTier::High.sun_illuminance()));
    }

    #[test]
    fn configure_sun_and_camera_apply_w12_shadow_ssr_and_cas_crispness() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<Assets<ScatteringMedium>>();

        let cam = app.world_mut().spawn(Camera3d::default()).id();
        let sun = app.world_mut().spawn(DirectionalLight::default()).id();
        {
            let world = app.world_mut();
            let mut mediums = world
                .remove_resource::<Assets<ScatteringMedium>>()
                .expect("ScatteringMedium asset store");
            let mut cmds = world.commands();
            configure_camera(&mut cmds, cam, QualityTier::High, &mut mediums, true, false);
            configure_sun(&mut cmds, sun, QualityTier::High, true);
            world.insert_resource(mediums);
            world.flush();
        }

        let shadow_map = app.world().resource::<DirectionalLightShadowMap>();
        assert_eq!(shadow_map.size, 4096);
        let dir = app.world().get::<DirectionalLight>(sun).expect("sun light");
        assert!(
            (0.72..=0.80).contains(&dir.shadow_normal_bias),
            "anti-moire shadow_normal_bias must be in 0.72..=0.80, got {}",
            dir.shadow_normal_bias
        );
        assert!(
            (dir.shadow_depth_bias - 0.022).abs() < 1e-4,
            "anti-moire shadow_depth_bias must be 0.022, got {}",
            dir.shadow_depth_bias
        );

        let cas = app
            .world()
            .get::<ContrastAdaptiveSharpening>(cam)
            .expect("CAS");
        assert!(cas.enabled && (cas.sharpening_strength - 0.28).abs() < 1e-4);
        let ssr = app.world().get::<ScreenSpaceReflections>(cam).expect("SSR");
        assert!(
            ssr.min_perceptual_roughness.end <= 0.01,
            "mirror puddles (roughness ~0.02) must receive full Deferred SSR"
        );
    }
}
