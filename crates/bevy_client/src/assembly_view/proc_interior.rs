//! Stride 2 (`v23b`): Live 3D PBR + ArchViz Showcase Renderer for Synthesized Procedural Interiors
//! (`Report 31` + `Report 32` + `worldgen::interior_program`).
//!
//! Renders ANY [`worldgen::interior_program::SynthesizedInterior`] cleanly on an isolated showcase
//! plinth with zero impact on frozen `v215` world chunks:
//! - Lithology-grounded PBR `Surface` walls, floors, ceilings, and trims (`TowerDressedStone`,
//!   `MillBrick`, `UpperLimewash`, `LivingParquet`, `KitchenQuarry`, `Oak`, `Terrazzo`, `PoolWater`,
//!   `FacadeGlass`, `Slate`, `Sheet`).
//! - Cutaway-aware shells: isometric cutaway lowers the camera-facing walls to `0.55 m` sills with
//!   dark charcoal poché caps so every zone is readable; `ArchVizPerspective` encloses all 4 walls
//!   and adds beams/ceilings (or curved barrel-vault ribs for the Victorian Railway Arch!), keeping
//!   `is_open_sky` sunken courtyards genuinely open to the sky.
//! - Grounded catalog `.glb` furniture (`grounded_prop_y`) + custom functional hero assemblies
//!   (glowing masonry bread oven + flue, recessed turquoise rainwater cistern, freestanding slatted
//!   oak acoustic sound-cube, 3-tier backlit south hydroponic racks, overhanging timber mezzanine
//!   pods, ladders, cellar trapdoor hatch, and split multi-occupant wet pods).

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::prelude::*;
use worldgen::Point;
use worldgen::interior_program::{
    CardinalSide, InteriorEdgeKind, InteriorPropKind, InteriorZoneRole, SynthesizedInterior,
    preset_alpine_bakers_refuge, preset_desert_botanist_riad, preset_micro_cellist_sound_cube,
    preset_railway_arch_family_reuse, preset_tinkerer_workshop_loft,
};
use worldgen::region::LithologyKind;
use worldgen::storeys::SubDeckLayer;

use super::signage::{DiegeticSign, SignStyle};
use super::{Batch, ImportedFixture, Surface, ViewAssets, color};
use crate::scene_kit::fixture_catalog::grounded_prop_y;
use crate::{Expedition, ground};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ProcInteriorPreset {
    AlpineRefuge,
    DesertRiad,
    CellistCube,
    TinkererLoft,
    RailwayArchReuse,
    BearKitchen,
    BurgerFrontier,
    LegendSanctuary,
    GlacierCellar,
    BasaltHearth,
    ViceroyVault,
    AtelierEmporium,
    RueDeSeineBlock,
    KonbiniInterior,
    AlpinePilgrim,
    GlacialLake,
    NuclearTwin,
    CharacterCast,
}

impl ProcInteriorPreset {
    pub fn from_visit_name(name: &str) -> Option<Self> {
        match name {
            "proc-alpine-refuge" => Some(Self::AlpineRefuge),
            "proc-desert-riad" => Some(Self::DesertRiad),
            "proc-cellist-cube" => Some(Self::CellistCube),
            "proc-tinkerer-loft" => Some(Self::TinkererLoft),
            "proc-arch-reuse" => Some(Self::RailwayArchReuse),
            "bear-kitchen" | "proc-bear-kitchen" => Some(Self::BearKitchen),
            "burger-frontier" | "proc-burger-frontier" => Some(Self::BurgerFrontier),
            "legend-sanctuary" | "gastronome-vault" | "eighth-hearth" => {
                Some(Self::LegendSanctuary)
            }
            "glacier-cellar" | "ice-cellar" => Some(Self::GlacierCellar),
            "basalt-hearth" | "caldera-hearth" | "geothermal-hearth" => Some(Self::BasaltHearth),
            "viceroy-vault" | "spice-vault" | "imperial-treasury" => Some(Self::ViceroyVault),
            "atelier-press" | "sku-emporium" | "literary-atelier" => Some(Self::AtelierEmporium),
            "rue-de-seine" | "konbini-block" | "city-block-vs1" => Some(Self::RueDeSeineBlock),
            "konbini-interior" | "konbini-l3" => Some(Self::KonbiniInterior),
            "alpine-pilgrim" | "pilgrim-ridge" | "alpine-compound" => Some(Self::AlpinePilgrim),
            "glacial-lake" | "sacred-lake" | "alpine-tarn" => Some(Self::GlacialLake),
            "nuclear-twin" | "digital-twin" => Some(Self::NuclearTwin),
            "character-cast" | "cinema-cast" | "characters" => Some(Self::CharacterCast),
            _ => None,
        }
    }

    pub fn synthesize(self) -> SynthesizedInterior {
        match self {
            Self::AlpineRefuge => preset_alpine_bakers_refuge(),
            Self::DesertRiad => preset_desert_botanist_riad(),
            Self::CellistCube => preset_micro_cellist_sound_cube(),
            Self::TinkererLoft => preset_tinkerer_workshop_loft(),
            Self::RailwayArchReuse => preset_railway_arch_family_reuse(),
            Self::BearKitchen
            | Self::BurgerFrontier
            | Self::LegendSanctuary
            | Self::GlacierCellar
            | Self::BasaltHearth
            | Self::ViceroyVault
            | Self::AtelierEmporium
            | Self::RueDeSeineBlock
            | Self::KonbiniInterior
            | Self::AlpinePilgrim
            | Self::GlacialLake
            | Self::NuclearTwin
            | Self::CharacterCast => preset_tinkerer_workshop_loft(),
        }
    }

    pub const fn slug(self) -> &'static str {
        match self {
            Self::AlpineRefuge => "proc_alpine_refuge",
            Self::DesertRiad => "proc_desert_riad",
            Self::CellistCube => "proc_cellist_cube",
            Self::TinkererLoft => "proc_tinkerer_loft",
            Self::RailwayArchReuse => "proc_arch_reuse",
            Self::BearKitchen => "bear_kitchen",
            Self::BurgerFrontier => "burger_frontier",
            Self::LegendSanctuary => "legend_sanctuary",
            Self::GlacierCellar => "glacier_cellar",
            Self::BasaltHearth => "basalt_hearth",
            Self::ViceroyVault => "viceroy_vault",
            Self::AtelierEmporium => "atelier_emporium",
            Self::RueDeSeineBlock => "rue_de_seine_block",
            Self::KonbiniInterior => "konbini_interior",
            Self::AlpinePilgrim => "alpine_pilgrim",
            Self::GlacialLake => "glacial_lake",
            Self::NuclearTwin => "nuclear_twin",
            Self::CharacterCast => "character_cast",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ProcInteriorShowcaseConfig {
    pub preset: ProcInteriorPreset,
    pub anchor: Point,
    pub base_y: f32,
}

#[derive(Resource, Default)]
struct ProcInteriorSpawnState {
    spawned: bool,
    last_archviz: bool,
    last_port_shock: bool,
    last_stocked_slots: u8,
    root: Option<Entity>,
}

pub struct ProcInteriorShowcasePlugin;

impl Plugin for ProcInteriorShowcasePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ProcInteriorSpawnState>().add_systems(
            PostUpdate,
            (
                sync_proc_interior_showcase
                    .run_if(resource_exists::<Expedition>)
                    .run_if(resource_exists::<ViewAssets>),
                super::alpine_sanctuary::animate_lake_bobbing,
            ),
        );
    }
}

/// Convert local interior `(x, y)` tile coordinates (`x in 0..w, y in 0..d`, where `y=0` is South)
/// into local Bevy 3D world offset centered nicely around the showcase anchor.
#[inline]
fn tile_center(w: i32, d: i32, pt: Point, y_m: f32) -> Vec3 {
    // South (`y=0`) maps to `+Z` (front toward default isometric SE/SW viewer);
    // North (`y=d-1`) maps to `-Z` (back wall).
    let lx = (pt.x as f32 + 0.5) - (w as f32 * 0.5);
    let lz = (d as f32 * 0.5) - (pt.y as f32 + 0.5);
    Vec3::new(lx, y_m, lz)
}

fn add_glb(batch: &mut Batch, path: &'static str, pos: Vec3, yaw: f32, scale: f32) {
    let y = pos.y + grounded_prop_y(0.0, path) * scale;
    batch.imported_fittings.push(ImportedFixture {
        path,
        pose: Transform::from_translation(Vec3::new(pos.x, y, pos.z))
            .with_rotation(Quat::from_rotation_y(yaw))
            .with_scale(Vec3::splat(scale)),
    });
}

fn sync_proc_interior_showcase(
    mut commands: Commands,
    expedition: Res<Expedition>,
    assets: Res<ViewAssets>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut parallax_mats: Option<ResMut<Assets<super::surfaces::ParallaxCityFacadeMaterial>>>,
    mut wet_mats: Option<ResMut<Assets<super::surfaces::PatchyWetnessMaterial>>>,
    mut weath_mats: Option<ResMut<Assets<super::surfaces::FacadeWeatheringMaterial>>>,
    mut anim_graphs: Option<ResMut<Assets<AnimationGraph>>>,
    city_block_state: Option<Res<crate::city_block_indirect::CityBlockStreamingState>>,
    quality: Option<Res<crate::QualityTier>>,
    mut state: ResMut<ProcInteriorSpawnState>,
) {
    let Some(cfg) = expedition.proc_interior else {
        return;
    };
    let archviz = expedition.is_archviz();
    let port_shock = city_block_state
        .as_deref()
        .is_some_and(|s| s.port_shock_active);
    let stocked_slots = city_block_state
        .as_deref()
        .map_or(120, |s| s.block.konbini_shelves.stocked_slots);
    let retail_changed = matches!(
        cfg.preset,
        ProcInteriorPreset::RueDeSeineBlock | ProcInteriorPreset::KonbiniInterior
    ) && (state.last_port_shock != port_shock
        || state.last_stocked_slots != stocked_slots);
    if state.spawned && state.last_archviz == archviz && !retail_changed {
        return;
    }
    if let Some(old) = state.root.take() {
        commands.entity(old).despawn();
    }

    let y_lift = match cfg.preset {
        ProcInteriorPreset::RueDeSeineBlock
        | ProcInteriorPreset::KonbiniInterior
        | ProcInteriorPreset::CharacterCast => 0.38,
        ProcInteriorPreset::AlpinePilgrim
        | ProcInteriorPreset::GlacialLake
        | ProcInteriorPreset::NuclearTwin => 0.58,
        _ => 0.0,
    };
    let origin_world = Vec3::new(
        cfg.anchor.x as f32 - ground(expedition.render_origin).x,
        cfg.base_y + y_lift,
        cfg.anchor.y as f32 - ground(expedition.render_origin).z,
    );

    let root = commands
        .spawn((
            Name::new(format!("ProcInteriorShowcase_{}", cfg.preset.slug())),
            Transform::from_translation(origin_world),
            Visibility::Visible,
        ))
        .id();

    let (mut batch, mut bulbs, light_positions) = match cfg.preset {
        ProcInteriorPreset::BearKitchen => build_bear_kitchen_scene(archviz),
        ProcInteriorPreset::BurgerFrontier => build_burger_frontier_scene(archviz),
        ProcInteriorPreset::LegendSanctuary => build_legend_sanctuary_scene(archviz),
        ProcInteriorPreset::GlacierCellar => {
            super::biopic_setpieces::build_glacier_cellar_scene(archviz)
        }
        ProcInteriorPreset::BasaltHearth => {
            super::biopic_setpieces::build_basalt_hearth_scene(archviz)
        }
        ProcInteriorPreset::ViceroyVault => {
            super::biopic_setpieces::build_viceroy_vault_scene(archviz)
        }
        ProcInteriorPreset::AtelierEmporium => {
            super::biopic_setpieces::build_atelier_emporium_scene(archviz)
        }
        ProcInteriorPreset::RueDeSeineBlock => {
            super::rue_de_seine::build_rue_de_seine_scene(archviz, false, port_shock)
        }
        ProcInteriorPreset::KonbiniInterior => {
            super::rue_de_seine::build_rue_de_seine_scene(archviz, true, port_shock)
        }
        ProcInteriorPreset::AlpinePilgrim => {
            super::alpine_sanctuary::build_alpine_pilgrim_scene(archviz)
        }
        ProcInteriorPreset::GlacialLake => {
            super::alpine_sanctuary::build_glacial_lake_scene(archviz)
        }
        ProcInteriorPreset::NuclearTwin => {
            super::alpine_sanctuary::build_nuclear_twin_scene(archviz)
        }
        ProcInteriorPreset::CharacterCast => build_character_cast_scene(archviz),
        _ => {
            let interior = cfg.preset.synthesize();
            build_proc_interior_meshes(&interior, archviz)
        }
    };
    batch.prebuild(assets.live.is_some(), cfg.anchor);
    bulbs.prebuild(assets.live.is_some(), cfg.anchor);
    let _ = batch.spawn(&mut commands, &mut meshes, &assets, root);
    let _ = bulbs.spawn(&mut commands, &mut meshes, &assets, root);

    for (idx, (pos, intensity, color_rgb)) in light_positions.into_iter().enumerate() {
        if archviz && cfg.preset == ProcInteriorPreset::CharacterCast && idx == 0 {
            // Aim one key across the faces. Limit the optional shadow pass to the
            // high-quality gallery and keep the other two lights unshadowed.
            let high = quality.as_deref() == Some(&crate::QualityTier::High);
            commands.spawn((
                Name::new("Gallery portrait key"),
                SpotLight {
                    color: Color::srgb(color_rgb[0], color_rgb[1], color_rgb[2]),
                    intensity,
                    range: 9.0,
                    radius: 0.32,
                    inner_angle: 0.43,
                    outer_angle: 0.91,
                    shadow_maps_enabled: high,
                    contact_shadows_enabled: high,
                    ..default()
                },
                Transform::from_translation(pos).looking_at(Vec3::new(0.32, 1.38, 0.18), Vec3::Y),
                ChildOf(root),
            ));
            continue;
        }
        let mut ent = commands.spawn((
            PointLight {
                color: Color::srgb(color_rgb[0], color_rgb[1], color_rgb[2]),
                intensity,
                range: 20.0,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_translation(pos),
            ChildOf(root),
        ));
        if archviz
            && ((cfg.preset == ProcInteriorPreset::RueDeSeineBlock && pos.z > 3.0 && pos.y > 3.8)
                || (cfg.preset == ProcInteriorPreset::NuclearTwin && pos.y >= 4.6))
        {
            ent.insert(bevy::light::VolumetricLight);
        }
        if matches!(
            cfg.preset,
            ProcInteriorPreset::LegendSanctuary
                | ProcInteriorPreset::BasaltHearth
                | ProcInteriorPreset::ViceroyVault
                | ProcInteriorPreset::GlacierCellar
                | ProcInteriorPreset::AtelierEmporium
                | ProcInteriorPreset::AlpinePilgrim
                | ProcInteriorPreset::GlacialLake
        ) {
            ent.insert(super::ambient_vfx::AmbientFlickerLight {
                base_intensity: intensity,
                amplitude_frac: 0.06,
                phase_offset: idx as f32 * 1.7,
            });
        }
    }

    // Spawn deterministic CGI atmospheric VFX clusters (`AmbientVfxPlugin`).
    match cfg.preset {
        ProcInteriorPreset::BasaltHearth => {
            super::ambient_vfx::spawn_vfx_cluster(
                &mut commands,
                &mut meshes,
                &mut materials,
                root,
                super::ambient_vfx::AmbientVfxKind::GeothermalPlume,
                Vec3::new(-0.35, 1.38, -0.40),
                10,
                1.25,
                0.14,
            );
            commands
                .entity(root)
                .insert(crate::character_cast::SiteCastRoot {
                    site: sandbox_world::site_cast_sim::SiteCastSite::BasaltHearth,
                });
            spawn_v43_2k_interior_surfaces(
                &mut commands,
                &asset_server,
                &mut meshes,
                &mut materials,
                weath_mats.as_deref_mut(),
                origin_world.y,
                root,
                ProcInteriorPreset::BasaltHearth,
            );
        }
        ProcInteriorPreset::LegendSanctuary => {
            super::ambient_vfx::spawn_vfx_cluster(
                &mut commands,
                &mut meshes,
                &mut materials,
                root,
                super::ambient_vfx::AmbientVfxKind::SteamWisp,
                Vec3::new(-1.05, 1.24, -0.55),
                8,
                1.10,
                0.11,
            );
            super::ambient_vfx::spawn_vfx_cluster(
                &mut commands,
                &mut meshes,
                &mut materials,
                root,
                super::ambient_vfx::AmbientVfxKind::SunbeamMote,
                Vec3::new(0.2, 1.85, 0.4),
                12,
                1.20,
                0.022,
            );
            commands
                .entity(root)
                .insert(crate::character_cast::SiteCastRoot {
                    site: sandbox_world::site_cast_sim::SiteCastSite::LegendSanctuary,
                });
            spawn_v43_2k_interior_surfaces(
                &mut commands,
                &asset_server,
                &mut meshes,
                &mut materials,
                weath_mats.as_deref_mut(),
                origin_world.y,
                root,
                ProcInteriorPreset::LegendSanctuary,
            );
        }
        ProcInteriorPreset::GlacierCellar => {
            super::ambient_vfx::spawn_vfx_cluster(
                &mut commands,
                &mut meshes,
                &mut materials,
                root,
                super::ambient_vfx::AmbientVfxKind::FrostCrystal,
                Vec3::new(-1.2, 2.0, -1.6),
                14,
                1.30,
                0.020,
            );
            commands
                .entity(root)
                .insert(crate::character_cast::SiteCastRoot {
                    site: sandbox_world::site_cast_sim::SiteCastSite::GlacierCellar,
                });
            spawn_v43_2k_interior_surfaces(
                &mut commands,
                &asset_server,
                &mut meshes,
                &mut materials,
                weath_mats.as_deref_mut(),
                origin_world.y,
                root,
                ProcInteriorPreset::GlacierCellar,
            );
        }
        ProcInteriorPreset::ViceroyVault => {
            super::ambient_vfx::spawn_vfx_cluster(
                &mut commands,
                &mut meshes,
                &mut materials,
                root,
                super::ambient_vfx::AmbientVfxKind::SunbeamMote,
                Vec3::new(0.0, 2.0, -0.6),
                14,
                1.30,
                0.022,
            );
            commands
                .entity(root)
                .insert(crate::character_cast::SiteCastRoot {
                    site: sandbox_world::site_cast_sim::SiteCastSite::ViceroyVault,
                });
            spawn_v43_2k_interior_surfaces(
                &mut commands,
                &asset_server,
                &mut meshes,
                &mut materials,
                weath_mats.as_deref_mut(),
                origin_world.y,
                root,
                ProcInteriorPreset::ViceroyVault,
            );
        }
        ProcInteriorPreset::AtelierEmporium => {
            super::ambient_vfx::spawn_vfx_cluster(
                &mut commands,
                &mut meshes,
                &mut materials,
                root,
                super::ambient_vfx::AmbientVfxKind::SteamWisp,
                Vec3::new(0.18, 1.12, 1.42),
                5,
                0.55,
                0.048,
            );
            super::ambient_vfx::spawn_vfx_cluster(
                &mut commands,
                &mut meshes,
                &mut materials,
                root,
                super::ambient_vfx::AmbientVfxKind::SunbeamMote,
                Vec3::new(0.0, 1.95, -0.4),
                14,
                1.30,
                0.022,
            );
            commands
                .entity(root)
                .insert(crate::character_cast::SiteCastRoot {
                    site: sandbox_world::site_cast_sim::SiteCastSite::AtelierEmporium,
                });
            spawn_v43_2k_interior_surfaces(
                &mut commands,
                &asset_server,
                &mut meshes,
                &mut materials,
                weath_mats.as_deref_mut(),
                origin_world.y,
                root,
                ProcInteriorPreset::AtelierEmporium,
            );
        }
        ProcInteriorPreset::BearKitchen => {
            super::ambient_vfx::spawn_vfx_cluster(
                &mut commands,
                &mut meshes,
                &mut materials,
                root,
                super::ambient_vfx::AmbientVfxKind::SteamWisp,
                Vec3::new(-1.35, 1.18, -0.85),
                7,
                0.95,
                0.09,
            );
            commands
                .entity(root)
                .insert(crate::character_cast::SiteCastRoot {
                    site: sandbox_world::site_cast_sim::SiteCastSite::BearKitchen,
                });
            spawn_v43_2k_interior_surfaces(
                &mut commands,
                &asset_server,
                &mut meshes,
                &mut materials,
                weath_mats.as_deref_mut(),
                origin_world.y,
                root,
                ProcInteriorPreset::BearKitchen,
            );
        }
        ProcInteriorPreset::BurgerFrontier => {
            super::ambient_vfx::spawn_vfx_cluster(
                &mut commands,
                &mut meshes,
                &mut materials,
                root,
                super::ambient_vfx::AmbientVfxKind::SteamWisp,
                Vec3::new(-2.45, 0.96, -3.22),
                5,
                0.52,
                0.045,
            );
            commands
                .entity(root)
                .insert(crate::character_cast::SiteCastRoot {
                    site: sandbox_world::site_cast_sim::SiteCastSite::BurgerFrontier,
                });
            spawn_v43_2k_interior_surfaces(
                &mut commands,
                &asset_server,
                &mut meshes,
                &mut materials,
                weath_mats.as_deref_mut(),
                origin_world.y,
                root,
                ProcInteriorPreset::BurgerFrontier,
            );
        }
        ProcInteriorPreset::RueDeSeineBlock | ProcInteriorPreset::KonbiniInterior => {
            // Heated `>= 60°C` Konbini brioche pastry steam + outdoor café espresso steam!
            super::ambient_vfx::spawn_vfx_cluster(
                &mut commands,
                &mut meshes,
                &mut materials,
                root,
                super::ambient_vfx::AmbientVfxKind::SteamWisp,
                Vec3::new(-1.32, 1.48, -1.20),
                6,
                0.65,
                0.065,
            );
            super::ambient_vfx::spawn_vfx_cluster(
                &mut commands,
                &mut meshes,
                &mut materials,
                root,
                super::ambient_vfx::AmbientVfxKind::SteamWisp,
                Vec3::new(-5.72, 1.05, 1.80),
                4,
                0.55,
                0.050,
            );
            if let Some(ref mut p_mats) = parallax_mats {
                let default_shelves =
                    sandbox_world::city_block_slice::RealCityBlockSlice::canonical_rue_de_seine()
                        .konbini_shelves;
                let shelves = city_block_state
                    .as_deref()
                    .map_or(&default_shelves, |s| &s.block.konbini_shelves);
                super::rue_de_seine::spawn_rue_de_seine_extras(
                    &mut commands,
                    &asset_server,
                    &mut meshes,
                    &mut materials,
                    p_mats,
                    wet_mats.as_deref_mut(),
                    weath_mats.as_deref_mut(),
                    anim_graphs.as_deref_mut(),
                    origin_world.y,
                    root,
                    archviz,
                    cfg.preset == ProcInteriorPreset::KonbiniInterior,
                    shelves,
                );
            }
        }
        ProcInteriorPreset::AlpinePilgrim => {
            super::alpine_sanctuary::spawn_alpine_pilgrim_extras(
                &mut commands,
                &asset_server,
                &mut meshes,
                &mut materials,
                anim_graphs.as_deref_mut(),
                root,
                archviz,
            );
        }
        ProcInteriorPreset::GlacialLake => {
            super::alpine_sanctuary::spawn_glacial_lake_extras(
                &mut commands,
                &asset_server,
                &mut meshes,
                &mut materials,
                anim_graphs.as_deref_mut(),
                root,
                archviz,
            );
        }
        ProcInteriorPreset::NuclearTwin => {
            super::alpine_sanctuary::spawn_nuclear_twin_extras(
                &mut commands,
                &asset_server,
                &mut meshes,
                &mut materials,
                wet_mats.as_deref_mut(),
                weath_mats.as_deref_mut(),
                anim_graphs.as_deref_mut(),
                origin_world.y,
                root,
            );
        }
        ProcInteriorPreset::CharacterCast => {
            spawn_character_cast_extras(
                &mut commands,
                &asset_server,
                &mut meshes,
                &mut materials,
                wet_mats.as_deref_mut(),
                weath_mats.as_deref_mut(),
                anim_graphs.as_deref_mut(),
                origin_world.y,
                root,
            );
        }
        _ => {}
    }

    state.root = Some(root);
    state.spawned = true;
    state.last_archviz = archviz;
    state.last_port_shock = port_shock;
    state.last_stocked_slots = stocked_slots;
}

/// Bespoke eye-level 2-point ArchViz camera pose inside a [`ProcInteriorShowcaseConfig`].
/// Selects the clearest walkable tile inside `LivingDining` furthest from interior partition walls
/// and aims diagonally toward the archetype's hero emergent feature (oven/loft, sunken cistern,
/// slatted oak sound-cube, double-height workshop pods, or curved railway-arch vault).
pub fn proc_interior_archviz_pose(
    cfg: ProcInteriorShowcaseConfig,
    expedition: &Expedition,
) -> Transform {
    let interior = cfg.preset.synthesize();
    let w = interior.shell.inner_w;
    let d = interior.shell.inner_d;
    let y_lift = match cfg.preset {
        ProcInteriorPreset::RueDeSeineBlock
        | ProcInteriorPreset::KonbiniInterior
        | ProcInteriorPreset::CharacterCast => 0.38,
        ProcInteriorPreset::AlpinePilgrim
        | ProcInteriorPreset::GlacialLake
        | ProcInteriorPreset::NuclearTwin => 0.58,
        _ => 0.0,
    };
    let base = Vec3::new(
        cfg.anchor.x as f32 - ground(expedition.render_origin).x,
        cfg.base_y + y_lift,
        cfg.anchor.y as f32 - ground(expedition.render_origin).z,
    );
    let eye_h = expedition.archviz_eye_height_m.clamp(1.25, 1.85);
    let orbit_rad = if expedition.camera_orbit_deg.abs() > 0.01 {
        let t = (expedition.camera_orbit_elapsed / 12.0).clamp(0.0, 1.0);
        let smooth = t * t * (3.0 - 2.0 * t);
        smooth * expedition.camera_orbit_deg.to_radians()
    } else {
        0.0
    };

    // Dedicated eye-level ArchViz framing for *The Bear*, *Burger Frontier*, *Eighth Hearth* & Extreme-Biome Setpieces!
    if matches!(
        cfg.preset,
        ProcInteriorPreset::BearKitchen
            | ProcInteriorPreset::BurgerFrontier
            | ProcInteriorPreset::LegendSanctuary
            | ProcInteriorPreset::GlacierCellar
            | ProcInteriorPreset::BasaltHearth
            | ProcInteriorPreset::ViceroyVault
            | ProcInteriorPreset::AtelierEmporium
            | ProcInteriorPreset::RueDeSeineBlock
            | ProcInteriorPreset::KonbiniInterior
            | ProcInteriorPreset::AlpinePilgrim
            | ProcInteriorPreset::GlacialLake
            | ProcInteriorPreset::NuclearTwin
            | ProcInteriorPreset::CharacterCast
    ) {
        let (local_eye, target_local) = match cfg.preset {
            ProcInteriorPreset::BearKitchen => {
                (Vec3::new(3.15, eye_h, 2.85), Vec3::new(-0.90, 1.28, -1.65))
            }
            ProcInteriorPreset::BurgerFrontier => {
                (Vec3::new(-3.45, eye_h, 2.75), Vec3::new(1.25, 1.42, -2.35))
            }
            ProcInteriorPreset::LegendSanctuary => (
                Vec3::new(3.45, eye_h + 0.08, 3.15),
                Vec3::new(-0.65, 1.38, -2.10),
            ),
            ProcInteriorPreset::GlacierCellar => (
                Vec3::new(3.35, eye_h + 0.06, 3.10),
                Vec3::new(-1.10, 1.42, -2.15),
            ),
            ProcInteriorPreset::BasaltHearth => (
                Vec3::new(3.55, eye_h + 0.06, 3.15),
                Vec3::new(-0.95, 1.45, -1.65),
            ),
            ProcInteriorPreset::ViceroyVault => (
                Vec3::new(3.40, eye_h + 0.14, 3.35),
                Vec3::new(-0.20, 1.55, -2.25),
            ),
            ProcInteriorPreset::AtelierEmporium => (
                Vec3::new(2.95, eye_h + 0.06, 3.20),
                Vec3::new(-0.35, 1.35, -2.20),
            ),
            ProcInteriorPreset::RueDeSeineBlock => (
                // Grand Parisian boulevard 2-point ArchViz vista capturing Haussmann taper,
                // live parallax windows, Salle Lumiere XPBD awning, Konbini & Metro Line 2!
                Vec3::new(-1.80, eye_h + 2.35, 13.80),
                Vec3::new(1.25, 5.20, -0.20),
            ),
            ProcInteriorPreset::KonbiniInterior => (
                // Walk-in L3 `72/28` Konbini main aisle framing 1,100+ single-draw virtual-atlas SKUs,
                // 4x glowing `+4°C` beverage coolers, unobstructed Checkout POS, Forma counter & XPBD apron!
                Vec3::new(-0.22, eye_h + 0.04, -0.45),
                Vec3::new(1.15, 1.38, -4.50),
            ),
            ProcInteriorPreset::AlpinePilgrim => (
                // Grand ascending pilgrimage vista looking up the cairn switchbacks, fixed rope,
                // XPBD prayer flags & stone Pilgrim Compound against towering 34m snow peaks!
                Vec3::new(-7.40, eye_h + 1.45, 8.20),
                Vec3::new(1.50, 5.20, -7.00),
            ),
            ProcInteriorPreset::GlacialLake => (
                // Serene lakeside pilgrimage overlook down the cedar pier & rowboat across the
                // crystal Forel-Ule turquoise glacial tarn toward the twin snow-capped peaks!
                Vec3::new(-1.65, eye_h + 1.15, 8.80),
                Vec3::new(0.45, 3.60, -10.20),
            ),
            ProcInteriorPreset::NuclearTwin => (
                // Elevated ArchViz engineering overview of the 2,200 MWe Gen-III+ Digital Twin
                // (river intake, tangential turbine hall, domes, EDGs, switchyard & hyperboloid towers!)
                Vec3::new(-4.80, eye_h + 5.80, 17.80),
                Vec3::new(0.40, 4.20, -4.50),
            ),
            ProcInteriorPreset::CharacterCast => (
                // Eye-level Cinema Portrait Gallery framing all 4 distinct rigged HM08 archetypes
                // (`1.64 m`–`1.86 m`) side-by-side over wet `2K` flagstones & weathered `2K` limestone!
                Vec3::new(0.0, 1.44, 4.05),
                Vec3::new(0.0, 1.12, -0.05),
            ),
            _ => unreachable!(),
        };
        let eye = base + local_eye;
        let target = base + target_local;
        let delta = target - eye;
        let auto_yaw = (-delta.x).atan2(-delta.z);
        let yaw = expedition.archviz_yaw_deg.map_or(auto_yaw, f32::to_radians) + orbit_rad;
        let pitch = expedition.archviz_pitch_deg.clamp(-25.0, 25.0).to_radians();
        return Transform::from_translation(eye).with_rotation(Quat::from_euler(
            EulerRot::YXZ,
            yaw,
            pitch,
            0.0,
        ));
    }

    // Identify hero target zone per archetype
    let hero_zone = interior
        .zones
        .iter()
        .find(|z| {
            matches!(
                (cfg.preset, z.role),
                (
                    ProcInteriorPreset::AlpineRefuge,
                    InteriorZoneRole::HearthCore
                ) | (
                    ProcInteriorPreset::DesertRiad,
                    InteriorZoneRole::CisternCourt
                ) | (
                    ProcInteriorPreset::CellistCube,
                    InteriorZoneRole::VocationBooth
                ) | (
                    ProcInteriorPreset::TinkererLoft,
                    InteriorZoneRole::VocationBooth
                )
            )
        })
        .or_else(|| {
            interior
                .zones
                .iter()
                .find(|z| z.role == InteriorZoneRole::LivingDining)
        });

    let target_local = if let Some(hz) = hero_zone
        && !hz.cells.is_empty()
    {
        let n = hz.cells.len() as f32;
        let sum = hz
            .cells
            .iter()
            .fold(Vec3::ZERO, |acc, &c| acc + tile_center(w, d, c, 0.0));
        let avg = sum / n;
        let ty = match cfg.preset {
            ProcInteriorPreset::DesertRiad => 0.85,
            ProcInteriorPreset::TinkererLoft | ProcInteriorPreset::RailwayArchReuse => 1.75,
            _ => 1.45,
        };
        Vec3::new(avg.x, ty, avg.z)
    } else {
        Vec3::new(0.0, 1.45, 0.0)
    };

    // Collect non-open interior wall segments + ladders so the eye never grazes a wall or rung.
    let mut wall_midpoints: Vec<Vec2> = interior
        .floor_edges
        .iter()
        .filter(|e| !matches!(e.kind, InteriorEdgeKind::Open | InteriorEdgeKind::Door))
        .map(|e| {
            let pa = tile_center(w, d, e.a, 0.0);
            let pb = tile_center(w, d, e.b, 0.0);
            Vec2::new(0.5 * (pa.x + pb.x), 0.5 * (pa.z + pb.z))
        })
        .collect();
    for portal in &interior.vertical_portals {
        let p0 = tile_center(w, d, portal.from.point, 0.0);
        let p1 = tile_center(w, d, portal.to.point, 0.0);
        wall_midpoints.push(Vec2::new(0.5 * (p0.x + p1.x), 0.5 * (p0.z + p1.z)));
    }

    let hall_cells: Vec<Point> = interior
        .zones
        .iter()
        .find(|z| z.role == InteriorZoneRole::LivingDining)
        .map(|z| z.cells.clone())
        .unwrap_or_else(|| vec![Point::new(w / 2, 1)]);

    let best_cell = hall_cells
        .iter()
        .copied()
        .max_by(|&a, &b| {
            let score = |pt: Point| -> f32 {
                let c = tile_center(w, d, pt, 0.0);
                let c2 = Vec2::new(c.x, c.z);
                let dist_target = c2.distance(Vec2::new(target_local.x, target_local.z));
                let wall_clr = wall_midpoints
                    .iter()
                    .map(|wm| c2.distance(*wm))
                    .fold(3.0_f32, f32::min);
                // Prefer open hall cells with >= 0.85 m partition clearance and rich 2.4..5.5 m depth!
                let depth_bonus = if (1.8..=6.2).contains(&dist_target) {
                    dist_target * 1.15
                } else {
                    dist_target * 0.4
                };
                let edge_margin = (pt.x.min(w - 1 - pt.x).min(pt.y.min(d - 1 - pt.y))) as f32;
                wall_clr * 2.6 + depth_bonus + edge_margin * 0.35
            };
            score(a).total_cmp(&score(b))
        })
        .unwrap_or_else(|| Point::new(w / 2, 1));

    let mut local_eye = tile_center(w, d, best_cell, eye_h);
    // Pull 0.20 m toward the target center so outer perimeter walls never graze camera corners.
    let horiz = Vec2::new(target_local.x - local_eye.x, target_local.z - local_eye.z);
    if horiz.length() > 1.2 {
        let dir = horiz.normalize();
        local_eye.x += dir.x * 0.22;
        local_eye.z += dir.y * 0.22;
    }

    let eye = base + local_eye;
    let target = base + target_local;
    let delta = target - eye;
    let auto_yaw = (-delta.x).atan2(-delta.z);
    let yaw = expedition.archviz_yaw_deg.map_or(auto_yaw, f32::to_radians) + orbit_rad;
    let pitch = expedition.archviz_pitch_deg.clamp(-25.0, 25.0).to_radians();
    Transform::from_translation(eye).with_rotation(Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0))
}

#[allow(clippy::too_many_lines)]
fn build_proc_interior_meshes(
    interior: &SynthesizedInterior,
    archviz: bool,
) -> (Batch, Batch, Vec<(Vec3, f32, [f32; 3])>) {
    let mut batch = Batch::default();
    let mut bulbs = Batch::default();
    let mut lights: Vec<(Vec3, f32, [f32; 3])> = Vec::new();

    let w = interior.shell.inner_w;
    let d = interior.shell.inner_d;
    let wf = w as f32;
    let df = d as f32;
    let ceil_h = interior.shell.ceiling_h_m;
    let wall_t = interior.shell.wall_thickness_m.clamp(0.22, 0.46);
    let is_arch_vault = interior.shell.shell_id.contains("railway_arch");

    // Lithology-driven architectural PBR palette!
    let (ext_surface, ext_tint, int_surface, int_tint, floor_surface, floor_tint, wood_tint) =
        match interior.shell.lithology {
            LithologyKind::Granite => (
                Surface::TowerDressedStone,
                color([0.48, 0.50, 0.52], 1.0),
                Surface::UpperLimewash,
                color([0.85, 0.81, 0.74], 1.0),
                Surface::LivingParquet,
                color([0.62, 0.48, 0.34], 1.0),
                color([0.52, 0.36, 0.22], 1.0),
            ),
            LithologyKind::Sandstone => (
                Surface::UpperLimewash,
                color([0.84, 0.72, 0.55], 1.0),
                Surface::UpperLimewash,
                color([0.90, 0.82, 0.69], 1.0),
                Surface::KitchenQuarry,
                color([0.74, 0.56, 0.42], 1.0),
                color([0.46, 0.30, 0.18], 1.0),
            ),
            LithologyKind::Basalt => (
                Surface::TowerDressedStone,
                color([0.32, 0.34, 0.38], 1.0),
                Surface::UpperLimewash,
                color([0.86, 0.85, 0.82], 1.0),
                Surface::LivingParquet,
                color([0.68, 0.55, 0.39], 1.0),
                color([0.58, 0.42, 0.24], 1.0),
            ),
            LithologyKind::Shale => (
                Surface::MillBrick,
                color([0.58, 0.34, 0.26], 1.0),
                Surface::MillBrick,
                color([0.62, 0.38, 0.30], 1.0),
                Surface::Terrazzo,
                color([0.56, 0.55, 0.53], 1.0),
                color([0.40, 0.28, 0.18], 1.0),
            ),
            _ => (
                Surface::ResidentialLimestone,
                color([0.76, 0.73, 0.66], 1.0),
                Surface::UpperLimewash,
                color([0.88, 0.86, 0.82], 1.0),
                Surface::LivingParquet,
                color([0.64, 0.50, 0.36], 1.0),
                color([0.48, 0.34, 0.22], 1.0),
            ),
        };

    let poche_cap = color([0.14, 0.15, 0.17], 1.0);
    let steel_dark = color([0.18, 0.20, 0.23], 1.0);
    let hearth_brick = color([0.68, 0.32, 0.20], 1.0);
    let fire_glow = color([1.0, 0.68, 0.24], 1.0);
    let grow_glow = color([0.92, 0.98, 0.86], 1.0);
    let cistern_water = color([0.14, 0.80, 0.88], 1.0);
    let tile_wet = color([0.76, 0.82, 0.84], 1.0);
    let linen_white = color([0.90, 0.88, 0.83], 1.0);
    let sage_leaf = color([0.24, 0.52, 0.28], 1.0);
    let glass_tint = color([0.72, 0.86, 0.94], 1.0);
    let lamp_warm = color([1.0, 0.85, 0.56], 1.0);

    // 1. Ground Showcase Plinth Apron (recessed cleanly below `y = -0.02` for zero floor z-fighting!)
    batch.surface_box(
        Vec3::new(0.0, -0.49, 0.0),
        Vec3::new(wf + 3.2, 0.90, df + 3.2),
        color([0.36, 0.38, 0.40], 1.0),
        Surface::ParkSetts,
    );
    // Warm timber/stone threshold welcome mat outside street door!
    let door_outer = tile_center(w, d, interior.shell.street_door, 0.03) + Vec3::Z * 0.85;
    batch.surface_box(
        door_outer,
        Vec3::new(1.15, 0.06, 0.72),
        color([0.46, 0.36, 0.26], 1.0),
        Surface::ResidentialLimestone,
    );

    // 2. Per-Zone Floor Slabs Across All 3D SubDeckLayers!
    for z in &interior.zones {
        if z.role == InteriorZoneRole::StoragePlinth {
            // Pull-out timber storage drawer tucked cleanly under the raised plinth!
            for &c in &z.cells {
                let cp = tile_center(w, d, c, 0.46);
                batch.surface_box(cp, Vec3::new(0.92, 0.88, 0.92), wood_tint, Surface::Oak);
            }
            continue;
        }
        let (surf, tint, thick) = match z.role {
            InteriorZoneRole::CisternCourt => (Surface::PoolWater, cistern_water, 0.22),
            InteriorZoneRole::BathWc
            | InteriorZoneRole::BathWc2
            | InteriorZoneRole::BathShower
            | InteriorZoneRole::BathShower2
            | InteriorZoneRole::Vanity => (Surface::Terrazzo, tile_wet, 0.14),
            InteriorZoneRole::Kitchen | InteriorZoneRole::HearthCore => {
                (Surface::KitchenQuarry, color([0.62, 0.54, 0.46], 1.0), 0.14)
            }
            InteriorZoneRole::CellarLarder => (
                Surface::TowerDressedStone,
                color([0.40, 0.40, 0.42], 1.0),
                0.20,
            ),
            _ if z.layer == SubDeckLayer::Mezzanine => (Surface::Oak, wood_tint, 0.18),
            _ => (floor_surface, floor_tint, 0.14),
        };

        for &c in &z.cells {
            if z.role == InteriorZoneRole::CisternCourt {
                // Recessed stone basin floor (`-0.55 m`) + bright shimmering turquoise water (`-0.08 m`)!
                let base_c = tile_center(w, d, c, z.elevation_m);
                batch.surface_box(
                    base_c,
                    Vec3::new(1.0, 0.24, 1.0),
                    color([0.58, 0.56, 0.50], 1.0),
                    Surface::ResidentialLimestone,
                );
                batch.surface_box(
                    tile_center(w, d, c, -0.08),
                    Vec3::new(0.96, 0.08, 0.96),
                    cistern_water,
                    Surface::PoolWater,
                );
            } else {
                let cp = tile_center(w, d, c, z.elevation_m - thick * 0.5 + 0.02);
                batch.surface_box(cp, Vec3::new(1.0, thick, 1.0), tint, surf);
            }
        }

        // Mezzanine safety balustrade + structural timber/steel joists supporting overhanging loft pods!
        if z.layer == SubDeckLayer::Mezzanine && !z.cells.is_empty() {
            let min_x = z.cells.iter().map(|c| c.x).min().unwrap_or(0);
            let max_x = z.cells.iter().map(|c| c.x).max().unwrap_or(0);
            let min_y = z.cells.iter().map(|c| c.y).min().unwrap_or(0);
            let max_y = z.cells.iter().map(|c| c.y).max().unwrap_or(0);
            let p0 = tile_center(w, d, Point::new(min_x, min_y), z.elevation_m);
            let p1 = tile_center(w, d, Point::new(max_x, max_y), z.elevation_m);
            let span_x = (max_x - min_x + 1) as f32;
            let span_z = (max_y - min_y + 1) as f32;
            let mid = (p0 + p1) * 0.5;
            // Structural steel/oak rim beam underneath mezzanine edge.
            batch.surface_box(
                mid - Vec3::Y * 0.14,
                Vec3::new(span_x + 0.08, 0.14, span_z + 0.08),
                steel_dark,
                Surface::Sheet,
            );
            // Front oak safety rail (`+Z` side facing hall).
            let rail_z = mid.z + span_z * 0.5 - 0.06;
            batch.surface_box(
                Vec3::new(mid.x, z.elevation_m + 0.62, rail_z),
                Vec3::new(span_x, 0.08, 0.08),
                wood_tint,
                Surface::Oak,
            );
            for bx in min_x..=max_x {
                let bp = tile_center(w, d, Point::new(bx, min_y), z.elevation_m);
                batch.surface_box(
                    Vec3::new(bp.x, z.elevation_m + 0.31, rail_z),
                    Vec3::new(0.06, 0.62, 0.06),
                    wood_tint,
                    Surface::Oak,
                );
            }
            // Corner support columns down to floor if not resting directly atop Sound-Cube / Hearth!
            let over_booth_or_hearth = interior.zones.iter().any(|oz| {
                matches!(
                    oz.role,
                    InteriorZoneRole::VocationBooth | InteriorZoneRole::HearthCore
                ) && oz.cells.iter().any(|c| z.cells.contains(c))
            });
            if !over_booth_or_hearth {
                for &(cx, cz) in &[
                    (mid.x - span_x * 0.46, mid.z + span_z * 0.46),
                    (mid.x + span_x * 0.46, mid.z + span_z * 0.46),
                ] {
                    batch.surface_box(
                        Vec3::new(cx, z.elevation_m * 0.5, cz),
                        Vec3::new(0.14, z.elevation_m, 0.14),
                        steel_dark,
                        Surface::Sheet,
                    );
                }
            }
        }
    }

    // 3. Exterior Perimeter Walls (Cutaway Sills in Iso vs Full-Height + Ceiling/Vault in ArchViz!)
    let mut win_set: Vec<(CardinalSide, i32)> = interior.shell.window_edges.clone();
    win_set.sort_unstable();
    let has_win = |side: CardinalSide, idx: i32| win_set.binary_search(&(side, idx)).is_ok();

    let north_h = ceil_h;
    let west_h = ceil_h;
    let south_h = if archviz { ceil_h } else { 0.58 };
    let east_h = if archviz { ceil_h } else { 0.58 };

    // North (`y = d - 1`, `-Z`) and South (`y = 0`, `+Z`) exterior walls tile-by-tile
    for x in 0..w {
        let cx = (x as f32 + 0.5) - wf * 0.5;
        // North wall (always full height)
        let nz = -df * 0.5 - wall_t * 0.5;
        if has_win(CardinalSide::North, x) {
            // Sill + lintel + glazed window!
            batch.surface_box(
                Vec3::new(cx, 0.45, nz),
                Vec3::new(1.0, 0.90, wall_t),
                ext_tint,
                ext_surface,
            );
            batch.surface_box(
                Vec3::new(cx, 1.65, nz),
                Vec3::new(0.92, 1.50, 0.08),
                glass_tint,
                Surface::FacadeGlass,
            );
            batch.surface_box(
                Vec3::new(cx, 2.40 + (north_h - 2.40) * 0.5, nz),
                Vec3::new(1.0, (north_h - 2.40).max(0.35), wall_t),
                ext_tint,
                ext_surface,
            );
        } else {
            // Split inner plaster and outer stone into two strictly non-overlapping halves (zero Z-fighting!).
            let inner_t = wall_t * 0.52;
            let outer_t = wall_t * 0.48;
            batch.surface_box(
                Vec3::new(cx, north_h * 0.5, nz + outer_t * 0.5),
                Vec3::new(1.0, north_h, inner_t),
                int_tint,
                int_surface,
            );
            batch.surface_box(
                Vec3::new(cx, north_h * 0.5, nz - inner_t * 0.5),
                Vec3::new(1.0, north_h, outer_t),
                ext_tint,
                ext_surface,
            );
        }
        // South wall (street door opening + south glazing + cutaway sill in iso)
        let sz = df * 0.5 + wall_t * 0.5;
        let is_door = interior.shell.street_door == Point::new(x, 0);
        if is_door {
            if archviz {
                batch.surface_box(
                    Vec3::new(cx, 1.15, sz),
                    Vec3::new(0.90, 2.30, 0.10),
                    wood_tint,
                    Surface::DoorTimber,
                );
                batch.surface_box(
                    Vec3::new(cx, 2.30 + (south_h - 2.30) * 0.5, sz),
                    Vec3::new(1.0, (south_h - 2.30).max(0.3), wall_t),
                    ext_tint,
                    ext_surface,
                );
            }
        } else if archviz && has_win(CardinalSide::South, x) {
            batch.surface_box(
                Vec3::new(cx, 0.42, sz),
                Vec3::new(1.0, 0.84, wall_t),
                ext_tint,
                ext_surface,
            );
            batch.surface_box(
                Vec3::new(cx, 1.65, sz),
                Vec3::new(0.94, 1.62, 0.08),
                glass_tint,
                Surface::FacadeGlass,
            );
            batch.surface_box(
                Vec3::new(cx, 2.46 + (south_h - 2.46) * 0.5, sz),
                Vec3::new(1.0, (south_h - 2.46).max(0.3), wall_t),
                ext_tint,
                ext_surface,
            );
        } else {
            batch.surface_box(
                Vec3::new(cx, south_h * 0.5, sz),
                Vec3::new(1.0, south_h, wall_t),
                ext_tint,
                ext_surface,
            );
            if !archviz {
                batch.surface_box(
                    Vec3::new(cx, south_h + 0.03, sz),
                    Vec3::new(1.02, 0.06, wall_t + 0.02),
                    poche_cap,
                    Surface::Sheet,
                );
            }
        }
    }

    // West (`-X`) and East (`+X`) exterior walls
    for y in 0..d {
        let cz = df * 0.5 - (y as f32 + 0.5);
        let wx = -wf * 0.5 - wall_t * 0.5;
        let ex = wf * 0.5 + wall_t * 0.5;
        if has_win(CardinalSide::West, y) {
            batch.surface_box(
                Vec3::new(wx, 0.45, cz),
                Vec3::new(wall_t, 0.90, 1.0),
                ext_tint,
                ext_surface,
            );
            batch.surface_box(
                Vec3::new(wx, 1.65, cz),
                Vec3::new(0.08, 1.50, 0.92),
                glass_tint,
                Surface::FacadeGlass,
            );
            batch.surface_box(
                Vec3::new(wx, 2.40 + (west_h - 2.40) * 0.5, cz),
                Vec3::new(wall_t, (west_h - 2.40).max(0.35), 1.0),
                ext_tint,
                ext_surface,
            );
        } else {
            batch.surface_box(
                Vec3::new(wx, west_h * 0.5, cz),
                Vec3::new(wall_t, west_h, 1.0),
                int_tint,
                int_surface,
            );
        }
        batch.surface_box(
            Vec3::new(ex, east_h * 0.5, cz),
            Vec3::new(wall_t, east_h, 1.0),
            ext_tint,
            ext_surface,
        );
        if !archviz {
            batch.surface_box(
                Vec3::new(ex, east_h + 0.03, cz),
                Vec3::new(wall_t + 0.02, 0.06, 1.02),
                poche_cap,
                Surface::Sheet,
            );
        }
    }
    // Poché top caps on full-height North & West cutaway walls in Isometric mode!
    if !archviz {
        batch.surface_box(
            Vec3::new(0.0, north_h + 0.04, -df * 0.5 - wall_t * 0.5),
            Vec3::new(wf + wall_t * 2.0, 0.08, wall_t + 0.04),
            poche_cap,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(-wf * 0.5 - wall_t * 0.5, west_h + 0.04, 0.0),
            Vec3::new(wall_t + 0.04, 0.08, df + wall_t * 2.0),
            poche_cap,
            Surface::Sheet,
        );
    }

    // ArchViz Full Ceiling Slab & Timber Rafters (or Seamless Non-Overlapping Brick Barrel-Vault!)
    if is_arch_vault {
        // Exact vertex-to-vertex polygonal brick barrel-vault prism strips (ZERO overlapping Z-fighting!).
        let spring_y = 2.25_f32;
        let r_in = wf * 0.5 + 0.04;
        let r_out = r_in + 0.28;
        let half_z = df * 0.5 + wall_t;
        let segs = if archviz { 12usize } else { 6 };
        for i in 0..segs {
            let a0 = PI * (1.0 - i as f32 / 12.0);
            let a1 = PI * (1.0 - (i + 1) as f32 / 12.0);
            let (s0, c0) = a0.sin_cos();
            let (s1, c1) = a1.sin_cos();
            let rise = ceil_h - spring_y;
            let in0 = Vec3::new(r_in * c0, spring_y + rise * s0, 0.0);
            let in1 = Vec3::new(r_in * c1, spring_y + rise * s1, 0.0);
            let out0 = Vec3::new(r_out * c0, spring_y + (rise + 0.28) * s0, 0.0);
            let out1 = Vec3::new(r_out * c1, spring_y + (rise + 0.28) * s1, 0.0);
            let lower = [
                Vec3::new(in0.x, in0.y, -half_z),
                Vec3::new(in0.x, in0.y, half_z),
                Vec3::new(in1.x, in1.y, half_z),
                Vec3::new(in1.x, in1.y, -half_z),
            ];
            let upper = [
                Vec3::new(out0.x, out0.y, -half_z),
                Vec3::new(out0.x, out0.y, half_z),
                Vec3::new(out1.x, out1.y, half_z),
                Vec3::new(out1.x, out1.y, -half_z),
            ];
            batch.surface_prism(lower, upper, ext_tint, Surface::MillBrick);
        }
    } else if archviz {
        // Leave `CisternCourt` tiles genuinely OPEN TO THE SKY (`is_open_sky == true`)!
        let open_sky_tiles: Vec<Point> = interior
            .zones
            .iter()
            .filter(|z| z.is_open_sky)
            .flat_map(|z| z.cells.iter().copied())
            .collect();
        for x in 0..w {
            for y in 0..d {
                let pt = Point::new(x, y);
                if open_sky_tiles.contains(&pt) {
                    continue;
                }
                let cp = tile_center(w, d, pt, ceil_h + 0.12);
                batch.surface_box(
                    cp,
                    Vec3::new(1.02, 0.24, 1.02),
                    int_tint,
                    Surface::UpperLimewash,
                );
            }
        }
        // Exposed architectural timber ceiling joists.
        for by in (1..d).step_by(2) {
            let cz = df * 0.5 - (by as f32 + 0.5);
            batch.surface_box(
                Vec3::new(0.0, ceil_h - 0.10, cz),
                Vec3::new(wf, 0.18, 0.16),
                wood_tint,
                Surface::Oak,
            );
        }
    }

    // 4. Thin Interior `FloorEdge` Partitions (Zero Wall-Cell Area Loss!)
    for fe in &interior.floor_edges {
        if fe.kind == InteriorEdgeKind::Open {
            continue;
        }
        let pa = tile_center(w, d, fe.a, 0.0);
        let pb = tile_center(w, d, fe.b, 0.0);
        let mid = (pa + pb) * 0.5;
        let along_z = fe.a.x != fe.b.x;
        let (h, thick, tint, surf) = match fe.kind {
            InteriorEdgeKind::AcousticWall => (2.15, 0.14, wood_tint, Surface::Oak),
            InteriorEdgeKind::ThermalFlue => (2.50, 0.16, hearth_brick, Surface::MillBrick),
            InteriorEdgeKind::Door => (
                if archviz { 2.40 } else { 1.45 },
                0.09,
                wood_tint,
                Surface::DoorTimber,
            ),
            _ => (
                if archviz { 2.55 } else { 1.85 },
                0.10,
                int_tint,
                int_surface,
            ),
        };
        if fe.kind == InteriorEdgeKind::Door {
            // Draw framed open doorway header + jamb posts so circulation reads cleanly!
            let sz = if along_z {
                Vec3::new(thick, 0.34, 0.96)
            } else {
                Vec3::new(0.96, 0.34, thick)
            };
            batch.surface_box(
                Vec3::new(mid.x, h - 0.17, mid.z),
                sz,
                wood_tint,
                Surface::Oak,
            );
        } else {
            let base_thick = if fe.kind == InteriorEdgeKind::AcousticWall {
                0.09
            } else {
                thick
            };
            let sz = if along_z {
                Vec3::new(base_thick, h, 0.96)
            } else {
                Vec3::new(0.96, h, base_thick)
            };
            batch.surface_box(Vec3::new(mid.x, h * 0.5, mid.z), sz, tint, surf);
            // Proud non-overlapping vertical oak acoustic slats on BOTH faces (zero coplanar Z-fighting!).
            if fe.kind == InteriorEdgeKind::AcousticWall {
                for face_dir in [-1.0_f32, 1.0] {
                    for s in -2..=2 {
                        let off = s as f32 * 0.18;
                        let rp = if along_z {
                            Vec3::new(mid.x + face_dir * 0.065, h * 0.5, mid.z + off)
                        } else {
                            Vec3::new(mid.x + off, h * 0.5, mid.z + face_dir * 0.065)
                        };
                        let rsz = if along_z {
                            Vec3::new(0.036, h - 0.08, 0.065)
                        } else {
                            Vec3::new(0.065, h - 0.08, 0.036)
                        };
                        batch.surface_box(rp, rsz, wood_tint, Surface::Oak);
                    }
                }
            }
        }
    }

    // 5. Fixed Structural Grid Columns (Adaptive Reuse Shells!)
    for &col in &interior.shell.fixed_columns {
        let cp = tile_center(w, d, col, ceil_h * 0.5);
        batch.surface_box(
            cp,
            Vec3::new(0.42, ceil_h, 0.42),
            steel_dark,
            Surface::TowerDressedStone,
        );
    }

    // 6. Signature Hero Assemblies + Catalog `.glb` Furniture Props Per Zone!
    // Calibrate indoor illumination cleanly against Bevy's daylight physical EV100 exposure so
    // enclosed ArchViz rooms stay warm & balanced (no over-exposed highlight clipping on light limewash!).
    let is_light_plaster = matches!(interior.shell.lithology, LithologyKind::Sandstone);
    let light_scale = if archviz {
        if is_light_plaster { 14.0_f32 } else { 22.0_f32 }
    } else {
        2.8_f32
    };
    if archviz {
        let fill_k = if is_light_plaster { 0.55 } else { 1.0 };
        lights.push((
            Vec3::new(0.0, (ceil_h - 0.55).max(2.3), df * 0.34),
            1_800_000.0 * fill_k,
            [1.0, 0.96, 0.88],
        ));
        lights.push((
            Vec3::new(0.0, (ceil_h - 0.55).max(2.3), -df * 0.28),
            1_400_000.0 * fill_k,
            [1.0, 0.92, 0.78],
        ));
    }
    for z in &interior.zones {
        let base_y = z.elevation_m;
        // Zone ambient ceiling/hearth warm light + visible pendant bulb!
        if let Some(&mid_tile) = z.cells.get(z.cells.len() / 2)
            && matches!(
                z.role,
                InteriorZoneRole::LivingDining
                    | InteriorZoneRole::HearthCore
                    | InteriorZoneRole::VocationBooth
                    | InteriorZoneRole::CisternCourt
                    | InteriorZoneRole::Sleep
                    | InteriorZoneRole::Kitchen
            )
        {
            let lp = tile_center(w, d, mid_tile, (base_y + 2.35).min(ceil_h - 0.38));
            let (base_lumens, rgb) = match z.role {
                InteriorZoneRole::HearthCore => (95_000.0, [1.0, 0.72, 0.38]),
                InteriorZoneRole::CisternCourt => (70_000.0, [0.85, 0.96, 1.0]),
                _ => (65_000.0, [1.0, 0.90, 0.74]),
            };
            if archviz && z.layer == SubDeckLayer::Ground && !z.is_open_sky {
                bulbs.box_at(lp + Vec3::Y * 0.14, Vec3::new(0.22, 0.12, 0.22), lamp_warm);
            }
            lights.push((lp, base_lumens * light_scale, rgb));
        }

        // Acoustic Sound-Cube roof slab (`y = 2.10 m`) creating the walkable loft nest deck!
        if z.role == InteriorZoneRole::VocationBooth && !z.cells.is_empty() {
            for &c in &z.cells {
                let rp = tile_center(w, d, c, 2.08);
                batch.surface_box(rp, Vec3::new(1.0, 0.14, 1.0), wood_tint, Surface::Oak);
            }
        }

        // Sunken Cistern Courtyard perimeter mashrabiya cedar colonnade posts!
        if z.role == InteriorZoneRole::CisternCourt && !z.cells.is_empty() {
            let min_x = z.cells.iter().map(|c| c.x).min().unwrap_or(0);
            let max_x = z.cells.iter().map(|c| c.x).max().unwrap_or(0);
            let min_y = z.cells.iter().map(|c| c.y).min().unwrap_or(0);
            let max_y = z.cells.iter().map(|c| c.y).max().unwrap_or(0);
            for &(px, py) in &[
                (min_x, min_y),
                (max_x, min_y),
                (min_x, max_y),
                (max_x, max_y),
            ] {
                let cp = tile_center(w, d, Point::new(px, py), ceil_h * 0.5);
                batch.surface_box(
                    cp + Vec3::new(0.42, 0.0, 0.42),
                    Vec3::new(0.14, ceil_h, 0.14),
                    wood_tint,
                    Surface::Oak,
                );
            }
        }

        for prop in &z.props {
            let pos = tile_center(w, d, prop.tile, base_y + 0.01);
            match prop.kind {
                InteriorPropKind::MasonryHearthOven => {
                    // Hero Central Masonry Bread Oven + Proud Firebox Frame & Glowing Embers (zero Z-fighting!).
                    batch.surface_box(
                        pos + Vec3::Y * 0.78,
                        Vec3::new(0.90, 1.56, 0.90),
                        hearth_brick,
                        Surface::MillBrick,
                    );
                    batch.surface_box(
                        pos + Vec3::new(0.0, 0.95, 0.48),
                        Vec3::new(0.46, 0.42, 0.05),
                        steel_dark,
                        Surface::Sheet,
                    );
                    bulbs.box_at(
                        pos + Vec3::new(0.0, 0.92, 0.52),
                        Vec3::new(0.32, 0.28, 0.04),
                        fire_glow,
                    );
                    // Tall stone chimney flue starting cleanly atop the oven (`y = 1.56..ceil_h`)!
                    let flue_h = (ceil_h + 0.35 - 1.56).max(1.2);
                    batch.surface_box(
                        pos + Vec3::Y * (1.56 + flue_h * 0.5),
                        Vec3::new(0.42, flue_h, 0.42),
                        color([0.44, 0.44, 0.46], 1.0),
                        Surface::TowerDressedStone,
                    );
                }
                InteriorPropKind::FirewoodRack => {
                    batch.surface_box(
                        pos + Vec3::Y * 0.45,
                        Vec3::new(0.74, 0.86, 0.36),
                        wood_tint,
                        Surface::Oak,
                    );
                }
                InteriorPropKind::TieredHydroponicRack => {
                    // 3-Tier Open-Frame South Window Hydroponic Food Wall with Lush Herbs & Grow Strips!
                    for side in [-0.36_f32, 0.36] {
                        batch.surface_box(
                            pos + Vec3::new(side, 1.05, 0.0),
                            Vec3::new(0.05, 2.10, 0.36),
                            steel_dark,
                            Surface::Sheet,
                        );
                    }
                    for tier in 0..3 {
                        let ty = 0.45 + tier as f32 * 0.62;
                        batch.surface_box(
                            pos + Vec3::Y * ty,
                            Vec3::new(0.84, 0.10, 0.34),
                            linen_white,
                            Surface::UpperLimewash,
                        );
                        batch.surface_box(
                            pos + Vec3::Y * (ty + 0.14),
                            Vec3::new(0.76, 0.18, 0.28),
                            sage_leaf,
                            Surface::Grass,
                        );
                        bulbs.box_at(
                            pos + Vec3::Y * (ty + 0.46),
                            Vec3::new(0.72, 0.04, 0.06),
                            grow_glow,
                        );
                    }
                    add_glb(
                        &mut batch,
                        "kits/models/houseplant-ficus.glb",
                        pos + Vec3::X * 0.35,
                        0.0,
                        0.72,
                    );
                }
                InteriorPropKind::SeedBench => {
                    add_glb(
                        &mut batch,
                        "kits/models/houseplant-bonsai.glb",
                        pos,
                        0.2,
                        0.85,
                    );
                    add_glb(
                        &mut batch,
                        "kits/models/houseplant-evergreen.glb",
                        pos + Vec3::X * -0.25,
                        0.8,
                        0.75,
                    );
                }
                InteriorPropKind::StoneCisternBasin => {
                    add_glb(
                        &mut batch,
                        "kits/models/houseplant-orange.glb",
                        pos + Vec3::new(0.45, 0.55, 0.45),
                        0.3,
                        0.80,
                    );
                }
                InteriorPropKind::CourtyardBench => {
                    add_glb(
                        &mut batch,
                        "kits/models/home-activity-rug-madder-kilim.glb",
                        pos + Vec3::new(0.0, 0.55, 0.9),
                        0.0,
                        0.90,
                    );
                }
                InteriorPropKind::AcousticBaffleDesk => {
                    add_glb(
                        &mut batch,
                        "kits/models/guest-writing-desk.glb",
                        pos,
                        0.0,
                        0.85,
                    );
                    add_glb(
                        &mut batch,
                        "kits/models/home-activity-desk-lamp.glb",
                        pos + Vec3::Y * 0.76,
                        0.0,
                        0.85,
                    );
                }
                InteriorPropKind::PracticeChair => {
                    add_glb(
                        &mut batch,
                        "kits/models/home-activity-dining-chair.glb",
                        pos,
                        PI,
                        0.92,
                    );
                }
                InteriorPropKind::Toilet => {
                    add_glb(&mut batch, "kits/models/guest-toilet.glb", pos, 0.0, 0.92);
                }
                InteriorPropKind::Shower => {
                    add_glb(
                        &mut batch,
                        "kits/models/domestic76-bath-shower.glb",
                        pos,
                        0.0,
                        0.88,
                    );
                }
                InteriorPropKind::Basin
                | InteriorPropKind::BasinVanity
                | InteriorPropKind::DoubleBasinVanity => {
                    add_glb(
                        &mut batch,
                        "kits/models/domestic76-bath-vanity.glb",
                        pos,
                        0.0,
                        0.90,
                    );
                }
                InteriorPropKind::Stove | InteriorPropKind::PrepCounter => {
                    add_glb(
                        &mut batch,
                        "kits/models/kitchen72-pantry-counter.glb",
                        pos,
                        0.0,
                        0.90,
                    );
                }
                InteriorPropKind::FridgeLarder => {
                    add_glb(
                        &mut batch,
                        "kits/models/home-activity-kitchen-pantry.glb",
                        pos,
                        0.0,
                        0.90,
                    );
                }
                InteriorPropKind::LoftFutonBed
                | InteriorPropKind::TimberLoftBed
                | InteriorPropKind::MezzanineCot => {
                    add_glb(
                        &mut batch,
                        "kits/models/domestic76-bedroom-cot.glb",
                        pos,
                        FRAC_PI_2,
                        0.88,
                    );
                }
                InteriorPropKind::Bed | InteriorPropKind::StepFreeMurphyBed => {
                    add_glb(
                        &mut batch,
                        "kits/models/guest-hotel-bed.glb",
                        pos,
                        0.0,
                        0.88,
                    );
                }
                InteriorPropKind::Wardrobe | InteriorPropKind::CompactWardrobe => {
                    add_glb(
                        &mut batch,
                        "kits/models/bedroom132-wardrobe.glb",
                        pos,
                        0.0,
                        0.85,
                    );
                }
                InteriorPropKind::ReadingLamp => {
                    bulbs.box_at(pos + Vec3::Y * 0.42, Vec3::new(0.18, 0.22, 0.18), lamp_warm);
                }
                InteriorPropKind::CommunalDiningTable
                | InteriorPropKind::ConvertibleDropLeafTable => {
                    add_glb(
                        &mut batch,
                        "kits/models/home-activity-trestle-table.glb",
                        pos,
                        0.0,
                        0.92,
                    );
                    add_glb(
                        &mut batch,
                        "kits/models/home-activity-dining-chair.glb",
                        pos + Vec3::Z * 0.68,
                        PI,
                        0.92,
                    );
                    add_glb(
                        &mut batch,
                        "kits/models/home-activity-dining-chair.glb",
                        pos - Vec3::Z * 0.68,
                        0.0,
                        0.92,
                    );
                }
                InteriorPropKind::VocationBench => {
                    add_glb(
                        &mut batch,
                        "kits/models/frontage139-workbench.glb",
                        pos,
                        0.0,
                        0.88,
                    );
                }
                InteriorPropKind::OverheadGantryRack => {
                    add_glb(
                        &mut batch,
                        "kits/models/industrial123-rack-timber.glb",
                        pos,
                        0.0,
                        0.80,
                    );
                }
                InteriorPropKind::CoatRack => {
                    add_glb(
                        &mut batch,
                        "kits/models/bath124-towel-rack.glb",
                        pos,
                        0.0,
                        0.90,
                    );
                }
                _ => {}
            }
        }
    }

    // 7. Vertical Portals: Timber Ladders to Mezzanine Pods & Brass-Ring Cellar Trapdoor Hatch!
    for portal in &interior.vertical_portals {
        match portal.kind {
            worldgen::storeys::VerticalPortalKind::Ladder => {
                let p_bot = tile_center(w, d, portal.from.point, 0.0);
                let p_top =
                    tile_center(w, d, portal.to.point, SubDeckLayer::Mezzanine.elevation_m());
                let mid = p_bot.lerp(p_top, 0.5);
                let h = SubDeckLayer::Mezzanine.elevation_m();
                for sx in [-0.20_f32, 0.20] {
                    batch.surface_box(
                        Vec3::new(mid.x + sx, h * 0.5, mid.z),
                        Vec3::new(0.06, h + 0.15, 0.06),
                        wood_tint,
                        Surface::Oak,
                    );
                }
                for rung in 1..=6 {
                    let ry = rung as f32 * (h / 7.0);
                    batch.surface_box(
                        Vec3::new(mid.x, ry, mid.z),
                        Vec3::new(0.42, 0.05, 0.05),
                        wood_tint,
                        Surface::Oak,
                    );
                }
            }
            worldgen::storeys::VerticalPortalKind::TrapdoorHatch => {
                let p_hatch = tile_center(w, d, portal.from.point, 0.04);
                batch.surface_box(
                    p_hatch,
                    Vec3::new(0.82, 0.06, 0.82),
                    wood_tint,
                    Surface::DoorTimber,
                );
                batch.surface_box(
                    p_hatch + Vec3::new(0.24, 0.05, 0.0),
                    Vec3::new(0.12, 0.04, 0.12),
                    color([0.74, 0.58, 0.24], 1.0),
                    Surface::Sheet,
                );
            }
            worldgen::storeys::VerticalPortalKind::PlinthStep => {
                let p_step = tile_center(w, d, portal.from.point, 0.26);
                batch.surface_box(p_step, Vec3::new(0.85, 0.52, 0.45), wood_tint, Surface::Oak);
            }
        }
    }

    (batch, bulbs, lights)
}

/// Helper: place a grounded 3D plated craft smashburger + golden fries + tall drink glass!
fn add_plated_craft_burger(batch: &mut Batch, center: Vec3) {
    let wood_board = color([0.46, 0.30, 0.17], 1.0);
    let bun_gold = color([0.78, 0.54, 0.24], 1.0);
    let sear_beef = color([0.26, 0.14, 0.09], 1.0);
    let cheddar = color([0.94, 0.68, 0.14], 1.0);
    let lettuce = color([0.26, 0.56, 0.22], 1.0);
    let tomato = color([0.78, 0.18, 0.14], 1.0);
    let fry_gold = color([0.90, 0.72, 0.24], 1.0);
    let amber_pour = color([0.76, 0.42, 0.10], 1.0);
    // Serving oak paddle board.
    batch.surface_box(
        center + Vec3::Y * 0.018,
        Vec3::new(0.46, 0.032, 0.28),
        wood_board,
        Surface::Oak,
    );
    // Bottom toasted bun -> seared patty -> melted cheddar -> crisp lettuce/tomato -> brioche crown!
    let bx = center.x - 0.08;
    let bz = center.z;
    batch.surface_box(
        Vec3::new(bx, center.y + 0.052, bz),
        Vec3::new(0.16, 0.036, 0.16),
        bun_gold,
        Surface::UpperLimewash,
    );
    batch.surface_box(
        Vec3::new(bx, center.y + 0.088, bz),
        Vec3::new(0.18, 0.034, 0.18),
        sear_beef,
        Surface::RoofTile,
    );
    batch.surface_box(
        Vec3::new(bx, center.y + 0.112, bz),
        Vec3::new(0.19, 0.018, 0.19),
        cheddar,
        Surface::Sheet,
    );
    batch.surface_box(
        Vec3::new(bx, center.y + 0.128, bz),
        Vec3::new(0.17, 0.016, 0.17),
        lettuce,
        Surface::Grass,
    );
    batch.surface_box(
        Vec3::new(bx, center.y + 0.142, bz),
        Vec3::new(0.15, 0.014, 0.15),
        tomato,
        Surface::RoofTile,
    );
    batch.surface_box(
        Vec3::new(bx, center.y + 0.170, bz),
        Vec3::new(0.16, 0.044, 0.16),
        bun_gold,
        Surface::UpperLimewash,
    );
    // Side basket of crisp fries + tall craft cider / stout glass!
    batch.surface_box(
        Vec3::new(center.x + 0.13, center.y + 0.075, bz),
        Vec3::new(0.14, 0.09, 0.14),
        fry_gold,
        Surface::UpperLimewash,
    );
    batch.surface_box(
        Vec3::new(center.x + 0.28, center.y + 0.095, bz - 0.07),
        Vec3::new(0.08, 0.19, 0.08),
        amber_pour,
        Surface::FacadeGlass,
    );
}

/// Report 34 (`v25`): Live 3D PBR Showcase — *The Bear* Brigade Kitchen, Expo Pass & Marcus's Pâtisserie Lab!
#[allow(clippy::too_many_lines)]
fn build_bear_kitchen_scene(archviz: bool) -> (Batch, Batch, Vec<(Vec3, f32, [f32; 3])>) {
    let mut batch = Batch::default();
    let mut bulbs = Batch::default();
    let mut lights: Vec<(Vec3, f32, [f32; 3])> = Vec::new();

    let wf = 11.2_f32;
    let df = 8.6_f32;
    let ceil_h = 3.65_f32;
    let wall_t = 0.28_f32;
    let hx = wf * 0.5;
    let hz = df * 0.5;

    let steel_bright = color([0.74, 0.77, 0.80], 1.0);
    let steel_dark = color([0.22, 0.24, 0.27], 1.0);
    let copper_warm = color([0.74, 0.44, 0.24], 1.0);
    let marble_white = color([0.92, 0.90, 0.86], 1.0);
    let brick_chicago = color([0.56, 0.30, 0.24], 1.0);
    let plaster_clean = color([0.86, 0.85, 0.82], 1.0);
    let quarry_floor = color([0.44, 0.45, 0.47], 1.0);
    let oak_butcher = color([0.62, 0.43, 0.25], 1.0);
    let walnut_dark = color([0.30, 0.20, 0.13], 1.0);
    let choc_dark = color([0.20, 0.11, 0.08], 1.0);
    let honey_glaze = color([0.86, 0.62, 0.24], 1.0);
    let poche_cap = color([0.16, 0.17, 0.19], 1.0);
    let heat_glow = color([1.0, 0.62, 0.22], 1.0);
    let gas_flame = color([0.35, 0.72, 1.0], 1.0);
    let lamp_crisp = color([1.0, 0.92, 0.78], 1.0);

    // 1. Plinth & Commercial Quarry-Tile Kitchen Floor (zero coplanar overlap!).
    batch.surface_box(
        Vec3::new(0.0, -0.26, 0.0),
        Vec3::new(wf + 1.0, 0.48, df + 1.0),
        color([0.32, 0.33, 0.35], 1.0),
        Surface::Concrete,
    );
    batch.surface_box(
        Vec3::new(0.0, -0.02, 0.0),
        Vec3::new(wf, 0.06, df),
        quarry_floor,
        Surface::KitchenQuarry,
    );

    // 2. Shell Walls (North brick & limewash full height; South/East/West cutaway-aware!).
    // Non-overlapping North wall: inner clean plaster (`-hz`) + outer brick (`-hz - 0.14`).
    batch.surface_box(
        Vec3::new(0.0, ceil_h * 0.5, -hz + 0.07),
        Vec3::new(wf, ceil_h, 0.14),
        plaster_clean,
        Surface::UpperLimewash,
    );
    batch.surface_box(
        Vec3::new(0.0, ceil_h * 0.5, -hz - 0.08),
        Vec3::new(wf + 0.28, ceil_h, 0.16),
        brick_chicago,
        Surface::MillBrick,
    );
    // West wall full height (receiving & cold pantry backdrop).
    batch.surface_box(
        Vec3::new(-hx, ceil_h * 0.5, 0.0),
        Vec3::new(wall_t, ceil_h, df),
        brick_chicago,
        Surface::MillBrick,
    );
    // East & South walls: lowered to crisp 0.52 m sills in isometric cutaway, full in ArchViz!
    let cut_h = if archviz { ceil_h } else { 0.52 };
    batch.surface_box(
        Vec3::new(hx, cut_h * 0.5, 0.0),
        Vec3::new(wall_t, cut_h, df),
        plaster_clean,
        Surface::UpperLimewash,
    );
    batch.surface_box(
        Vec3::new(0.0, cut_h * 0.5, hz),
        Vec3::new(wf + wall_t, cut_h, wall_t),
        brick_chicago,
        Surface::MillBrick,
    );
    if !archviz {
        batch.surface_box(
            Vec3::new(hx, cut_h + 0.03, 0.0),
            Vec3::new(wall_t + 0.04, 0.06, df + 0.04),
            poche_cap,
            Surface::Slate,
        );
        batch.surface_box(
            Vec3::new(0.0, cut_h + 0.03, hz),
            Vec3::new(wf + wall_t + 0.04, 0.06, wall_t + 0.04),
            poche_cap,
            Surface::Slate,
        );
    } else {
        // Enclosed industrial ceiling + dark steel beams + linear kitchen pendants!
        batch.surface_box(
            Vec3::new(0.0, ceil_h + 0.12, 0.0),
            Vec3::new(wf + 0.4, 0.22, df + 0.4),
            plaster_clean,
            Surface::UpperLimewash,
        );
        for bx in [-3.4_f32, 0.0, 3.4] {
            batch.surface_box(
                Vec3::new(bx, ceil_h - 0.14, 0.0),
                Vec3::new(0.18, 0.24, df - 0.4),
                steel_dark,
                Surface::Sheet,
            );
        }
    }

    // 3. NORTH HOT LINE: 6-Burner Gas Range, Cast-Iron Flat-Top, Copper Pans & Extraction Hood!
    batch.surface_box(
        Vec3::new(-0.8, 0.45, -3.55),
        Vec3::new(5.6, 0.90, 1.05),
        steel_bright,
        Surface::Sheet,
    );
    // Cast-iron flat-top griddle + glowing blue gas burner rings + copper saute pans!
    batch.surface_box(
        Vec3::new(-2.1, 0.94, -3.55),
        Vec3::new(2.1, 0.07, 0.84),
        steel_dark,
        Surface::Sheet,
    );
    for (bi, &bx) in [-0.45_f32, 0.35, 1.15].iter().enumerate() {
        for bz in [-3.76_f32, -3.32] {
            bulbs.box_at(
                Vec3::new(bx, 0.95, bz),
                Vec3::new(0.24, 0.04, 0.24),
                gas_flame,
            );
            if (bi + if bz < -3.5 { 0 } else { 1 }) % 2 == 0 {
                // Simmering copper stockpot / saute pan over flame!
                batch.surface_box(
                    Vec3::new(bx, 1.08, bz),
                    Vec3::new(0.32, 0.22, 0.32),
                    copper_warm,
                    Surface::Sheet,
                );
            }
        }
    }
    // Overhead brushed-steel Commercial Fume Extraction Canopy Hood (`y = 2.45..3.25`).
    batch.surface_box(
        Vec3::new(-0.8, 2.75, -3.50),
        Vec3::new(5.8, 0.72, 1.25),
        steel_bright,
        Surface::Sheet,
    );
    // Diegetic Brigade Pass Menu & Callout Chalkboard mounted cleanly across the Extraction Hood (+Z)!
    batch.add_sign(DiegeticSign::new(
        Vec3::new(-0.8, 2.75, -2.84),
        Quat::IDENTITY,
        3.8,
        0.66,
        SignStyle::Chalkboard,
        [
            "THE BEAR - BRIGADE PASS | YES, CHEF!",
            "SHORT-RIB RISOTTO $38 | SCALLOP BEURRE BLANC $42 | DUCK CONFIT $36",
        ],
    ));
    // Marcus's Patisserie Lab Printed Linen Board mounted above the marble lamination counter (-X)!
    batch.add_sign(DiegeticSign::new(
        Vec3::new(5.38, 2.38, -1.35),
        Quat::from_rotation_y(-FRAC_PI_2),
        2.4,
        0.88,
        SignStyle::PrintedCard,
        [
            "MARCUS PATISSERIE LAB",
            "COPENHAGEN CHOCOLATE CAKE $16",
            "HONEY BRIOCHE DONUT $9 | BASQUE CHEESECAKE $14",
            "YUZU BASIL SORBET $11 | KOUIGN-AMANN $7",
        ],
    ));
    // West Cold-Chain Receiving & Daily Brigade Prep Schedule mounted on brick pantry wall (+X)!
    batch.add_sign(DiegeticSign::new(
        Vec3::new(-5.40, 2.35, -0.20),
        Quat::from_rotation_y(FRAC_PI_2),
        2.2,
        0.96,
        SignStyle::PrintedCard,
        [
            "DAILY BRIGADE SCHEDULE",
            "06:00 COLD-CHAIN PURVEYOR CHECK",
            "16:00 FAMILY MEAL BUCATINI",
            "17:30 DINNER SERVICE - HANDS!",
        ],
    ));
    bulbs.box_at(
        Vec3::new(-0.8, 2.36, -3.50),
        Vec3::new(4.8, 0.06, 0.14),
        lamp_crisp,
    );
    // Wall herb shelf & copper utensil rail along the North line.
    add_glb(
        &mut batch,
        "kits/models/kitchen129-wall-utensil-rail.glb",
        Vec3::new(-1.8, 1.65, -4.05),
        0.0,
        1.1,
    );
    add_glb(
        &mut batch,
        "kits/models/kitchen129-wall-herb-ledge.glb",
        Vec3::new(0.6, 1.65, -4.05),
        0.0,
        1.1,
    );
    add_glb(
        &mut batch,
        "kits/models/kitchen72-service-sink.glb",
        Vec3::new(-4.35, 0.02, -3.50),
        0.0,
        1.0,
    );

    // 4. CENTRAL BRIGADE PREP ISLAND & GLOWING COPPER EXPO PASS ("Hands! Yes, Chef!")
    batch.surface_box(
        Vec3::new(-0.6, 0.46, -0.45),
        Vec3::new(5.6, 0.92, 1.48),
        steel_bright,
        Surface::Sheet,
    );
    // Beechwood butcher blocks + colorful mise-en-place 6th-pan rail (tomato, basil, butter, jus)!
    for bx in [-2.4_f32, -0.6, 1.2] {
        batch.surface_box(
            Vec3::new(bx, 0.95, -0.78),
            Vec3::new(0.82, 0.06, 0.48),
            oak_butcher,
            Surface::Oak,
        );
    }
    let mise_colors = [
        color([0.78, 0.16, 0.14], 1.0), // San Marzano pomodoro
        color([0.20, 0.56, 0.22], 1.0), // Fresh sweet basil
        color([0.92, 0.78, 0.28], 1.0), // Cultured butter
        color([0.42, 0.20, 0.10], 1.0), // Short-rib braising jus
        color([0.84, 0.72, 0.54], 1.0), // Parmigiano-Reggiano
        color([0.62, 0.14, 0.28], 1.0), // Morello cherry gastrique
    ];
    for (mi, &mc) in mise_colors.iter().enumerate() {
        batch.surface_box(
            Vec3::new(-2.35 + mi as f32 * 0.42, 0.97, -0.18),
            Vec3::new(0.32, 0.08, 0.24),
            mc,
            Surface::RoofTile,
        );
    }
    // Elevated Copper Expo Pass Bridge (`y = 1.62`) + Warm Heat-Lamps + 8 Paper Order Tickets!
    for sx in [-2.8_f32, 1.6] {
        batch.surface_box(
            Vec3::new(sx, 1.28, 0.12),
            Vec3::new(0.08, 0.72, 0.08),
            steel_dark,
            Surface::Sheet,
        );
    }
    batch.surface_box(
        Vec3::new(-0.6, 1.64, 0.12),
        Vec3::new(4.8, 0.10, 0.34),
        copper_warm,
        Surface::Sheet,
    );
    for hx_l in [-2.0_f32, -0.6, 0.8] {
        bulbs.box_at(
            Vec3::new(hx_l, 1.56, 0.12),
            Vec3::new(0.68, 0.06, 0.12),
            heat_glow,
        );
        // Finished gourmet porcelain plate resting under the Expo heat lamp!
        batch.surface_box(
            Vec3::new(hx_l, 0.94, 0.05),
            Vec3::new(0.38, 0.03, 0.38),
            marble_white,
            Surface::Terrazzo,
        );
        batch.surface_box(
            Vec3::new(hx_l, 0.99, 0.05),
            Vec3::new(0.22, 0.08, 0.22),
            color([0.48, 0.22, 0.12], 1.0),
            Surface::RoofTile,
        );
    }
    // Fluttering cream order tickets clipped along the Expo ticket rail!
    for ti in 0..8 {
        batch.surface_box(
            Vec3::new(-2.45 + ti as f32 * 0.52, 1.48, 0.31),
            Vec3::new(0.14, 0.24, 0.02),
            marble_white,
            Surface::UpperLimewash,
        );
    }

    // 5. MARCUS'S PATISSERIE & DESSERT LAB (East Bay: Carrara Marble Counter + Chocolate Cake & Donuts!)
    batch.surface_box(
        Vec3::new(4.25, 0.45, -1.35),
        Vec3::new(1.55, 0.90, 4.4),
        walnut_dark,
        Surface::Oak,
    );
    batch.surface_box(
        Vec3::new(4.25, 0.93, -1.35),
        Vec3::new(1.64, 0.08, 4.5),
        marble_white,
        Surface::Terrazzo,
    );
    // 3-Tier Copenhagen Dark Chocolate Cake on brass stand + caramelized honey-brioche donuts!
    batch.surface_box(
        Vec3::new(4.05, 1.12, -2.1),
        Vec3::new(0.42, 0.30, 0.42),
        choc_dark,
        Surface::RoofTile,
    );
    batch.surface_box(
        Vec3::new(4.05, 1.32, -2.1),
        Vec3::new(0.28, 0.14, 0.28),
        choc_dark,
        Surface::RoofTile,
    );
    for di in 0..4 {
        batch.surface_box(
            Vec3::new(
                4.05 + (di % 2) as f32 * 0.24,
                1.03,
                -0.95 + (di / 2) as f32 * 0.24,
            ),
            Vec3::new(0.16, 0.10, 0.16),
            honey_glaze,
            Surface::UpperLimewash,
        );
    }
    // Burnt Basque Cheesecake & espresso carafe beside Marcus's marble slab!
    batch.surface_box(
        Vec3::new(4.10, 1.06, 0.05),
        Vec3::new(0.32, 0.16, 0.32),
        color([0.62, 0.36, 0.16], 1.0),
        Surface::RoofTile,
    );
    add_glb(
        &mut batch,
        "kits/models/service-carafe.glb",
        Vec3::new(4.15, 0.97, 0.55),
        0.3,
        1.0,
    );
    add_glb(
        &mut batch,
        "kits/models/kitchen129-wall-ceramics.glb",
        Vec3::new(5.28, 1.72, -1.3),
        -FRAC_PI_2,
        1.05,
    );

    // 6. WALK-IN COLD PANTRY & FARM-TO-PASS RECEIVING SHELVES (West Bay!)
    add_glb(
        &mut batch,
        "kits/models/market162-cold-shelf.glb",
        Vec3::new(-4.85, 0.02, -1.35),
        FRAC_PI_2,
        0.95,
    );
    add_glb(
        &mut batch,
        "kits/models/industrial123-rack-food.glb",
        Vec3::new(-4.85, 0.02, 1.05),
        FRAC_PI_2,
        0.92,
    );
    add_glb(
        &mut batch,
        "kits/models/home-activity-kitchen-pantry.glb",
        Vec3::new(-4.75, 0.02, 2.75),
        FRAC_PI_2,
        0.95,
    );

    // 7. CHEF'S LIVE-EDGE WALNUT TASTING COUNTER (South Bay, looking right over the Expo Pass!)
    batch.surface_box(
        Vec3::new(-0.6, 0.52, 2.35),
        Vec3::new(4.8, 1.04, 0.78),
        walnut_dark,
        Surface::Oak,
    );
    batch.surface_box(
        Vec3::new(-0.6, 1.06, 2.35),
        Vec3::new(4.95, 0.07, 0.90),
        oak_butcher,
        Surface::Oak,
    );
    for sx in [-2.1_f32, -1.1, -0.1, 0.9] {
        add_glb(
            &mut batch,
            "kits/models/home-activity-dining-chair.glb",
            Vec3::new(sx, 0.02, 3.05),
            PI,
            0.96,
        );
    }
    add_plated_craft_burger(&mut batch, Vec3::new(-1.1, 1.10, 2.32));
    add_glb(
        &mut batch,
        "kits/models/houseplant-ficus.glb",
        Vec3::new(4.2, 0.02, 2.95),
        0.2,
        1.05,
    );

    // Rich cinematic *The Bear* brigade lighting (`v42`: zero chalky plaster/sign blowout!).
    lights.push((Vec3::new(-0.8, 2.95, -2.5), 540_000.0, [1.0, 0.94, 0.85]));
    lights.push((Vec3::new(-0.6, 2.35, 0.2), 480_000.0, [1.0, 0.84, 0.62]));
    lights.push((Vec3::new(3.6, 2.85, -1.2), 440_000.0, [1.0, 0.91, 0.78]));
    lights.push((Vec3::new(0.4, 2.90, 2.5), 420_000.0, [1.0, 0.89, 0.74]));

    (batch, bulbs, lights)
}

/// Report 34 (`v25`): Live 3D PBR Showcase — *Burger Frontier* Craft Bistro, Fruit/Pastry Vitrine
/// & Floor-to-Ceiling Backlit Cellar Wine, Craft Beer & Spirits/Liquor Wall!
#[allow(clippy::too_many_lines)]
fn build_burger_frontier_scene(archviz: bool) -> (Batch, Batch, Vec<(Vec3, f32, [f32; 3])>) {
    let mut batch = Batch::default();
    let mut bulbs = Batch::default();
    let mut lights: Vec<(Vec3, f32, [f32; 3])> = Vec::new();

    let wf = 11.2_f32;
    let df = 8.6_f32;
    let ceil_h = 3.65_f32;
    let wall_t = 0.28_f32;
    let hx = wf * 0.5;
    let hz = df * 0.5;

    let brick_warm = color([0.52, 0.27, 0.21], 1.0);
    let oak_dark = color([0.27, 0.18, 0.11], 1.0);
    let oak_mid = color([0.46, 0.31, 0.19], 1.0);
    let brass_bar = color([0.74, 0.58, 0.26], 1.0);
    let steel_dark = color([0.18, 0.19, 0.21], 1.0);
    let marble_top = color([0.88, 0.84, 0.78], 1.0);
    let poche_cap = color([0.15, 0.16, 0.18], 1.0);
    let backlight_gold = color([1.0, 0.78, 0.36], 1.0);
    let sear_glow = color([1.0, 0.54, 0.16], 1.0);

    // 1. Plinth & Warm Oak Parquet Dining Floor + Slate Tile Behind-Bar Zone.
    batch.surface_box(
        Vec3::new(0.0, -0.26, 0.0),
        Vec3::new(wf + 1.0, 0.48, df + 1.0),
        color([0.30, 0.28, 0.26], 1.0),
        Surface::Concrete,
    );
    batch.surface_box(
        Vec3::new(0.0, -0.02, 0.9),
        Vec3::new(wf, 0.06, df - 1.8),
        oak_mid,
        Surface::LivingParquet,
    );
    batch.surface_box(
        Vec3::new(0.0, -0.02, -hz + 0.9),
        Vec3::new(wf, 0.06, 1.8),
        color([0.36, 0.37, 0.39], 1.0),
        Surface::KitchenQuarry,
    );

    // 2. Shell Walls (North & East warm mill brick full height; South/West cutaway-aware!).
    batch.surface_box(
        Vec3::new(0.0, ceil_h * 0.5, -hz),
        Vec3::new(wf + wall_t, ceil_h, wall_t),
        brick_warm,
        Surface::MillBrick,
    );
    batch.surface_box(
        Vec3::new(hx, ceil_h * 0.5, 0.0),
        Vec3::new(wall_t, ceil_h, df),
        brick_warm,
        Surface::MillBrick,
    );
    let cut_h = if archviz { ceil_h } else { 0.52 };
    batch.surface_box(
        Vec3::new(-hx, cut_h * 0.5, 0.0),
        Vec3::new(wall_t, cut_h, df),
        brick_warm,
        Surface::MillBrick,
    );
    batch.surface_box(
        Vec3::new(0.0, cut_h * 0.5, hz),
        Vec3::new(wf + wall_t, cut_h, wall_t),
        brick_warm,
        Surface::MillBrick,
    );
    if !archviz {
        batch.surface_box(
            Vec3::new(-hx, cut_h + 0.03, 0.0),
            Vec3::new(wall_t + 0.04, 0.06, df + 0.04),
            poche_cap,
            Surface::Slate,
        );
        batch.surface_box(
            Vec3::new(0.0, cut_h + 0.03, hz),
            Vec3::new(wf + wall_t + 0.04, 0.06, wall_t + 0.04),
            poche_cap,
            Surface::Slate,
        );
    } else {
        batch.surface_box(
            Vec3::new(0.0, ceil_h + 0.12, 0.0),
            Vec3::new(wf + 0.4, 0.22, df + 0.4),
            oak_dark,
            Surface::Oak,
        );
        for bx in [-3.4_f32, 0.0, 3.4] {
            batch.surface_box(
                Vec3::new(bx, ceil_h - 0.14, 0.0),
                Vec3::new(0.20, 0.26, df - 0.4),
                oak_dark,
                Surface::Oak,
            );
        }
    }

    // 3. NORTH-WEST OPEN SMASHBURGER GRIDDLE & BRASS SERVICE PASS!
    batch.surface_box(
        Vec3::new(-2.45, 0.48, -2.55),
        Vec3::new(4.4, 0.96, 1.05),
        oak_dark,
        Surface::Oak,
    );
    batch.surface_box(
        Vec3::new(-2.45, 0.99, -2.55),
        Vec3::new(4.52, 0.08, 1.14),
        brass_bar,
        Surface::Sheet,
    );
    // Blistering cast-iron smashburger griddle + sizzling patties & melting cheese!
    batch.surface_box(
        Vec3::new(-2.55, 0.46, -3.72),
        Vec3::new(3.6, 0.92, 0.92),
        steel_dark,
        Surface::Sheet,
    );
    bulbs.box_at(
        Vec3::new(-2.55, 0.96, -3.72),
        Vec3::new(2.2, 0.04, 0.45),
        sear_glow,
    );
    for px in [-3.2_f32, -2.7, -2.2, -1.7] {
        batch.surface_box(
            Vec3::new(px, 1.01, -3.72),
            Vec3::new(0.24, 0.04, 0.24),
            color([0.28, 0.14, 0.08], 1.0),
            Surface::RoofTile,
        );
        batch.surface_box(
            Vec3::new(px, 1.04, -3.72),
            Vec3::new(0.22, 0.02, 0.22),
            color([0.95, 0.70, 0.14], 1.0),
            Surface::Sheet,
        );
    }
    // Copper hood + Burger Frontier menu chalkboard mounted above the griddle!
    batch.surface_box(
        Vec3::new(-2.55, 2.55, -3.62),
        Vec3::new(3.8, 0.62, 1.05),
        brass_bar,
        Surface::Sheet,
    );
    batch.surface_box(
        Vec3::new(-2.55, 1.78, -4.10),
        Vec3::new(3.2, 0.85, 0.06),
        steel_dark,
        Surface::Slate,
    );
    // Crisp high-contrast Burger Frontier Menu Chalkboard mounted cleanly proud of slate backing (+Z)!
    batch.add_sign(DiegeticSign::new(
        Vec3::new(-2.55, 1.78, -4.04),
        Quat::IDENTITY,
        3.12,
        0.82,
        SignStyle::Chalkboard,
        [
            "BURGER FRONTIER - CRAFT GRILL",
            "CHICAGO SMASH $15 | OKLAHOMA ONION $14 | BUTTER $16",
            "45D DRY-AGED AU POIVRE $26 | WAGYU BLACK GARLIC $29",
            "HATCH CHILE $18 | KIMCHI GOCHUJANG $18 | RACLETTE $23",
        ],
    ));
    // Glowing Backlit Cellar Wine, Craft Beer & Spirits Header crowning the 36-bottle wall (+Z)!
    batch.add_sign(DiegeticSign::new(
        Vec3::new(2.75, 3.06, -3.74),
        Quat::IDENTITY,
        4.10,
        0.54,
        SignStyle::IlluminatedCellar,
        [
            "CELLAR WINES, CRAFT STOUT & SPIRITS",
            "ISLAY 16Y | KY BOURBON | ALPINE AMARO | BAROLO | CHAMPAGNE",
        ],
    ));
    // East Orchard Fruit & Patisserie Vitrine Menu Chalkboard facing dining room (-X)!
    batch.add_sign(DiegeticSign::new(
        Vec3::new(5.40, 2.28, 0.85),
        Quat::from_rotation_y(-FRAC_PI_2),
        2.5,
        0.80,
        SignStyle::Chalkboard,
        [
            "ORCHARD FRUIT & PATISSERIE",
            "HONEYCRISP | BLOOD ORANGE | BLACK FIG | WHITE PEACH",
            "TARTE TATIN $14 | CORTADO $5 | GINGER SHRUB $8",
        ],
    ));
    add_plated_craft_burger(&mut batch, Vec3::new(-3.2, 1.04, -2.55));
    add_plated_craft_burger(&mut batch, Vec3::new(-1.6, 1.04, -2.55));

    // 4. NORTH-EAST BACKLIT CELLAR WINE, CRAFT BEER & SPIRITS / LIQUOR WALL (36 Glowing Bottles!)
    batch.surface_box(
        Vec3::new(2.75, 1.65, -3.96),
        Vec3::new(4.3, 3.10, 0.36),
        oak_dark,
        Surface::Oak,
    );
    let bottle_palette = [
        color([0.84, 0.48, 0.12], 1.0), // Islay Single-Malt & Kentucky Bourbon
        color([0.16, 0.54, 0.24], 1.0), // Alpine Herbal Amaro / Chartreuse
        color([0.52, 0.08, 0.12], 1.0), // Barolo & Burgundy Pinot Noir
        color([0.88, 0.74, 0.24], 1.0), // Brut Champagne
        color([0.18, 0.12, 0.10], 1.0), // Bourbon Barrel-Aged Stout
    ];
    for shelf in 0..4 {
        let sy = 0.88 + shelf as f32 * 0.56;
        batch.surface_box(
            Vec3::new(2.75, sy, -3.76),
            Vec3::new(4.05, 0.06, 0.36),
            oak_mid,
            Surface::Oak,
        );
        // Warm golden indirect cellar LED strip backlighting each shelf!
        bulbs.box_at(
            Vec3::new(2.75, sy + 0.06, -3.86),
            Vec3::new(3.85, 0.05, 0.04),
            backlight_gold,
        );
        for bi in 0..9 {
            let bx = 0.95 + bi as f32 * 0.44;
            let tone = bottle_palette[(shelf * 3 + bi) % bottle_palette.len()];
            // Bottle body + slender neck standing cleanly proud of the backlight!
            batch.surface_box(
                Vec3::new(bx, sy + 0.16, -3.68),
                Vec3::new(0.11, 0.25, 0.11),
                tone,
                Surface::FacadeGlass,
            );
            batch.surface_box(
                Vec3::new(bx, sy + 0.33, -3.68),
                Vec3::new(0.045, 0.10, 0.045),
                tone,
                Surface::FacadeGlass,
            );
        }
    }
    // Front oak & brass spirits tasting bar counter + bar stools!
    batch.surface_box(
        Vec3::new(2.75, 0.52, -2.15),
        Vec3::new(4.1, 1.04, 0.84),
        oak_dark,
        Surface::Oak,
    );
    batch.surface_box(
        Vec3::new(2.75, 1.06, -2.15),
        Vec3::new(4.24, 0.07, 0.96),
        marble_top,
        Surface::Terrazzo,
    );
    for sx in [1.35_f32, 2.35, 3.35, 4.25] {
        add_glb(
            &mut batch,
            "kits/models/home-activity-dining-chair.glb",
            Vec3::new(sx, 0.02, -1.35),
            PI,
            0.96,
        );
    }

    // 5. EAST ILLUMINATED ORCHARD FRUIT & PATISSERIE DISPLAY VITRINE!
    batch.surface_box(
        Vec3::new(4.55, 0.45, 0.85),
        Vec3::new(1.15, 0.90, 3.2),
        oak_dark,
        Surface::Oak,
    );
    batch.surface_box(
        Vec3::new(4.55, 1.24, 0.85),
        Vec3::new(0.92, 0.68, 3.0),
        color([0.82, 0.90, 0.94], 1.0),
        Surface::FacadeGlass,
    );
    // Vivid orchard fruit bowls (apples, blood oranges, peaches, figs) + pastry tarts inside vitrine!
    let fruit_tones = [
        color([0.84, 0.16, 0.16], 1.0), // Honeycrisp apple
        color([0.92, 0.36, 0.10], 1.0), // Blood orange
        color([0.94, 0.72, 0.56], 1.0), // White peach
        color([0.28, 0.14, 0.34], 1.0), // Black Mission fig
        color([0.78, 0.56, 0.20], 1.0), // Tarte Tatin & Kouign-Amann
    ];
    for (fi, &ft) in fruit_tones.iter().enumerate() {
        batch.surface_box(
            Vec3::new(4.45, 1.04, -0.35 + fi as f32 * 0.58),
            Vec3::new(0.42, 0.16, 0.42),
            ft,
            Surface::RoofTile,
        );
    }
    add_glb(
        &mut batch,
        "kits/models/service-carafe.glb",
        Vec3::new(4.45, 0.94, 2.75),
        0.2,
        1.0,
    );

    // 6. WARM BISTRO DINING FLOOR WITH PLATED SMASHBURGERS, KILIM RUGS & COZY LOUNGE!
    add_glb(
        &mut batch,
        "kits/models/home-activity-rug-madder-kilim.glb",
        Vec3::new(-1.8, 0.03, 1.25),
        0.0,
        1.35,
    );
    add_glb(
        &mut batch,
        "kits/models/home-activity-rug-tobacco-medallion.glb",
        Vec3::new(1.8, 0.03, 1.65),
        0.0,
        1.25,
    );

    // Hero foreground craft burger trestle table (`(-1.6, 1.15)`), round bistro table (`(1.75, 1.45)`), & lounge!
    add_glb(
        &mut batch,
        "kits/models/home-activity-trestle-table.glb",
        Vec3::new(-1.6, 0.02, 1.15),
        0.0,
        1.0,
    );
    add_plated_craft_burger(&mut batch, Vec3::new(-1.95, 0.78, 1.15));
    add_plated_craft_burger(&mut batch, Vec3::new(-1.20, 0.78, 1.15));
    for &(cx, cz, yaw) in &[
        (-1.95_f32, 0.32_f32, 0.0_f32),
        (-1.20, 0.32, 0.0),
        (-1.95, 1.98, PI),
        (-1.20, 1.98, PI),
    ] {
        add_glb(
            &mut batch,
            "kits/models/home-activity-dining-chair.glb",
            Vec3::new(cx, 0.02, cz),
            yaw,
            0.96,
        );
    }

    add_glb(
        &mut batch,
        "kits/models/home-activity-round-table.glb",
        Vec3::new(1.65, 0.02, 1.55),
        0.0,
        1.0,
    );
    add_plated_craft_burger(&mut batch, Vec3::new(1.65, 0.77, 1.55));
    add_glb(
        &mut batch,
        "kits/models/living-armchair.glb",
        Vec3::new(0.65, 0.02, 1.55),
        FRAC_PI_2,
        0.96,
    );
    add_glb(
        &mut batch,
        "kits/models/living-armchair.glb",
        Vec3::new(2.65, 0.02, 1.55),
        -FRAC_PI_2,
        0.96,
    );

    add_glb(
        &mut batch,
        "kits/models/houseplant-ficus.glb",
        Vec3::new(-4.5, 0.02, -0.4),
        0.2,
        1.1,
    );
    add_glb(
        &mut batch,
        "kits/models/houseplant-orange.glb",
        Vec3::new(4.1, 0.02, 3.2),
        0.4,
        1.05,
    );
    add_glb(
        &mut batch,
        "kits/models/bedroom136-floor-lamps.glb",
        Vec3::new(-4.4, 0.02, 2.2),
        0.0,
        1.05,
    );

    // Warm golden bistro pendant globes + cellar backlight illumination (`v43` calibrated chiaroscuro!).
    for &(px, pz) in &[(-2.2_f32, -2.2_f32), (2.5, -2.4), (-1.6, 1.2), (1.8, 1.5)] {
        bulbs.box_at(
            Vec3::new(px, 2.75, pz),
            Vec3::new(0.24, 0.22, 0.24),
            backlight_gold,
        );
    }
    lights.push((Vec3::new(-2.4, 2.75, -2.5), 520_000.0, [1.0, 0.86, 0.64]));
    lights.push((Vec3::new(2.7, 2.55, -2.8), 590_000.0, [1.0, 0.82, 0.52]));
    lights.push((Vec3::new(-1.5, 2.65, 1.4), 480_000.0, [1.0, 0.88, 0.70]));
    lights.push((Vec3::new(2.2, 2.65, 1.4), 460_000.0, [1.0, 0.88, 0.70]));

    (batch, bulbs, lights)
}

/// Report 38 (`v27a`): Live 3D PBR Showcase — **The Eighth Hearth: Secluded Mountain Culinary Sanctuary,
/// Legendary Cookware Relic Shrine, Martial Sand-Ring & Liberated Viceroy Spice Vault!**
#[allow(clippy::too_many_lines)]
fn build_legend_sanctuary_scene(archviz: bool) -> (Batch, Batch, Vec<(Vec3, f32, [f32; 3])>) {
    let mut batch = Batch::default();
    let mut bulbs = Batch::default();
    let mut lights: Vec<(Vec3, f32, [f32; 3])> = Vec::new();

    let wf = 11.6_f32;
    let df = 9.0_f32;
    let ceil_h = 3.95_f32;
    let wall_t = 0.30_f32;
    let hx = wf * 0.5;
    let hz = df * 0.5;

    let granite_dark = color([0.36, 0.37, 0.40], 1.0);
    let basalt_volc = color([0.20, 0.20, 0.22], 1.0);
    let limestone_warm = color([0.72, 0.68, 0.60], 1.0);
    let cedar_dark = color([0.26, 0.17, 0.11], 1.0);
    let cedar_warm = color([0.52, 0.34, 0.20], 1.0);
    let brass_gold = color([0.80, 0.62, 0.26], 1.0);
    let copper_still = color([0.78, 0.44, 0.22], 1.0);
    let steel_glacier = color([0.78, 0.86, 0.92], 1.0);
    let sand_dojo = color([0.84, 0.79, 0.68], 1.0);
    let poche_cap = color([0.15, 0.16, 0.18], 1.0);
    let hearth_fire = color([1.0, 0.58, 0.16], 1.0);
    let vault_gold = color([1.0, 0.82, 0.38], 1.0);
    let biolum_kelp = color([0.16, 0.82, 0.68], 1.0);
    let glacier_cyan = color([0.58, 0.88, 1.0], 1.0);

    // 1. Mountain Granite Foundation Plinth & Split Stone/Parquet Sanctuary Floor.
    batch.surface_box(
        Vec3::new(0.0, -0.28, 0.0),
        Vec3::new(wf + 1.1, 0.52, df + 1.1),
        granite_dark,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        Vec3::new(-hx * 0.5, -0.02, 0.0),
        Vec3::new(wf * 0.5, 0.06, df),
        color([0.42, 0.43, 0.45], 1.0),
        Surface::Terrazzo,
    );
    batch.surface_box(
        Vec3::new(hx * 0.5, -0.02, 0.0),
        Vec3::new(wf * 0.5, 0.06, df),
        cedar_warm,
        Surface::LivingParquet,
    );

    // 2. Pavilion Stone & Cedar Walls (North & West full height; South & East cutaway-aware).
    batch.surface_box(
        Vec3::new(0.0, ceil_h * 0.5, -hz),
        Vec3::new(wf + wall_t, ceil_h, wall_t),
        granite_dark,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        Vec3::new(-hx, ceil_h * 0.5, 0.0),
        Vec3::new(wall_t, ceil_h, df),
        granite_dark,
        Surface::TowerDressedStone,
    );
    let cut_h = if archviz { ceil_h } else { 0.54 };
    batch.surface_box(
        Vec3::new(hx, cut_h * 0.5, 0.0),
        Vec3::new(wall_t, cut_h, df),
        limestone_warm,
        Surface::ResidentialLimestone,
    );
    batch.surface_box(
        Vec3::new(0.0, cut_h * 0.5, hz),
        Vec3::new(wf + wall_t, cut_h, wall_t),
        granite_dark,
        Surface::TowerDressedStone,
    );
    if !archviz {
        batch.surface_box(
            Vec3::new(hx, cut_h + 0.03, 0.0),
            Vec3::new(wall_t + 0.04, 0.06, df + 0.04),
            poche_cap,
            Surface::Slate,
        );
        batch.surface_box(
            Vec3::new(0.0, cut_h + 0.03, hz),
            Vec3::new(wf + wall_t + 0.04, 0.06, wall_t + 0.04),
            poche_cap,
            Surface::Slate,
        );
    } else {
        batch.surface_box(
            Vec3::new(0.0, ceil_h + 0.12, 0.0),
            Vec3::new(wf + 0.4, 0.24, df + 0.4),
            cedar_dark,
            Surface::Oak,
        );
        for bx in [-3.6_f32, 0.0, 3.6] {
            batch.surface_box(
                Vec3::new(bx, ceil_h - 0.16, 0.0),
                Vec3::new(0.24, 0.28, df - 0.4),
                cedar_dark,
                Surface::Oak,
            );
        }
    }

    // 3. NORTH-WEST LIBERATED VICEROY SPICE VAULT (9 Glowing Extreme-Biome Specimens behind Brass Bars!)
    batch.surface_box(
        Vec3::new(-3.05, 1.55, -3.95),
        Vec3::new(4.3, 3.05, 0.55),
        basalt_volc,
        Surface::TowerDressedStone,
    );
    // 3 illuminated brass-lined vault tiers holding the 9 extreme-biome terroir jars!
    let specimen_colors = [
        color([0.92, 0.88, 0.78], 1.0), // Village heirloom rice
        color([0.24, 0.16, 0.14], 1.0), // Desert black truffle
        color([0.36, 0.12, 0.10], 1.0), // Swamp lotus black vinegar
        glacier_cyan,                   // Glacier pink melt-lotus salt
        color([0.34, 0.20, 0.12], 1.0), // Tropic wild cacao & vanilla
        color([0.88, 0.20, 0.12], 1.0), // Volcanic caldera crimson ember pepper
        biolum_kelp,                    // Abyssal bioluminescent kelp dashi
        color([0.82, 0.90, 0.84], 1.0), // Mountain monastery 100-yr snow-tea
        color([0.94, 0.68, 0.16], 1.0), // Viceroy 300-yr imperial soy & gold saffron mother!
    ];
    for row in 0..3 {
        let sy = 0.82 + row as f32 * 0.64;
        batch.surface_box(
            Vec3::new(-3.05, sy, -3.65),
            Vec3::new(3.9, 0.06, 0.36),
            brass_gold,
            Surface::Sheet,
        );
        bulbs.box_at(
            Vec3::new(-3.05, sy + 0.06, -3.76),
            Vec3::new(3.7, 0.05, 0.04),
            vault_gold,
        );
        for col in 0..3 {
            let sx = -4.25 + col as f32 * 1.20;
            let tone = specimen_colors[row * 3 + col];
            batch.surface_box(
                Vec3::new(sx, sy + 0.22, -3.56),
                Vec3::new(0.24, 0.36, 0.24),
                tone,
                Surface::FacadeGlass,
            );
            batch.surface_box(
                Vec3::new(sx, sy + 0.43, -3.56),
                Vec3::new(0.16, 0.06, 0.16),
                brass_gold,
                Surface::Sheet,
            );
        }
    }
    // Gilded brass vault bars flanking the swung-open security grille!
    for bx in [-4.95_f32, -4.60, -1.50, -1.15] {
        batch.surface_box(
            Vec3::new(bx, 1.55, -3.32),
            Vec3::new(0.06, 2.75, 0.06),
            brass_gold,
            Surface::Sheet,
        );
    }
    batch.add_sign(DiegeticSign::new(
        Vec3::new(-3.05, 3.12, -3.62),
        Quat::IDENTITY,
        4.2,
        0.58,
        SignStyle::IlluminatedCellar,
        [
            "VICEROY SPICE VAULT - 9 EXTREME BIOMES",
            "GLACIER SALT | VOLCANIC PEPPER | ABYSSAL KELP | 300Y SAFFRON",
        ],
    ));

    // 4. NORTH-EAST LEGENDARY COOKWARE RELIC SHRINE (Glacier Cleaver, Bamboo Pagoda, Obsidian Mortar!)
    batch.surface_box(
        Vec3::new(2.85, 0.48, -3.62),
        Vec3::new(4.1, 0.96, 1.02),
        cedar_dark,
        Surface::Oak,
    );
    batch.surface_box(
        Vec3::new(2.85, 1.00, -3.62),
        Vec3::new(4.22, 0.08, 1.12),
        limestone_warm,
        Surface::ResidentialLimestone,
    );
    // Stacked 3-tier Monastery Bamboo Steam Pagoda (`x = 1.45`)!
    for tier in 0..3 {
        batch.surface_box(
            Vec3::new(1.45, 1.16 + tier as f32 * 0.20, -3.58),
            Vec3::new(0.56 - tier as f32 * 0.04, 0.18, 0.56 - tier as f32 * 0.04),
            cedar_warm,
            Surface::Oak,
        );
    }
    // Glacier-Quenched Folded Steel Cleaver Rack (`x = 2.85`)!
    batch.surface_box(
        Vec3::new(2.85, 1.24, -3.58),
        Vec3::new(0.95, 0.08, 0.16),
        cedar_dark,
        Surface::Oak,
    );
    for kx in [2.55_f32, 2.85, 3.15] {
        batch.surface_box(
            Vec3::new(kx, 1.44, -3.56),
            Vec3::new(0.18, 0.34, 0.04),
            steel_glacier,
            Surface::Sheet,
        );
    }
    // Caldera Obsidian Spice Mortar & Jade Pestle (`x = 4.15`)!
    batch.surface_box(
        Vec3::new(4.15, 1.18, -3.58),
        Vec3::new(0.34, 0.28, 0.34),
        basalt_volc,
        Surface::Slate,
    );
    batch.surface_oriented_box(
        Vec3::new(4.20, 1.38, -3.58),
        Vec3::new(0.08, 0.36, 0.08),
        Quat::from_rotation_z(-0.45),
        biolum_kelp,
        Surface::Terrazzo,
    );
    batch.add_sign(DiegeticSign::new(
        Vec3::new(2.85, 2.55, -4.30),
        Quat::IDENTITY,
        4.0,
        0.78,
        SignStyle::BrushedBrass,
        [
            "THE EIGHTH HEARTH - LEGENDARY COOKWARE",
            "METEORIC WOK | GLACIER CLEAVER | COPPER STILL | STEAM PAGODA",
        ],
    ));

    // 5. CENTRAL VOLCANIC-BASALT EIGHTH HEARTH, METEORIC STAR-IRON WOK & COPPER CONSOMME STILL!
    batch.surface_box(
        Vec3::new(-0.35, 0.46, -0.55),
        Vec3::new(3.8, 0.92, 1.55),
        basalt_volc,
        Surface::TowerDressedStone,
    );
    // Glowing volcanic ember firebed beneath the Meteoric Star-Iron Wok!
    bulbs.box_at(
        Vec3::new(-1.05, 0.96, -0.55),
        Vec3::new(0.92, 0.08, 0.92),
        hearth_fire,
    );
    // Meteoric Star-Iron Wok (flared dark rim cradling radiant golden broth!)
    batch.surface_box(
        Vec3::new(-1.05, 1.09, -0.55),
        Vec3::new(0.86, 0.16, 0.86),
        color([0.16, 0.18, 0.22], 1.0),
        Surface::Sheet,
    );
    bulbs.box_at(
        Vec3::new(-1.05, 1.19, -0.55),
        Vec3::new(0.62, 0.04, 0.62),
        vault_gold,
    );
    // Hand-Tinned Copper Consomme Alembic Still (`x = +0.55`)!
    batch.surface_box(
        Vec3::new(0.55, 1.24, -0.55),
        Vec3::new(0.68, 0.62, 0.68),
        copper_still,
        Surface::Sheet,
    );
    batch.surface_box(
        Vec3::new(0.55, 1.68, -0.55),
        Vec3::new(0.32, 0.32, 0.32),
        copper_still,
        Surface::Sheet,
    );
    batch.surface_oriented_box(
        Vec3::new(0.98, 1.58, -0.55),
        Vec3::new(0.74, 0.08, 0.08),
        Quat::from_rotation_z(-0.55),
        copper_still,
        Surface::Sheet,
    );

    // 6. SOUTH-WEST MARTIAL-CULINARY BALANCE SAND RING (Shishen Mountain Monastery Dojo!)
    batch.surface_box(
        Vec3::new(-3.25, 0.05, 2.05),
        Vec3::new(3.2, 0.08, 2.8),
        granite_dark,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        Vec3::new(-3.25, 0.09, 2.05),
        Vec3::new(2.8, 0.06, 2.4),
        sand_dojo,
        Surface::UpperLimewash,
    );
    // Weighted bronze training cauldrons & bonsai sanctuary!
    for tx in [-4.05_f32, -2.45] {
        batch.surface_box(
            Vec3::new(tx, 0.34, 2.05),
            Vec3::new(0.38, 0.42, 0.38),
            brass_gold,
            Surface::Sheet,
        );
    }
    add_glb(
        &mut batch,
        "kits/models/houseplant-bonsai.glb",
        Vec3::new(-4.85, 0.04, 3.25),
        0.3,
        1.1,
    );
    add_glb(
        &mut batch,
        "kits/models/houseplant-evergreen.glb",
        Vec3::new(-4.95, 0.04, -0.35),
        0.1,
        1.15,
    );

    // 7. SOUTH-EAST BELOVED HEARTH TASTING TABLE (The Taste of Things & Discipleship Legacy!)
    add_glb(
        &mut batch,
        "kits/models/home-activity-rug-madder-kilim.glb",
        Vec3::new(2.45, 0.03, 1.95),
        0.0,
        1.45,
    );
    add_glb(
        &mut batch,
        "kits/models/home-activity-trestle-table.glb",
        Vec3::new(2.45, 0.02, 1.95),
        0.0,
        1.0,
    );
    for &(cx, cz, yaw) in &[
        (2.05_f32, 1.15_f32, 0.0_f32),
        (2.85, 1.15, 0.0),
        (2.05, 2.75, PI),
        (2.85, 2.75, PI),
    ] {
        add_glb(
            &mut batch,
            "kits/models/home-activity-dining-chair.glb",
            Vec3::new(cx, 0.02, cz),
            yaw,
            0.96,
        );
    }
    // Radiant golden bowls of "Sorrowful Rice & 300-Year Saffron Consomme" + carafe on feast table!
    for bx in [2.10_f32, 2.80] {
        batch.surface_box(
            Vec3::new(bx, 0.80, 1.95),
            Vec3::new(0.26, 0.09, 0.26),
            limestone_warm,
            Surface::Terrazzo,
        );
        bulbs.box_at(
            Vec3::new(bx, 0.86, 1.95),
            Vec3::new(0.16, 0.03, 0.16),
            vault_gold,
        );
    }
    add_glb(
        &mut batch,
        "kits/models/service-carafe.glb",
        Vec3::new(2.45, 0.78, 1.95),
        0.2,
        1.0,
    );
    add_glb(
        &mut batch,
        "kits/models/home-activity-bookcase.glb",
        Vec3::new(5.15, 0.02, -0.65),
        -FRAC_PI_2,
        1.08,
    );
    // West-wall Bergson & Spinoza philosophical culinary archive chalkboard (+X)!
    batch.add_sign(DiegeticSign::new(
        Vec3::new(-5.60, 2.25, 1.25),
        Quat::from_rotation_y(FRAC_PI_2),
        2.7,
        0.96,
        SignStyle::Chalkboard,
        [
            "BERGSON MEMORY CONE & SPINOZA CONATUS",
            "VILLAGE RICE + GLACIER + VOLCANO + VICEROY VAULT",
            "JOYFUL ACTIVE PASSION DEFEATS ENVY - LEGACY OF TRUTH",
        ],
    ));

    // Warm golden sanctuary chiaroscuro emphasizing Volcanic Hearth, Vault & Tasting Table (`v42`).
    lights.push((Vec3::new(-0.35, 2.65, -0.55), 580_000.0, [1.0, 0.81, 0.54]));
    lights.push((Vec3::new(-3.05, 2.70, -2.65), 540_000.0, [1.0, 0.85, 0.58]));
    lights.push((Vec3::new(2.85, 2.75, -2.55), 490_000.0, [1.0, 0.89, 0.70]));
    lights.push((Vec3::new(2.45, 2.85, 2.00), 480_000.0, [1.0, 0.87, 0.66]));

    (batch, bulbs, lights)
}

/// `v34` Dedicated Cinema Character Upgrade & Facade Weathering Showcase Stage (`--visit character-cast`).
/// Frames all 4 distinct 23–27-joint HM08 archetypes side-by-side (`1.64 m`–`1.86 m`) in front of
/// a weathered `2K` Parisian limestone colonnade wall & wet `2K` flagstone courtyard with 3-point
/// cinema portrait lighting (warm key + soft neutral fill + cool rim catchlight).
fn build_character_cast_scene(archviz: bool) -> (Batch, Batch, Vec<(Vec3, f32, [f32; 3])>) {
    let mut batch = Batch::default();
    let mut bulbs = Batch::default();
    let mut lights = Vec::new();

    let stone_base = color([0.52, 0.50, 0.46], 1.0);
    let stone_trim = color([0.82, 0.78, 0.71], 1.0);
    let iron_dark = color([0.14, 0.15, 0.17], 1.0);
    let brass_warm = color([0.84, 0.67, 0.28], 1.0);
    let warm_globe = color([1.0, 0.86, 0.54], 1.0);

    // Structural stone plinth & base courtyard floor
    batch.surface_box(
        Vec3::new(0.0, -0.20, 0.4),
        Vec3::new(16.0, 0.48, 12.0),
        stone_base,
        Surface::TowerDressedStone,
    );
    // Low granite stone plinth base trim & carved stringcourse molding on backdrop wall
    batch.surface_box(
        Vec3::new(0.0, 3.88, -1.66),
        Vec3::new(14.4, 0.28, 0.52),
        stone_trim,
        Surface::TowerDressedStone,
    );
    // Twin cast-iron Réverbère sconces flanking the portrait gallery stage
    for &lx in &[-3.85_f32, 3.85] {
        batch.surface_box(
            Vec3::new(lx, 1.55, -1.55),
            Vec3::new(0.11, 2.90, 0.11),
            iron_dark,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(lx, 2.88, -1.32),
            Vec3::new(0.10, 0.08, 0.48),
            brass_warm,
            Surface::Sheet,
        );
        bulbs.box_at(
            Vec3::new(lx, 3.06, -1.16),
            Vec3::new(0.24, 0.28, 0.24),
            warm_globe,
        );
    }
    // Engraved gallery brass header plaque (`z = -1.45`: 6 cm proud of the pilasters at `z = -1.51` -> ZERO letter clipping!)
    if archviz {
        batch.add_sign(DiegeticSign::new(
            Vec3::new(0.0, 3.36, -1.45),
            Quat::IDENTITY,
            6.2,
            0.52,
            SignStyle::BrushedBrass,
            ["PASSAGE DES TILLEULS", "COUR DES ATELIERS"],
        ));
    }

    // Bring the fill nearer the eye line. Keep the cooler edge light behind the hair.
    lights.push((Vec3::new(-2.65, 3.05, 3.50), 390_000.0, [1.0, 0.93, 0.84]));
    lights.push((Vec3::new(3.35, 2.00, 3.15), 135_000.0, [0.91, 0.96, 1.0]));
    lights.push((Vec3::new(0.0, 4.15, -0.85), 105_000.0, [0.84, 0.92, 1.0]));

    (batch, bulbs, lights)
}

#[allow(clippy::too_many_arguments)]
fn spawn_character_cast_extras(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    wet_mats: Option<&mut Assets<super::surfaces::PatchyWetnessMaterial>>,
    weath_mats: Option<&mut Assets<super::surfaces::FacadeWeatheringMaterial>>,
    anim_graphs: Option<&mut Assets<AnimationGraph>>,
    base_world_y: f32,
    root: Entity,
) {
    // 1. Wet `2K` Parisian Flagstone Courtyard Floor (`y = 0.128 m`) with subtle reflection puddles
    if let Some(w_mats) = wet_mats {
        let floor_mat = super::alpine_sanctuary::load_patchy_wet_pbr_material(
            asset_server,
            w_mats,
            "cinema-parisian-flagstone",
            Color::srgb(0.84, 0.82, 0.78),
            0.76,
            0.60,
            0.42,
            Vec3::new(0.95, 0.72, 0.42),
            0.16,
        );
        commands.spawn((
            Name::new("CharacterCastWetFlagstone2K"),
            Mesh3d(meshes.add(super::alpine_sanctuary::build_tiled_ground_mesh(
                Vec3::new(0.0, 0.128, 1.2),
                14.5,
                8.5,
                2.2,
            ))),
            MeshMaterial3d(floor_mat),
            Transform::IDENTITY,
            ChildOf(root),
        ));
    }

    // 2. Anti-Immaculate Weathered `2K` Lutetian Limestone Backdrop Wall + Recessed Pilasters
    //    demonstrating sidewalk splashback dirt-skirt (`y = 0.13..1.45 m`) & vertical rain runoff streaks!
    let wall_mesh = meshes.add(super::alpine_sanctuary::build_tiled_box_mesh(
        Vec3::new(14.2, 5.4, 0.75),
        2.8,
    ));
    let pilaster_mesh = meshes.add(super::alpine_sanctuary::build_tiled_box_mesh(
        Vec3::new(0.62, 5.2, 0.34),
        2.2,
    ));
    if let Some(f_mats) = weath_mats {
        let wall_mat = super::alpine_sanctuary::load_weathered_facade_pbr_material(
            asset_server,
            f_mats,
            "cinema-haussmann-limestone",
            Color::srgb(0.94, 0.90, 0.83),
            false,
            base_world_y + 0.13,
            1.25,
            0.64,
            0.68,
            0.58,
            Vec3::new(0.42, 0.41, 0.40),
            4.8,
            Vec3::new(0.90, 0.84, 0.74),
            0.35,
            0.16,
        );
        commands.spawn((
            Name::new("CharacterCastWeatheredBackdrop2K"),
            Mesh3d(wall_mesh),
            MeshMaterial3d(wall_mat.clone()),
            Transform::from_xyz(0.0, 2.75, -2.05),
            ChildOf(root),
        ));
        for (pi, &px) in [-4.5_f32, -1.5, 1.5, 4.5].iter().enumerate() {
            commands.spawn((
                Name::new(format!("CharacterCastPilaster_{}", pi + 1)),
                Mesh3d(pilaster_mesh.clone()),
                MeshMaterial3d(wall_mat.clone()),
                Transform::from_xyz(px, 2.65, -1.68),
                ChildOf(root),
            ));
        }
    } else {
        let fallback_mat = super::alpine_sanctuary::load_tiled_pbr_material(
            asset_server,
            materials,
            "cinema-haussmann-limestone",
            Color::srgb(0.94, 0.90, 0.83),
            false,
        );
        commands.spawn((
            Name::new("CharacterCastWeatheredBackdrop2K"),
            Mesh3d(wall_mesh),
            MeshMaterial3d(fallback_mat),
            Transform::from_xyz(0.0, 2.75, -2.05),
            ChildOf(root),
        ));
    }

    // 3. `v35` Sim-Engine-Driven 4-Archetype Cycles-Baked Character Lineup (`SiteCastSim`, `0.000 m` boot grounding!)
    let _ = anim_graphs;
    commands
        .entity(root)
        .insert(crate::character_cast::SiteCastRoot {
            site: sandbox_world::site_cast_sim::SiteCastSite::CharacterCast,
        });
}

/// `v43` Epic Fab Benchmark `2K` BC7/BC5 PBR Surface & Architectural Weathering Sweep across
/// `BearKitchen`, `LegendSanctuary`, `BurgerFrontier`, and `ViceroyVault` (`M1 = 0`, zero Z-fighting).
#[allow(clippy::too_many_arguments)]
fn spawn_v43_2k_interior_surfaces(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    weath_mats: Option<&mut Assets<super::surfaces::FacadeWeatheringMaterial>>,
    base_world_y: f32,
    root: Entity,
    preset: ProcInteriorPreset,
) {
    use super::alpine_sanctuary::{
        build_tiled_box_mesh, build_tiled_ground_mesh, load_tiled_pbr_material,
        load_weathered_facade_pbr_material,
    };

    match preset {
        ProcInteriorPreset::BearKitchen => {
            // 2K Speckled Terrazzo Quarry Floor (`y = 0.014`, 4 mm proud of base slab -> 0 Z-fighting!)
            let quarry = load_tiled_pbr_material(
                asset_server,
                materials,
                "terrazzo_tiles",
                Color::srgb(0.76, 0.78, 0.80),
                false,
            );
            commands.spawn((
                Name::new("BearKitchenQuarryFloor2K"),
                Mesh3d(meshes.add(build_tiled_ground_mesh(
                    Vec3::new(0.0, 0.014, 0.0),
                    10.9,
                    8.3,
                    1.35,
                ))),
                MeshMaterial3d(quarry),
                Transform::IDENTITY,
                ChildOf(root),
            ));

            // 2K Brushed Commercial Stainless Steel Hood + Island Aprons (`cinema-industrial-steel`)
            let steel = load_tiled_pbr_material(
                asset_server,
                materials,
                "cinema-industrial-steel",
                Color::srgb(0.86, 0.89, 0.92),
                false,
            );
            for (lbl, pos, sz, tile) in [
                (
                    "BearHoodSteel2K",
                    Vec3::new(-0.8, 2.75, -2.865),
                    Vec3::new(5.76, 0.70, 0.03),
                    1.4,
                ),
                (
                    "BearIslandSouth2K",
                    Vec3::new(-0.6, 0.46, 0.305),
                    Vec3::new(5.58, 0.90, 0.03),
                    1.3,
                ),
                (
                    "BearIslandNorth2K",
                    Vec3::new(-0.6, 0.46, -1.205),
                    Vec3::new(5.58, 0.90, 0.03),
                    1.3,
                ),
                (
                    "BearRangeFront2K",
                    Vec3::new(-0.8, 0.45, -3.015),
                    Vec3::new(5.58, 0.88, 0.03),
                    1.3,
                ),
            ] {
                commands.spawn((
                    Name::new(lbl),
                    Mesh3d(meshes.add(build_tiled_box_mesh(sz, tile))),
                    MeshMaterial3d(steel.clone()),
                    Transform::from_translation(pos),
                    ChildOf(root),
                ));
            }

            // 2K Weathered Chicago Red Brick West Wall (`red_brick_03` with grease/splashback patina!)
            let brick_mesh = meshes.add(build_tiled_box_mesh(Vec3::new(0.04, 3.60, 8.26), 1.65));
            if let Some(f_mats) = weath_mats {
                let brick_mat = load_weathered_facade_pbr_material(
                    asset_server,
                    f_mats,
                    "red_brick_03",
                    Color::srgb(0.92, 0.76, 0.68),
                    false,
                    base_world_y + 0.02,
                    0.95,
                    0.56,
                    0.52,
                    0.46,
                    Vec3::new(0.32, 0.24, 0.20),
                    3.6,
                    Vec3::new(0.86, 0.74, 0.64),
                    0.26,
                    0.12,
                );
                commands.spawn((
                    Name::new("BearChicagoBrickWest2K"),
                    Mesh3d(brick_mesh.clone()),
                    MeshMaterial3d(brick_mat.clone()),
                    Transform::from_xyz(-5.435, 1.81, 0.0),
                    ChildOf(root),
                ));
                commands.spawn((
                    Name::new("BearChicagoBrickEast2K"),
                    Mesh3d(brick_mesh),
                    MeshMaterial3d(brick_mat),
                    Transform::from_xyz(5.435, 1.81, 0.0),
                    ChildOf(root),
                ));
            } else {
                let fallback = load_tiled_pbr_material(
                    asset_server,
                    materials,
                    "red_brick_03",
                    Color::srgb(0.92, 0.76, 0.68),
                    false,
                );
                commands.spawn((
                    Name::new("BearChicagoBrickWest2K"),
                    Mesh3d(brick_mesh.clone()),
                    MeshMaterial3d(fallback.clone()),
                    Transform::from_xyz(-5.435, 1.81, 0.0),
                    ChildOf(root),
                ));
                commands.spawn((
                    Name::new("BearChicagoBrickEast2K"),
                    Mesh3d(brick_mesh),
                    MeshMaterial3d(fallback),
                    Transform::from_xyz(5.435, 1.81, 0.0),
                    ChildOf(root),
                ));
            }
        }

        ProcInteriorPreset::LegendSanctuary => {
            // 2K Hand-Cut Flagstone Hearth Floor (West) + 2K Warm Wood Floor (East Tasting Bay)
            let stone_fl = load_tiled_pbr_material(
                asset_server,
                materials,
                "cinema-parisian-flagstone",
                Color::srgb(0.64, 0.65, 0.68),
                false,
            );
            let wood_fl = load_tiled_pbr_material(
                asset_server,
                materials,
                "wood_floor",
                Color::srgb(0.84, 0.70, 0.54),
                false,
            );
            commands.spawn((
                Name::new("LegendSanctuaryFlagstone2K"),
                Mesh3d(meshes.add(build_tiled_ground_mesh(
                    Vec3::new(-2.85, 0.014, 0.0),
                    5.65,
                    8.65,
                    1.65,
                ))),
                MeshMaterial3d(stone_fl),
                Transform::IDENTITY,
                ChildOf(root),
            ));
            commands.spawn((
                Name::new("LegendSanctuaryWoodFloor2K"),
                Mesh3d(meshes.add(build_tiled_ground_mesh(
                    Vec3::new(2.85, 0.014, 0.0),
                    5.65,
                    8.65,
                    1.45,
                ))),
                MeshMaterial3d(wood_fl),
                Transform::IDENTITY,
                ChildOf(root),
            ));

            // 2K Dark Forged Basalt-Iron Hearth Apron (`cinema-industrial-steel`)
            let hearth_iron = load_tiled_pbr_material(
                asset_server,
                materials,
                "cinema-industrial-steel",
                Color::srgb(0.30, 0.31, 0.34),
                false,
            );
            for (lbl, pos, sz) in [
                (
                    "LegendHearthSouth2K",
                    Vec3::new(-0.35, 0.46, 0.24),
                    Vec3::new(3.78, 0.90, 0.03),
                ),
                (
                    "LegendHearthNorth2K",
                    Vec3::new(-0.35, 0.46, -1.34),
                    Vec3::new(3.78, 0.90, 0.03),
                ),
            ] {
                commands.spawn((
                    Name::new(lbl),
                    Mesh3d(meshes.add(build_tiled_box_mesh(sz, 1.2))),
                    MeshMaterial3d(hearth_iron.clone()),
                    Transform::from_translation(pos),
                    ChildOf(root),
                ));
            }

            // 2K Weathered Haussmann Limestone North Shrine Backdrop
            let wall_mesh = meshes.add(build_tiled_box_mesh(Vec3::new(11.2, 3.88, 0.04), 2.1));
            if let Some(f_mats) = weath_mats {
                let wall_mat = load_weathered_facade_pbr_material(
                    asset_server,
                    f_mats,
                    "cinema-haussmann-limestone",
                    Color::srgb(0.84, 0.80, 0.74),
                    false,
                    base_world_y + 0.02,
                    1.15,
                    0.54,
                    0.58,
                    0.46,
                    Vec3::new(0.34, 0.32, 0.30),
                    3.9,
                    Vec3::new(0.84, 0.78, 0.70),
                    0.30,
                    0.14,
                );
                commands.spawn((
                    Name::new("LegendNorthLimestone2K"),
                    Mesh3d(wall_mesh),
                    MeshMaterial3d(wall_mat),
                    Transform::from_xyz(0.0, 1.95, -4.335),
                    ChildOf(root),
                ));
            }
        }

        ProcInteriorPreset::BurgerFrontier => {
            // 2K Warm Bistro Wood Floor + Behind-Grill Terrazzo Quarry
            let wood_fl = load_tiled_pbr_material(
                asset_server,
                materials,
                "wood_floor",
                Color::srgb(0.76, 0.60, 0.44),
                false,
            );
            let quarry = load_tiled_pbr_material(
                asset_server,
                materials,
                "terrazzo_tiles",
                Color::srgb(0.62, 0.64, 0.66),
                false,
            );
            commands.spawn((
                Name::new("BurgerFrontierWoodFloor2K"),
                Mesh3d(meshes.add(build_tiled_ground_mesh(
                    Vec3::new(0.0, 0.014, 0.90),
                    10.9,
                    6.55,
                    1.45,
                ))),
                MeshMaterial3d(wood_fl),
                Transform::IDENTITY,
                ChildOf(root),
            ));
            commands.spawn((
                Name::new("BurgerFrontierQuarry2K"),
                Mesh3d(meshes.add(build_tiled_ground_mesh(
                    Vec3::new(0.0, 0.014, -3.35),
                    10.9,
                    1.75,
                    1.25,
                ))),
                MeshMaterial3d(quarry),
                Transform::IDENTITY,
                ChildOf(root),
            ));

            // 2K Weathered Red Brick North & East Bistro Backdrop (`red_brick_03`)
            let north_mesh = meshes.add(build_tiled_box_mesh(Vec3::new(10.9, 3.60, 0.04), 1.65));
            let east_mesh = meshes.add(build_tiled_box_mesh(Vec3::new(0.04, 3.60, 8.26), 1.65));
            if let Some(f_mats) = weath_mats {
                let brick_mat = load_weathered_facade_pbr_material(
                    asset_server,
                    f_mats,
                    "red_brick_03",
                    Color::srgb(0.88, 0.68, 0.58),
                    false,
                    base_world_y + 0.02,
                    0.95,
                    0.54,
                    0.50,
                    0.44,
                    Vec3::new(0.30, 0.22, 0.18),
                    3.6,
                    Vec3::new(0.82, 0.68, 0.58),
                    0.26,
                    0.12,
                );
                commands.spawn((
                    Name::new("BurgerBrickNorth2K"),
                    Mesh3d(north_mesh),
                    MeshMaterial3d(brick_mat.clone()),
                    Transform::from_xyz(0.0, 1.81, -4.14),
                    ChildOf(root),
                ));
                commands.spawn((
                    Name::new("BurgerBrickEast2K"),
                    Mesh3d(east_mesh),
                    MeshMaterial3d(brick_mat),
                    Transform::from_xyz(5.435, 1.81, 0.0),
                    ChildOf(root),
                ));
            }
        }

        ProcInteriorPreset::ViceroyVault => {
            // 2K Weathered Imperial Limestone Treasury Backdrop (North & West — unobstructed golden vault grille!)
            if let Some(f_mats) = weath_mats {
                let wall_mat = load_weathered_facade_pbr_material(
                    asset_server,
                    f_mats,
                    "cinema-haussmann-limestone",
                    Color::srgb(0.84, 0.76, 0.62),
                    false,
                    base_world_y + 0.02,
                    1.20,
                    0.56,
                    0.58,
                    0.46,
                    Vec3::new(0.32, 0.28, 0.24),
                    4.0,
                    Vec3::new(0.84, 0.76, 0.64),
                    0.30,
                    0.14,
                );
                commands.spawn((
                    Name::new("ViceroyNorthLimestone2K"),
                    Mesh3d(meshes.add(build_tiled_box_mesh(Vec3::new(11.4, 3.98, 0.04), 2.0))),
                    MeshMaterial3d(wall_mat.clone()),
                    Transform::from_xyz(0.0, 2.00, -4.32),
                    ChildOf(root),
                ));
                commands.spawn((
                    Name::new("ViceroyWestLimestone2K"),
                    Mesh3d(meshes.add(build_tiled_box_mesh(Vec3::new(0.04, 3.98, 8.65), 2.0))),
                    MeshMaterial3d(wall_mat),
                    Transform::from_xyz(-5.80, 2.00, 0.0),
                    ChildOf(root),
                ));
            }
        }

        ProcInteriorPreset::GlacierCellar => {
            // `v44` 2K Frost-Tinted Parisian Flagstone Vault Floor + Weathered Sub-Zero Cavern Masonry
            let frost_fl = load_tiled_pbr_material(
                asset_server,
                materials,
                "cinema-parisian-flagstone",
                Color::srgb(0.68, 0.78, 0.86),
                false,
            );
            commands.spawn((
                Name::new("GlacierCellarFlagstone2K"),
                Mesh3d(meshes.add(build_tiled_ground_mesh(
                    Vec3::new(0.0, 0.014, 0.0),
                    11.4,
                    8.5,
                    1.75,
                ))),
                MeshMaterial3d(frost_fl),
                Transform::IDENTITY,
                ChildOf(root),
            ));
            if let Some(f_mats) = weath_mats {
                let ice_wall = load_weathered_facade_pbr_material(
                    asset_server,
                    f_mats,
                    "cinema-nuclear-concrete",
                    Color::srgb(0.64, 0.76, 0.86),
                    false,
                    base_world_y + 0.02,
                    1.15,
                    0.54,
                    0.60,
                    0.46,
                    Vec3::new(0.24, 0.34, 0.44),
                    3.9,
                    Vec3::new(0.72, 0.84, 0.94),
                    0.28,
                    0.14,
                );
                commands.spawn((
                    Name::new("GlacierNorthCavern2K"),
                    Mesh3d(meshes.add(build_tiled_box_mesh(Vec3::new(11.4, 3.85, 0.04), 2.1))),
                    MeshMaterial3d(ice_wall.clone()),
                    Transform::from_xyz(0.0, 1.94, -4.31),
                    ChildOf(root),
                ));
                commands.spawn((
                    Name::new("GlacierWestCavern2K"),
                    Mesh3d(meshes.add(build_tiled_box_mesh(Vec3::new(0.04, 3.85, 8.6), 2.1))),
                    MeshMaterial3d(ice_wall),
                    Transform::from_xyz(-5.80, 1.94, 0.0),
                    ChildOf(root),
                ));
            }
        }

        ProcInteriorPreset::BasaltHearth => {
            // `v44` 2K Dark Volcanic Basalt Flagstone Floor + Weathered Caldera Masonry + Copper-Steel Hood
            let basalt_fl = load_tiled_pbr_material(
                asset_server,
                materials,
                "cinema-parisian-flagstone",
                Color::srgb(0.40, 0.39, 0.42),
                false,
            );
            commands.spawn((
                Name::new("BasaltHearthFlagstone2K"),
                Mesh3d(meshes.add(build_tiled_ground_mesh(
                    Vec3::new(0.0, 0.014, 0.0),
                    11.4,
                    8.5,
                    1.65,
                ))),
                MeshMaterial3d(basalt_fl),
                Transform::IDENTITY,
                ChildOf(root),
            ));
            let copper_steel = load_tiled_pbr_material(
                asset_server,
                materials,
                "cinema-industrial-steel",
                Color::srgb(0.84, 0.50, 0.28),
                false,
            );
            commands.spawn((
                Name::new("BasaltCopperHood2K"),
                Mesh3d(meshes.add(build_tiled_box_mesh(Vec3::new(2.44, 0.28, 2.44), 1.2))),
                MeshMaterial3d(copper_steel),
                Transform::from_xyz(-0.35, 2.68, -0.40),
                ChildOf(root),
            ));
            if let Some(f_mats) = weath_mats {
                let basalt_wall = load_weathered_facade_pbr_material(
                    asset_server,
                    f_mats,
                    "cinema-haussmann-limestone",
                    Color::srgb(0.38, 0.36, 0.38),
                    false,
                    base_world_y + 0.02,
                    1.20,
                    0.62,
                    0.62,
                    0.50,
                    Vec3::new(0.16, 0.14, 0.14),
                    3.9,
                    Vec3::new(0.46, 0.42, 0.40),
                    0.34,
                    0.16,
                );
                commands.spawn((
                    Name::new("BasaltNorthWall2K"),
                    Mesh3d(meshes.add(build_tiled_box_mesh(Vec3::new(11.4, 3.85, 0.04), 1.9))),
                    MeshMaterial3d(basalt_wall.clone()),
                    Transform::from_xyz(0.0, 1.94, -4.31),
                    ChildOf(root),
                ));
                commands.spawn((
                    Name::new("BasaltWestWall2K"),
                    Mesh3d(meshes.add(build_tiled_box_mesh(Vec3::new(0.04, 3.85, 8.6), 1.9))),
                    MeshMaterial3d(basalt_wall),
                    Transform::from_xyz(-5.80, 1.94, 0.0),
                    ChildOf(root),
                ));
            }
        }

        ProcInteriorPreset::AtelierEmporium => {
            // `v44` 2K Herringbone Honey-Oak Gallery Floor + Weathered Parisian Limestone Upper Walls
            let oak_fl = load_tiled_pbr_material(
                asset_server,
                materials,
                "wood_floor",
                Color::srgb(0.84, 0.68, 0.48),
                false,
            );
            commands.spawn((
                Name::new("AtelierWoodFloor2K"),
                Mesh3d(meshes.add(build_tiled_ground_mesh(
                    Vec3::new(0.0, 0.014, 0.0),
                    11.4,
                    8.5,
                    1.45,
                ))),
                MeshMaterial3d(oak_fl),
                Transform::IDENTITY,
                ChildOf(root),
            ));
            if let Some(f_mats) = weath_mats {
                let plaster_wall = load_weathered_facade_pbr_material(
                    asset_server,
                    f_mats,
                    "cinema-haussmann-limestone",
                    Color::srgb(0.90, 0.86, 0.78),
                    false,
                    base_world_y + 0.02,
                    1.05,
                    0.46,
                    0.52,
                    0.40,
                    Vec3::new(0.40, 0.36, 0.32),
                    4.0,
                    Vec3::new(0.92, 0.88, 0.80),
                    0.24,
                    0.12,
                );
                commands.spawn((
                    Name::new("AtelierNorthLimestone2K"),
                    Mesh3d(meshes.add(build_tiled_box_mesh(Vec3::new(11.4, 3.92, 0.04), 2.1))),
                    MeshMaterial3d(plaster_wall.clone()),
                    Transform::from_xyz(0.0, 1.98, -4.31),
                    ChildOf(root),
                ));
                // Upper West wall starts cleanly above `y = 1.12` preserving the forest-green wainscot!
                commands.spawn((
                    Name::new("AtelierWestUpperLimestone2K"),
                    Mesh3d(meshes.add(build_tiled_box_mesh(Vec3::new(0.04, 2.86, 8.6), 2.1))),
                    MeshMaterial3d(plaster_wall),
                    Transform::from_xyz(-5.80, 2.55, 0.0),
                    ChildOf(root),
                ));
            }
        }

        _ => {}
    }
}
