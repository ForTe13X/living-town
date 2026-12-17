//! `v32` Full 1K PBR Photorealistic Alpine Nature & Programmable Digital Twin 3D Showcases:
//! 1. `--visit alpine-pilgrim` — *High-Altitude Stone Pilgrim Compound & Mountaineering Ordeal Ridge*
//!    (`3,680 m`: 1K PBR `alpine-granite-cliff` ridged-multifractal massif, continuous undulating
//!    `alpine-neve-snow` sastrugi foreground & ice couloir skirt, sculpted organic scree boulders,
//!    steep `44°` SIA-261 slate sanctuary, avalanche wedge, bell campanile, fixed climbing rope,
//!    5 live XPBD prayer flags, valley cloud-sea mist, chimney smoke & snow spindrift).
//! 2. `--visit glacial-lake` — *Sacred Alpine Glacial Tarn, Timber Sanctuary Pier & Mirror Peaks*
//!    (`1,850 m`: animated `PoolWater` Forel-Ule turquoise tarn, sculpted continuous moraine basin,
//!    1K PBR `alpine-granite-cliff` twin cathedral peaks & organic displaced littoral boulders,
//!    `18` 1K PBR `alpine-conifer-needles` jagged-whorl subalpine spruce & golden larch trees,
//!    cedar pier, gently bobbing handcrafted wooden rowboat, lakeside tea refuge & XPBD pennant).
//! 3. `--visit nuclear-twin` — *Report 47 Programmable Gen-III+ Twin Nuclear Digital Twin*
//!    (`2,200 MWe`: compiled live via `compile_nuclear_digital_twin()`, 1K PBR
//!    `weathered-formwork-concrete` smooth hyperboloid cooling towers & containment domes with
//!    tactile slip-formwork pour joints & tie-rod dimples, NRC tangential turbine hall, `N+2` EDG
//!    yard, `345 kV` GIS switchyard, river cooling canal & Carnot evaporative steam plumes).

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use worldgen::building_genome::GridGeneratorUnit;
use worldgen::digital_twin_compiler::{
    MaterialContextIngredient, PublicNuclearBlueprintSpec, SiteContextIngredient,
    compile_nuclear_digital_twin, cooling_tower_radius_at_z,
};

use super::ambient_vfx::{AmbientVfxKind, spawn_vfx_cluster};
use super::cloth_sim::{DynamicClothPatch, spawn_cloth_patch};
use super::signage::{DiegeticSign, SignStyle};
use super::surfaces::{
    FacadeWeatheringExt, FacadeWeatheringMaterial, FacadeWeatheringParams, PatchyWetnessExt,
    PatchyWetnessMaterial, PatchyWetnessParams,
};
use super::{Batch, ImportedFixture, Surface, color};
use crate::character_cast::SiteCastRoot;
use crate::scene_kit::fixture_catalog::grounded_prop_y;
use sandbox_world::physics_kinetics::{
    ArchimedeanBoatBody, AvbdCableChain, glacial_tarn_pier_boarding_load,
};
use sandbox_world::site_cast_sim::{SiteCastSite, SiteSimInputs, evaluate_site_cast};
use worldgen::physics_oracle::{SettlingPropInput, settle_slope_props};

/// Live Report 54 Phase 2 8-Pontoon Archimedean hydrostatic buoyancy component (`0.08 µs/frame`).
/// Replaces scripted `sin(t)` bobbing with real displacement, wave torque & hydrodynamic damping!
#[derive(Component, Clone, Debug)]
pub(crate) struct LakeBobbingProp {
    pub body: ArchimedeanBoatBody,
    pub base_yaw: f32,
    pub visual_y_offset: f32,
}

/// Live Report 54 Phase 2 SIGGRAPH 2025 AVBD dynamic catenary mooring rope linking the pier brass
/// cleat to the floating rowboat bow in real time!
#[derive(Component, Clone, Debug)]
pub(crate) struct AvbdMooringRope {
    pub chain: AvbdCableChain,
    pub boat_entity: Entity,
    pub segment_entities: Vec<Entity>,
}

pub(crate) fn animate_lake_bobbing(
    time: Res<Time>,
    mut boats: Query<(&mut LakeBobbingProp, &mut Transform), Without<AvbdMooringRope>>,
    mut ropes: Query<&mut AvbdMooringRope>,
    mut seg_transforms: Query<&mut Transform, (Without<LakeBobbingProp>, Without<AvbdMooringRope>)>,
) {
    let dt = time.delta_secs().clamp(1.0 / 240.0, 1.0 / 30.0);
    let t = time.elapsed_secs();
    // Couple live pier pilgrim proximity from `SiteCastSim` directly into `ArchimedeanBoatBody`
    // so the rowboat visibly settles & heels as Claire steps beside the mooring cleat!
    let pier_pilgrim_pos = evaluate_site_cast(
        SiteCastSite::GlacialLake,
        SiteSimInputs {
            hour_of_day: 14.2,
            sim_time_s: t,
            port_shock_active: false,
            konbini_imported_fill_01: 1.0,
            alpine_spo2_pct: 91.0,
            alpine_ams_score: 1,
        },
    )
    .into_iter()
    .find(|a| a.actor_id == "glacial_pier_pilgrim")
    .map(|a| a.local_pos);

    for (mut bob, mut tf) in &mut boats {
        bob.body.passenger_load =
            pier_pilgrim_pos.and_then(|p| glacial_tarn_pier_boarding_load(p, bob.body.anchor_xz));
        bob.body.step(dt, t);
        tf.translation = Vec3::new(
            bob.body.anchor_xz[0],
            bob.body.y + bob.visual_y_offset,
            bob.body.anchor_xz[1],
        );
        tf.rotation = Quat::from_rotation_y(bob.base_yaw)
            * Quat::from_rotation_z(bob.body.roll_rad)
            * Quat::from_rotation_x(bob.body.pitch_rad);
    }
    for mut rope in &mut ropes {
        let Ok((boat, _)) = boats.get(rope.boat_entity) else {
            continue;
        };
        let mut bow = boat.body.bow_mooring_world_pos();
        bow[1] += boat.visual_y_offset;
        rope.chain.step_avbd(dt, 10, Some(bow));
        for (i, &seg_ent) in rope.segment_entities.iter().enumerate() {
            let Ok(mut seg_tf) = seg_transforms.get_mut(seg_ent) else {
                continue;
            };
            let a = Vec3::from_array(rope.chain.positions[i]);
            let b = Vec3::from_array(rope.chain.positions[i + 1]);
            let diff = b - a;
            let len = diff.length().max(0.01);
            seg_tf.translation = (a + b) * 0.5;
            seg_tf.rotation = Quat::from_rotation_arc(Vec3::X, diff / len);
            seg_tf.scale = Vec3::new(len + 0.012, 1.0, 1.0);
        }
    }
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

fn add_prop_glb(batch: &mut Batch, path: &'static str, pos: Vec3, yaw: f32, scale: f32) {
    batch.imported_fittings.push(ImportedFixture {
        path,
        pose: Transform::from_translation(pos)
            .with_rotation(Quat::from_rotation_y(yaw))
            .with_scale(Vec3::splat(scale)),
    });
}

/// Load a full repeating `1K`/`2K` BC7/BC5 PBR material triplet (`Diffuse + nor_gl + arm`)
/// with `16×` anisotropic filtering so steep mountain cliffs, conifer boughs, snow slopes,
/// Haussmann masonry, turbine steel, and curved nuclear shells preserve crisp micro-texture.
pub(crate) fn load_tiled_pbr_material(
    asset_server: &AssetServer,
    materials: &mut Assets<StandardMaterial>,
    stem: &str,
    base_tint: Color,
    double_sided: bool,
) -> Handle<StandardMaterial> {
    let load = |suffix: &str, is_srgb: bool| -> Handle<Image> {
        let path = format!("kits/surfaces/{stem}-{suffix}.ktx2");
        asset_server
            .load_builder()
            .with_settings(move |s: &mut ImageLoaderSettings| {
                s.is_srgb = is_srgb;
                s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    anisotropy_clamp: 16,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load(path)
    };
    let diffuse = load("Diffuse", true);
    let normal = load("nor_gl", false);
    let arm = load("arm", false);
    materials.add(StandardMaterial {
        base_color: base_tint,
        base_color_texture: Some(diffuse),
        normal_map_texture: Some(normal),
        metallic_roughness_texture: Some(arm.clone()),
        occlusion_texture: Some(arm),
        metallic: 1.0,
        perceptual_roughness: 1.0,
        reflectance: 0.36,
        double_sided,
        cull_mode: if double_sided {
            None
        } else {
            Some(bevy::render::render_resource::Face::Back)
        },
        ..default()
    })
}

/// Load a `v33` Report 48 `2048×2048` 5-channel PBR ground material wrapped in live WGSL
/// `PatchyWetnessMaterial` (`patchy_wetness.wesl`) with organic noise + crevice rain puddles!
#[allow(clippy::too_many_arguments)]
pub(super) fn load_patchy_wet_pbr_material(
    asset_server: &AssetServer,
    wet_mats: &mut Assets<PatchyWetnessMaterial>,
    stem: &str,
    base_tint: Color,
    wetness: f32,
    puddle_threshold: f32,
    noise_freq: f32,
    reflect_tint: Vec3,
    specular_boost: f32,
) -> Handle<PatchyWetnessMaterial> {
    let load = |suffix: &str, is_srgb: bool| -> Handle<Image> {
        let path = format!("kits/surfaces/{stem}-{suffix}.ktx2");
        asset_server
            .load_builder()
            .with_settings(move |s: &mut ImageLoaderSettings| {
                s.is_srgb = is_srgb;
                s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    anisotropy_clamp: 16,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load(path)
    };
    let diffuse = load("Diffuse", true);
    let normal = load("nor_gl", false);
    let arm = load("arm", false);
    let depth_tex = load("depth", false);
    wet_mats.add(PatchyWetnessMaterial {
        base: StandardMaterial {
            base_color: base_tint,
            base_color_texture: Some(diffuse),
            normal_map_texture: Some(normal),
            metallic_roughness_texture: Some(arm.clone()),
            occlusion_texture: Some(arm),
            metallic: 1.0,
            perceptual_roughness: 1.0,
            reflectance: 0.42,
            opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
            ..default()
        },
        extension: PatchyWetnessExt {
            wet: PatchyWetnessParams {
                wet_params: Vec4::new(wetness, puddle_threshold, noise_freq, 0.38),
                specular_params: Vec4::new(0.024, 0.28, specular_boost, 0.014),
                reflect_tint: Vec4::new(reflect_tint.x, reflect_tint.y, reflect_tint.z, 0.44),
            },
            depth_tex,
        },
    })
}

/// Load a `v34` Anti-Immaculate World-Space Weathered Architectural PBR material wrapped in
/// `FacadeWeatheringMaterial` (`facade_weathering.wesl`): combines `2K`/`1K` `Diffuse + nor_gl + arm`
/// (`16×` anisotropic filtering) with continuous world-space sidewalk/basin splashback dirt-skirts,
/// vertical rainwater runoff & soot/rust streaks, macro patina hue aging, and upward-ledge grime!
#[allow(clippy::too_many_arguments)]
pub(crate) fn load_weathered_facade_pbr_material(
    asset_server: &AssetServer,
    weath_mats: &mut Assets<FacadeWeatheringMaterial>,
    stem: &str,
    base_tint: Color,
    double_sided: bool,
    base_world_y: f32,
    dirt_skirt_height_m: f32,
    dirt_skirt_strength: f32,
    rain_streak_strength: f32,
    macro_patina_strength: f32,
    grime_tint: Vec3,
    cornice_soot_y_m: f32,
    mineral_tint: Vec3,
    ledge_moss_strength: f32,
    damp_rough_shift: f32,
) -> Handle<FacadeWeatheringMaterial> {
    let load = |suffix: &str, is_srgb: bool| -> Handle<Image> {
        let path = format!("kits/surfaces/{stem}-{suffix}.ktx2");
        asset_server
            .load_builder()
            .with_settings(move |s: &mut ImageLoaderSettings| {
                s.is_srgb = is_srgb;
                s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    anisotropy_clamp: 16,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load(path)
    };
    let diffuse = load("Diffuse", true);
    let normal = load("nor_gl", false);
    let arm = load("arm", false);
    weath_mats.add(FacadeWeatheringMaterial {
        base: StandardMaterial {
            base_color: base_tint,
            base_color_texture: Some(diffuse),
            normal_map_texture: Some(normal),
            metallic_roughness_texture: Some(arm.clone()),
            occlusion_texture: Some(arm),
            metallic: 1.0,
            perceptual_roughness: 1.0,
            reflectance: 0.36,
            double_sided,
            cull_mode: if double_sided {
                None
            } else {
                Some(bevy::render::render_resource::Face::Back)
            },
            opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
            ..default()
        },
        extension: FacadeWeatheringExt {
            weath: FacadeWeatheringParams {
                skirt_and_streaks: Vec4::new(
                    base_world_y,
                    dirt_skirt_height_m,
                    dirt_skirt_strength,
                    rain_streak_strength,
                ),
                patina_params: Vec4::new(macro_patina_strength, 0.16, 1.85, damp_rough_shift),
                grime_tint: Vec4::new(grime_tint.x, grime_tint.y, grime_tint.z, cornice_soot_y_m),
                mineral_tint: Vec4::new(
                    mineral_tint.x,
                    mineral_tint.y,
                    mineral_tint.z,
                    ledge_moss_strength,
                ),
            },
        },
    })
}

/// Build a horizontal subdivided `Mesh` with world-metric repeating UVs & generated tangents!
pub(crate) fn build_tiled_ground_mesh(
    center: Vec3,
    width_x: f32,
    depth_z: f32,
    uv_tile_m: f32,
) -> Mesh {
    let nx = 24usize;
    let nz = 16usize;
    let mut positions = Vec::with_capacity((nx + 1) * (nz + 1));
    let mut normals = Vec::with_capacity((nx + 1) * (nz + 1));
    let mut uvs = Vec::with_capacity((nx + 1) * (nz + 1));
    let mut indices = Vec::with_capacity(nx * nz * 6);
    let tile = uv_tile_m.max(0.25);
    for iz in 0..=nz {
        let vz = iz as f32 / nz as f32;
        let z = center.z + (vz - 0.5) * depth_z;
        for ix in 0..=nx {
            let ux = ix as f32 / nx as f32;
            let x = center.x + (ux - 0.5) * width_x;
            positions.push([x, center.y, z]);
            normals.push([0.0, 1.0, 0.0]);
            uvs.push([(ux * width_x) / tile, (vz * depth_z) / tile]);
        }
    }
    let stride = (nx + 1) as u32;
    for iz in 0..nz as u32 {
        for ix in 0..nx as u32 {
            let a = iz * stride + ix;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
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
    let _ = mesh.generate_tangents();
    mesh
}

/// Build an outward-facing box mesh with metric-tiled UVs & generated tangents for `2K` hero walls.
pub(crate) fn build_tiled_box_mesh(size: Vec3, uv_tile_m: f32) -> Mesh {
    let hx = size.x * 0.5;
    let hy = size.y * 0.5;
    let hz = size.z * 0.5;
    let t = uv_tile_m.max(0.25);
    let faces: [([f32; 3], [[f32; 3]; 4], [[f32; 2]; 4]); 6] = [
        (
            [0.0, 0.0, 1.0],
            [[-hx, -hy, hz], [hx, -hy, hz], [hx, hy, hz], [-hx, hy, hz]],
            [
                [0.0, size.y / t],
                [size.x / t, size.y / t],
                [size.x / t, 0.0],
                [0.0, 0.0],
            ],
        ),
        (
            [0.0, 0.0, -1.0],
            [
                [hx, -hy, -hz],
                [-hx, -hy, -hz],
                [-hx, hy, -hz],
                [hx, hy, -hz],
            ],
            [
                [0.0, size.y / t],
                [size.x / t, size.y / t],
                [size.x / t, 0.0],
                [0.0, 0.0],
            ],
        ),
        (
            [1.0, 0.0, 0.0],
            [[hx, -hy, hz], [hx, -hy, -hz], [hx, hy, -hz], [hx, hy, hz]],
            [
                [0.0, size.y / t],
                [size.z / t, size.y / t],
                [size.z / t, 0.0],
                [0.0, 0.0],
            ],
        ),
        (
            [-1.0, 0.0, 0.0],
            [
                [-hx, -hy, -hz],
                [-hx, -hy, hz],
                [-hx, hy, hz],
                [-hx, hy, -hz],
            ],
            [
                [0.0, size.y / t],
                [size.z / t, size.y / t],
                [size.z / t, 0.0],
                [0.0, 0.0],
            ],
        ),
        (
            [0.0, 1.0, 0.0],
            [[-hx, hy, hz], [hx, hy, hz], [hx, hy, -hz], [-hx, hy, -hz]],
            [
                [0.0, size.z / t],
                [size.x / t, size.z / t],
                [size.x / t, 0.0],
                [0.0, 0.0],
            ],
        ),
        (
            [0.0, -1.0, 0.0],
            [
                [-hx, -hy, -hz],
                [hx, -hy, -hz],
                [hx, -hy, hz],
                [-hx, -hy, hz],
            ],
            [
                [0.0, size.z / t],
                [size.x / t, size.z / t],
                [size.x / t, 0.0],
                [0.0, 0.0],
            ],
        ),
    ];
    let mut positions = Vec::with_capacity(24);
    let mut normals = Vec::with_capacity(24);
    let mut uvs = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    for (n, verts, fuvs) in faces {
        let base = positions.len() as u32;
        for i in 0..4 {
            positions.push(verts[i]);
            normals.push(n);
            uvs.push(fuvs[i]);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    let _ = mesh.generate_tangents();
    mesh
}

// ============================================================================
// PROCEDURAL 1K-PBR SCULPTED NATURE & MEGASTRUCTURE MESH GENERATORS (TANGENT-READY!)
// ============================================================================

#[inline]
fn ridged_alpine_height(x: f32, z: f32, seed: f32) -> f32 {
    let a = (x * 0.095 + seed).sin() * (z * 0.082 - seed * 0.7).cos();
    let b = ((x * 0.19 - z * 0.14 + seed * 1.3).sin()).abs();
    let c = ((x * 0.37 + z * 0.31 + seed * 2.1).cos()).abs();
    let ridge1 = 1.0 - a.abs();
    let ridge2 = 1.0 - b;
    let ridge3 = 1.0 - c;
    (ridge1 * ridge1 * 0.54 + ridge2 * ridge2 * 0.30 + ridge3 * 0.16).clamp(0.0, 1.0)
}

/// `v39` Multi-Kilometer Layered Alpine Cirque & Valley Horizon Ring (`r = 34 m..540 m`,
/// `1.08 km` seamless open-world alpine amphitheater in 1 GPU draw call, zero map-box edges!).
/// Blends 2nd-tier subalpine ridges and 3rd-tier snow-capped horizon peaks with subtle Rayleigh
/// blue-slate aerial perspective so distant summits dissolve organically into the sky dome.
fn build_distant_alpine_horizon_ring(
    inner_r: f32,
    outer_r: f32,
    peak_height: f32,
    snowline_y: f32,
    seed: f32,
) -> Mesh {
    let n_az = 96usize;
    let n_rad = 14usize;
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity((n_az + 1) * n_rad);
    let mut colors: Vec<[f32; 4]> = Vec::with_capacity((n_az + 1) * n_rad);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity((n_az + 1) * n_rad);

    let mut heights = vec![0.0_f32; (n_az + 1) * n_rad];
    let mut pts = vec![Vec3::ZERO; (n_az + 1) * n_rad];

    for ir in 0..n_rad {
        let vr = ir as f32 / (n_rad - 1) as f32;
        // Exponential radial spacing: dense near `inner_r`, wide sweeping ridges toward `outer_r = 540 m`
        let r = inner_r + (outer_r - inner_r) * vr.powf(1.55);
        for ia in 0..=n_az {
            let az = (ia % n_az) as f32 / n_az as f32 * std::f32::consts::TAU;
            let x = r * az.cos();
            let z = r * az.sin();
            let f1 = ridged_alpine_height(x * 0.22, z * 0.22, seed + 11.3);
            let f2 = ridged_alpine_height(x * 0.085, z * 0.085, seed + 27.9);
            // Layered 2nd-tier (`vr ~ 0.45`) and towering 3rd-tier (`vr ~ 0.85`) mountain cordilleras;
            // keep southern approach valley slightly lower (`z > 0`) for natural open valley vista!
            let north_bias = 0.72 + 0.42 * (-az.sin()).max(-0.55);
            let tier2 = (-(vr - 0.44).powi(2) * 18.0).exp() * 0.48;
            let tier3 = (-(vr - 0.86).powi(2) * 12.0).exp() * 1.15;
            let base_valley = -2.2 * (1.0 - vr).powf(1.8);
            let h = if ir == 0 {
                -4.5 // Tuck inner skirt cleanly underneath foreground terrain/massif so zero seams show!
            } else {
                base_valley
                    + (tier2 * (0.45 + 0.55 * f1) + tier3 * (0.42 + 0.58 * f2))
                        * peak_height
                        * north_bias
            };
            let idx = ir * (n_az + 1) + ia;
            heights[idx] = h;
            pts[idx] = Vec3::new(x, h, z);
        }
    }

    let mut normals = vec![Vec3::Y; (n_az + 1) * n_rad];
    for ir in 0..n_rad {
        let ir0 = ir.saturating_sub(1);
        let ir1 = (ir + 1).min(n_rad - 1);
        for ia in 0..=n_az {
            let ia0 = if ia == 0 { n_az - 1 } else { ia - 1 };
            let ia1 = if ia == n_az { 1 } else { ia + 1 };
            let p_r = pts[ir1 * (n_az + 1) + ia] - pts[ir0 * (n_az + 1) + ia];
            let p_a = pts[ir * (n_az + 1) + ia1] - pts[ir * (n_az + 1) + ia0];
            let mut n = p_a.cross(p_r).normalize_or_zero();
            if n.y < 0.0 {
                n = -n;
            }
            normals[ir * (n_az + 1) + ia] = if n.length_squared() < 1e-4 {
                Vec3::Y
            } else {
                n
            };
        }
    }

    for ir in 0..n_rad {
        let vr = ir as f32 / (n_rad - 1) as f32;
        let haze = (vr * 0.72).clamp(0.0, 0.68);
        for ia in 0..=n_az {
            let idx = ir * (n_az + 1) + ia;
            let p = pts[idx];
            let n = normals[idx];
            let snow_blend =
                ((p.y - snowline_y) / 14.0).clamp(0.0, 1.0) * (0.35 + 0.65 * n.y.clamp(0.0, 1.0));
            // Alpine slate-granite -> crisp neve snow -> Rayleigh blue-silver atmospheric horizon haze
            let rock = [0.34, 0.37, 0.43];
            let snow = [0.90, 0.93, 0.98];
            let sky_haze = [0.64, 0.75, 0.88];
            let base = [
                rock[0] + (snow[0] - rock[0]) * snow_blend,
                rock[1] + (snow[1] - rock[1]) * snow_blend,
                rock[2] + (snow[2] - rock[2]) * snow_blend,
            ];
            let col = [
                base[0] + (sky_haze[0] - base[0]) * haze,
                base[1] + (sky_haze[1] - base[1]) * haze,
                base[2] + (sky_haze[2] - base[2]) * haze,
                1.0,
            ];
            positions.push([p.x, p.y, p.z]);
            colors.push(col);
            uvs.push([p.x * 0.035, p.z * 0.035]);
        }
    }

    let mut indices = Vec::with_capacity(n_az * (n_rad - 1) * 6);
    for ir in 0..(n_rad - 1) {
        for ia in 0..n_az {
            let i00 = (ir * (n_az + 1) + ia) as u32;
            let i10 = i00 + 1;
            let i01 = ((ir + 1) * (n_az + 1) + ia) as u32;
            let i11 = i01 + 1;
            indices.extend_from_slice([i00, i01, i10, i10, i01, i11].as_slice());
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        normals.iter().map(|n| [n.x, n.y, n.z]).collect::<Vec<_>>(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    let _ = mesh.generate_tangents();
    mesh
}

/// Build a soaring, 1K-PBR normal-mapped ridged-multifractal granite mountain amphitheater &
/// snow-capped alpine peak massif (`68 × 50` mesh with generated tangent space, 1 draw call!).
#[allow(clippy::too_many_arguments)]
fn build_alpine_massif_mesh(
    center_x: f32,
    center_z: f32,
    width_x: f32,
    depth_z: f32,
    peak_height: f32,
    snowline_y: f32,
    lake_bowl_mode: bool,
    seed: f32,
) -> Mesh {
    let nx = 68usize;
    let nz = 50usize;
    let mut heights = vec![0.0_f32; nx * nz];
    let mut xs = vec![0.0_f32; nx];
    let mut zs = vec![0.0_f32; nz];

    for (ix, x_slot) in xs.iter_mut().enumerate() {
        let u = ix as f32 / (nx - 1) as f32;
        *x_slot = center_x + (u - 0.5) * width_x;
    }
    for (iz, z_slot) in zs.iter_mut().enumerate() {
        let v = iz as f32 / (nz - 1) as f32;
        *z_slot = center_z + (v - 0.5) * depth_z;
    }

    for iz in 0..nz {
        let z = zs[iz];
        let v = iz as f32 / (nz - 1) as f32;
        for ix in 0..nx {
            let x = xs[ix];
            let u = ix as f32 / (nx - 1) as f32;
            let f = ridged_alpine_height(x, z, seed);

            let h = if lake_bowl_mode {
                let twin_left = (-(u - 0.28).powi(2) * 15.0 - (v - 0.16).powi(2) * 14.0).exp();
                let twin_right = (-(u - 0.74).powi(2) * 14.0 - (v - 0.18).powi(2) * 13.0).exp();
                let west_wall =
                    (-(u - 0.04).powi(2) * 18.0 - (v - 0.52).powi(2) * 4.5).exp() * 0.58;
                let east_wall =
                    (-(u - 0.96).powi(2) * 18.0 - (v - 0.52).powi(2) * 4.5).exp() * 0.54;
                let back_wall = (1.0 - v).powf(2.4) * 0.56;
                let env =
                    (twin_left * 1.15 + twin_right * 1.05 + west_wall + east_wall + back_wall)
                        .min(1.36);
                let lake_clear = (-(u - 0.50).powi(2) * 9.0 - (v - 0.66).powi(2) * 11.0).exp();
                let raw = env * (0.50 + 0.50 * f) * peak_height;
                (raw * (1.0 - lake_clear * 0.96) - 0.85 * lake_clear).max(-1.15)
            } else {
                let main_spire = (-(u - 0.42).powi(2) * 11.0 - (v - 0.14).powi(2) * 12.0).exp();
                let east_horn = (-(u - 0.84).powi(2) * 14.0 - (v - 0.24).powi(2) * 9.0).exp();
                let west_buttress = (-(u - 0.10).powi(2) * 15.0 - (v - 0.32).powi(2) * 8.0).exp();
                let back_ridge = (1.0 - v).powf(2.1) * 0.62;
                let env =
                    (main_spire * 1.16 + east_horn * 0.90 + west_buttress * 0.82 + back_ridge)
                        .min(1.36);
                let plateau_clear = (-(u - 0.50).powi(2) * 10.0 - (v - 0.72).powi(2) * 9.0).exp();
                let raw = env * (0.48 + 0.52 * f) * peak_height;
                (raw * (1.0 - plateau_clear * 0.98) - 0.45).max(-0.55)
            };
            heights[iz * nx + ix] = h;
        }
    }

    let mut positions = Vec::with_capacity(nx * nz);
    let mut normals = Vec::with_capacity(nx * nz);
    let mut uvs = Vec::with_capacity(nx * nz);
    let mut colors = Vec::with_capacity(nx * nz);

    for iz in 0..nz {
        for ix in 0..nx {
            let h = heights[iz * nx + ix];
            let hl = heights[iz * nx + ix.saturating_sub(1)];
            let hr = heights[iz * nx + (ix + 1).min(nx - 1)];
            let hu = heights[iz.saturating_sub(1) * nx + ix];
            let hd = heights[(iz + 1).min(nz - 1) * nx + ix];
            let dx = width_x / (nx - 1) as f32;
            let dz = depth_z / (nz - 1) as f32;
            let n = Vec3::new((hl - hr) / (2.0 * dx), 1.0, (hu - hd) / (2.0 * dz)).normalize();

            // Modulate the 1K granite-cliff PBR texture cleanly across exposed slate-granite cliff
            // strata, subalpine lichen meadows, and wind-scoured snow ridges!
            let slope_up = n.y;
            let snow_blend = ((h - snowline_y) * 0.13 + (slope_up - 0.56) * 2.1).clamp(0.0, 1.0);
            let meadow_blend = if lake_bowl_mode {
                ((3.0 - h) * 0.40 * slope_up).clamp(0.0, 1.0)
            } else {
                0.0
            };

            let granite_dark = Vec3::new(0.46, 0.48, 0.52);
            let granite_light = Vec3::new(0.76, 0.75, 0.74);
            let subalpine_moss = Vec3::new(0.42, 0.58, 0.34);
            let neve_snow = Vec3::new(1.18, 1.22, 1.28);

            let strata = (h * 0.95).sin() * 0.5 + 0.5;
            let mut rgb = granite_dark.lerp(granite_light, strata * 0.65 + slope_up * 0.25);
            rgb = rgb.lerp(subalpine_moss, meadow_blend * 0.78);
            rgb = rgb.lerp(neve_snow, snow_blend * snow_blend);

            positions.push([xs[ix], h, zs[iz]]);
            normals.push(n.to_array());
            // Dense metric tiling (~4 m per 1K tile) for crisp cliff micro-grain at ArchViz range!
            uvs.push([xs[ix] * 0.26, (zs[iz] + h * 0.45) * 0.26]);
            colors.push([rgb.x, rgb.y, rgb.z, 1.0]);
        }
    }

    let mut indices = Vec::with_capacity((nx - 1) * (nz - 1) * 6);
    for iz in 0..(nz - 1) {
        for ix in 0..(nx - 1) {
            let a = (iz * nx + ix) as u32;
            let b = a + 1;
            let c = a + nx as u32;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    let _ = mesh.generate_tangents();
    mesh
}

/// Shared analytic Alpine snowdrift & couloir terrain heightfield used by BOTH the foreground
/// terrain mesh AND Report 54 Phase 1 `settle_slope_props` (`0.000 ms` live frame cost!).
#[inline]
fn alpine_snow_terrain_height(x: f32, z: f32) -> f32 {
    let drift = 0.16
        + 0.15 * (x * 0.42 + z * 0.28).sin()
        + 0.10 * (x * 0.78 - z * 0.62).cos()
        + 0.06 * (x * 1.45 + z * 1.15).sin();

    let couloir_x = ((-x - 5.0) / 5.5).clamp(0.0, 1.35);
    let couloir_z = ((-z + 0.5) / 8.5).clamp(0.0, 1.35);
    let couloir_h = (couloir_x * couloir_z).powf(1.25) * 4.8
        + (couloir_x * 0.45) * ((z * 0.9 + x * 0.5).sin().abs()) * 0.42;

    let terrace_mask = if x > -2.5 && x < 7.9 && z > -10.8 && z < -2.7 {
        0.0
    } else {
        1.0
    };
    let stair_x = -7.2 + ((5.4 - z) / 8.2).clamp(0.0, 1.0) * 6.2;
    let stair_dist = (x - stair_x).abs();
    let stair_clear = if z > -3.1 && z < 6.0 && stair_dist < 1.35 {
        (stair_dist / 1.35).powi(2) * 0.35
    } else {
        1.0
    };

    (drift * stair_clear + couloir_h) * terrace_mask - (1.0 - terrace_mask) * 0.25
}

#[inline]
fn alpine_snow_terrain_normal(x: f32, z: f32) -> [f32; 3] {
    let eps = 0.18_f32;
    let hl = alpine_snow_terrain_height(x - eps, z);
    let hr = alpine_snow_terrain_height(x + eps, z);
    let hu = alpine_snow_terrain_height(x, z - eps);
    let hd = alpine_snow_terrain_height(x, z + eps);
    Vec3::new((hl - hr) / (2.0 * eps), 1.0, (hu - hd) / (2.0 * eps))
        .normalize()
        .to_array()
}

/// Build a continuous sculpted undulating foreground snowdrift & glacier couloir terrain skirt
/// (replaces all flat rectangular snow slabs & straight glacier bars on `--visit alpine-pilgrim`!).
fn build_alpine_snow_and_couloir_mesh() -> Mesh {
    let nx = 44usize;
    let nz = 36usize;
    let x_min = -13.0_f32;
    let x_max = 12.5_f32;
    let z_min = -10.0_f32;
    let z_max = 8.5_f32;
    let mut heights = vec![0.0_f32; nx * nz];

    for iz in 0..nz {
        let v = iz as f32 / (nz - 1) as f32;
        let z = z_min + v * (z_max - z_min);
        for ix in 0..nx {
            let u = ix as f32 / (nx - 1) as f32;
            let x = x_min + u * (x_max - x_min);
            heights[iz * nx + ix] = alpine_snow_terrain_height(x, z);
        }
    }

    let dx = (x_max - x_min) / (nx - 1) as f32;
    let dz = (z_max - z_min) / (nz - 1) as f32;
    let mut positions = Vec::with_capacity(nx * nz);
    let mut normals = Vec::with_capacity(nx * nz);
    let mut uvs = Vec::with_capacity(nx * nz);
    let mut colors = Vec::with_capacity(nx * nz);

    for iz in 0..nz {
        let z = z_min + (iz as f32 / (nz - 1) as f32) * (z_max - z_min);
        for ix in 0..nx {
            let x = x_min + (ix as f32 / (nx - 1) as f32) * (x_max - x_min);
            let h = heights[iz * nx + ix];
            let hl = heights[iz * nx + ix.saturating_sub(1)];
            let hr = heights[iz * nx + (ix + 1).min(nx - 1)];
            let hu = heights[iz.saturating_sub(1) * nx + ix];
            let hd = heights[(iz + 1).min(nz - 1) * nx + ix];
            let n = Vec3::new((hl - hr) / (2.0 * dx), 1.0, (hu - hd) / (2.0 * dz)).normalize();

            // Steep couloir flanks reveal translucent glacial-blue ice tints; softer drifts stay crisp white névé!
            let ice_tint = ((h - 1.1) * 0.28 + (1.0 - n.y) * 1.1).clamp(0.0, 1.0);
            let c_snow = Vec3::new(0.98, 0.99, 1.0);
            let c_ice = Vec3::new(0.70, 0.88, 0.98);
            let c = c_snow.lerp(c_ice, ice_tint * 0.72);

            positions.push([x, h, z]);
            normals.push(n.to_array());
            uvs.push([x * 0.42, z * 0.42]);
            colors.push([c.x, c.y, c.z, 1.0]);
        }
    }

    let mut indices = Vec::with_capacity((nx - 1) * (nz - 1) * 6);
    for iz in 0..(nz - 1) {
        for ix in 0..(nx - 1) {
            let a = (iz * nx + ix) as u32;
            let b = a + 1;
            let c = a + nx as u32;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    let _ = mesh.generate_tangents();
    mesh
}

/// Build a continuous sculpted curving glacial moraine shoreline surrounding the turquoise tarn
/// (eliminates all flat green rectangular shoreline boxes on `--visit glacial-lake`!).
fn build_glacial_shoreline_mesh() -> Mesh {
    let nx = 52usize;
    let nz = 40usize;
    let x_min = -15.5_f32;
    let x_max = 15.5_f32;
    let z_min = -10.5_f32;
    let z_max = 10.5_f32;
    let mut heights = vec![0.0_f32; nx * nz];

    for iz in 0..nz {
        let z = z_min + (iz as f32 / (nz - 1) as f32) * (z_max - z_min);
        for ix in 0..nx {
            let x = x_min + (ix as f32 / (nx - 1) as f32) * (x_max - x_min);

            // Organic elliptical lake basin centered at `(0.0, -2.6)` with radius `(9.6 m, 7.6 m)`
            let nx_e = x / 9.8;
            let nz_e = (z + 2.4) / 7.2;
            let r_wobble = 0.08 * (x * 0.45 + z * 0.35).sin() + 0.05 * (x * 0.9 - z * 0.7).cos();
            let rad = (nx_e * nx_e + nz_e * nz_e).sqrt() + r_wobble;

            let mut h = if rad < 0.78 {
                -0.78 // Submerged littoral silt bed
            } else if rad < 1.15 {
                // Smooth natural sloping cobble beach emerging cleanly above y = 0.0 water!
                let t = (rad - 0.78) / 0.37;
                let s = t * t * (3.0 - 2.0 * t);
                -0.78 + s * 1.24
            } else {
                // Gentle undulating mossy moraine banks rising gracefully on west/east/south shores
                let outer = (rad - 1.15).min(1.0);
                0.46 + outer * 0.65 + 0.14 * (x * 0.48 - z * 0.36).sin()
            };

            // Keep pier entrance (`x in -1.5..+1.5, z in 4.0..9.2`) level at `y = +0.36`
            if x.abs() < 2.2 && z > 4.2 && z < 9.5 {
                h = h.min(0.36);
            }
            // Keep contemplation pavilion terrace (`x in -8.2..-3.4, z in 2.4..6.8`) level at `y = +0.58`
            if x > -8.2 && x < -3.4 && z > 2.4 && z < 6.8 {
                h = h.min(0.62);
            }
            heights[iz * nx + ix] = h;
        }
    }

    let dx = (x_max - x_min) / (nx - 1) as f32;
    let dz = (z_max - z_min) / (nz - 1) as f32;
    let mut positions = Vec::with_capacity(nx * nz);
    let mut normals = Vec::with_capacity(nx * nz);
    let mut uvs = Vec::with_capacity(nx * nz);
    let mut colors = Vec::with_capacity(nx * nz);

    for iz in 0..nz {
        let z = z_min + (iz as f32 / (nz - 1) as f32) * (z_max - z_min);
        for ix in 0..nx {
            let x = x_min + (ix as f32 / (nx - 1) as f32) * (x_max - x_min);
            let h = heights[iz * nx + ix];
            let hl = heights[iz * nx + ix.saturating_sub(1)];
            let hr = heights[iz * nx + (ix + 1).min(nx - 1)];
            let hu = heights[iz.saturating_sub(1) * nx + ix];
            let hd = heights[(iz + 1).min(nz - 1) * nx + ix];
            let n = Vec3::new((hl - hr) / (2.0 * dx), 1.0, (hu - hd) / (2.0 * dz)).normalize();

            // Natural littoral pebble -> wet granite -> subalpine moss bank color transition!
            let c_silt = Vec3::new(0.74, 0.80, 0.78);
            let c_wet = Vec3::new(0.46, 0.48, 0.48);
            let c_moss = Vec3::new(0.38, 0.52, 0.30);
            let rgb = if h < 0.05 {
                c_silt.lerp(c_wet, ((h + 0.45) / 0.50).clamp(0.0, 1.0))
            } else {
                c_wet.lerp(c_moss, ((h - 0.12) / 0.45).clamp(0.0, 1.0))
            };

            positions.push([x, h, z]);
            normals.push(n.to_array());
            uvs.push([x * 0.38, z * 0.38]);
            colors.push([rgb.x, rgb.y, rgb.z, 1.0]);
        }
    }

    let mut indices = Vec::with_capacity((nx - 1) * (nz - 1) * 6);
    for iz in 0..(nz - 1) {
        for ix in 0..(nx - 1) {
            let a = (iz * nx + ix) as u32;
            let b = a + 1;
            let c = a + nx as u32;
            let d = c + 1;
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    let _ = mesh.generate_tangents();
    mesh
}

/// Build organic faceted granite boulders (displaced UV-spheres, ZERO boxy cubes!) in 1 draw call.
fn build_sculpted_boulders_mesh(boulders: &[(Vec3, Vec3, f32, [f32; 4])]) -> Mesh {
    let mut positions = Vec::<[f32; 3]>::new();
    let mut normals = Vec::<[f32; 3]>::new();
    let mut uvs = Vec::<[f32; 2]>::new();
    let mut colors = Vec::<[f32; 4]>::new();
    let mut indices = Vec::<u32>::new();

    let rings = 8usize;
    let segs = 12usize;

    for (bi, &(center, radii, seed, col)) in boulders.iter().enumerate() {
        let base_idx = positions.len() as u32;
        let s_off = seed + bi as f32 * 1.37;
        for r in 0..=rings {
            let v = r as f32 / rings as f32;
            let phi = v * PI;
            let sp = phi.sin();
            let cp = phi.cos();
            for s in 0..=segs {
                let u = s as f32 / segs as f32;
                let theta = u * TAU;
                let dir = Vec3::new(sp * theta.cos(), cp, sp * theta.sin());
                // Natural angular granite rock displacement (faceted glacial erratics!)
                let disp = 1.0
                    + 0.18 * (dir.x * 3.2 + s_off).sin() * (dir.z * 2.9 - s_off).cos()
                    + 0.10 * (dir.y * 5.1 + dir.x * 4.2 + s_off).cos();
                let local = Vec3::new(
                    dir.x * radii.x * disp,
                    dir.y * radii.y * disp,
                    dir.z * radii.z * disp,
                );
                positions.push((center + local).to_array());
                normals.push(dir.normalize().to_array());
                uvs.push([u * 2.0, v * 1.5]);
                // Slightly mossy/snow-brightened boulder crown vs damp darker base
                let top_boost = 0.82 + 0.30 * (dir.y * 0.5 + 0.5);
                colors.push([
                    (col[0] * top_boost).min(1.2),
                    (col[1] * top_boost).min(1.2),
                    (col[2] * top_boost).min(1.2),
                    1.0,
                ]);
            }
        }
        let stride = (segs + 1) as u32;
        for r in 0..rings as u32 {
            for s in 0..segs as u32 {
                let a = base_idx + r * stride + s;
                let b = a + 1;
                let c = a + stride;
                let d = c + 1;
                indices.extend_from_slice(&[a, b, c, b, d, c]);
            }
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    let _ = mesh.generate_tangents();
    mesh
}

/// Load the `v37` botanical furrowed-bark PBR material (`kits/vegetation/oak-bark.ktx2` +
/// `oak-normal.ktx2` + `oak-arm.ktx2`, `16×` aniso) for 3D alpine conifer trunks & curved boughs.
fn load_alpine_bark_material(
    asset_server: &AssetServer,
    materials: &mut Assets<StandardMaterial>,
) -> Handle<StandardMaterial> {
    let load_veg = |file: &str, is_srgb: bool| -> Handle<Image> {
        asset_server
            .load_builder()
            .with_settings(move |s: &mut ImageLoaderSettings| {
                s.is_srgb = is_srgb;
                s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    anisotropy_clamp: 16,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load(format!("kits/vegetation/{file}"))
    };
    let diffuse = load_veg("oak-bark.ktx2", true);
    let normal = load_veg("oak-normal.ktx2", false);
    let arm = load_veg("oak-arm.ktx2", false);
    materials.add(StandardMaterial {
        base_color: Color::srgb(0.74, 0.64, 0.56),
        base_color_texture: Some(diffuse),
        normal_map_texture: Some(normal),
        metallic_roughness_texture: Some(arm.clone()),
        occlusion_texture: Some(arm),
        metallic: 0.0,
        perceptual_roughness: 1.0,
        reflectance: 0.24,
        ..default()
    })
}

/// Load a `v37` `1024×1024` alpha-tested mip-coverage-preserved botanical conifer needle-bough PBR
/// material with backlit subsurface diffuse transmission (`AlphaMode::Mask(0.36)`, zero plastic cones!).
fn load_alpine_conifer_spray_material(
    asset_server: &AssetServer,
    materials: &mut Assets<StandardMaterial>,
    stem: &str,
    transmission: f32,
) -> Handle<StandardMaterial> {
    let load_veg = |suffix: &str, is_srgb: bool| -> Handle<Image> {
        asset_server
            .load_builder()
            .with_settings(move |s: &mut ImageLoaderSettings| {
                s.is_srgb = is_srgb;
                s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::ClampToEdge,
                    address_mode_v: ImageAddressMode::ClampToEdge,
                    anisotropy_clamp: 16,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load(format!("kits/vegetation/{stem}-{suffix}.ktx2"))
    };
    let diffuse = load_veg("Diffuse", true);
    let normal = load_veg("nor_gl", false);
    let arm = load_veg("arm", false);
    materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(diffuse),
        normal_map_texture: Some(normal),
        metallic_roughness_texture: Some(arm.clone()),
        occlusion_texture: Some(arm),
        alpha_mode: AlphaMode::Mask(0.36),
        double_sided: true,
        cull_mode: None,
        metallic: 0.0,
        perceptual_roughness: 0.72,
        reflectance: 0.36,
        diffuse_transmission: transmission.max(0.42),
        thickness: 0.22,
        emissive: LinearRgba::new(0.024, 0.036, 0.018, 1.0),
        ..default()
    })
}

#[derive(Default)]
struct BotanicalMeshBuf {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl BotanicalMeshBuf {
    fn push_tube(&mut self, rings: &[(Vec3, f32)], sides: usize, phase: f32, col: [f32; 4]) {
        if rings.len() < 2 {
            return;
        }
        let first = self.positions.len() as u32;
        let stride = (sides + 1) as u32;
        let axis_main = (rings[rings.len() - 1].0 - rings[0].0).normalize_or_zero();
        let ref_v = if axis_main.z.abs() < 0.82 {
            Vec3::Z
        } else {
            Vec3::X
        };
        let mut len_acc = 0.0_f32;
        for (ri, &(center, radius)) in rings.iter().enumerate() {
            let prev = rings[ri.saturating_sub(1)].0;
            let next = rings[(ri + 1).min(rings.len() - 1)].0;
            let tangent_dir = (next - prev).normalize_or_zero();
            let u_axis = tangent_dir.cross(ref_v).normalize_or_zero();
            let v_axis = tangent_dir.cross(u_axis).normalize_or_zero();
            len_acc += prev.distance(center);
            let root_ao = if ri == 0 {
                0.56
            } else {
                0.78 + 0.22 * (ri as f32 / (rings.len() - 1) as f32)
            };
            for s in 0..=sides {
                let a = (s % sides) as f32 * TAU / sides as f32;
                let (sa, ca) = a.sin_cos();
                let n = (u_axis * ca + v_axis * sa).normalize_or_zero();
                let rib = 1.0 + (a * 3.0 + phase).cos() * if ri == 0 { 0.14 } else { 0.05 };
                let p = center + n * (radius * rib);
                self.positions.push(p.to_array());
                self.normals.push(n.to_array());
                self.uvs
                    .push([s as f32 / sides as f32, len_acc * 0.65 + phase * 0.1]);
                self.colors
                    .push([col[0] * root_ao, col[1] * root_ao, col[2] * root_ao, 1.0]);
            }
        }
        for ri in 0..(rings.len() - 1) as u32 {
            for s in 0..sides as u32 {
                let a = first + ri * stride + s;
                self.indices.extend_from_slice(&[
                    a,
                    a + 1,
                    a + stride + 1,
                    a,
                    a + stride + 1,
                    a + stride,
                ]);
            }
        }
    }

    /// Emit a curved, gently arched `3 × 2` botanical needle-frond spray card (`12` indices)
    /// so grazing sunlight, normal maps, and silhouettes read lush and organic from every angle!
    #[allow(clippy::too_many_arguments)]
    fn push_arched_spray(
        &mut self,
        root: Vec3,
        out_dir: Vec3,
        up_hint: Vec3,
        length: f32,
        width: f32,
        droop: f32,
        arch_lift: f32,
        roll_rad: f32,
        col_base: [f32; 4],
        col_tip: [f32; 4],
    ) {
        let out = out_dir.normalize_or_zero();
        let right0 = out.cross(up_hint).normalize_or_zero();
        let up0 = right0.cross(out).normalize_or_zero();
        let (sr, cr) = roll_rad.sin_cos();
        let right = (right0 * cr + up0 * sr).normalize_or_zero();
        let up = (up0 * cr - right0 * sr).normalize_or_zero();

        let base_i = self.positions.len() as u32;
        for (row, &t) in [0.0_f32, 0.50, 1.0].iter().enumerate() {
            // Classic spruce bough curve: gentle downward droop then upturned ski-tip lift
            let bow = 4.0 * t * (1.0 - t);
            let y_curve = droop * t * t + arch_lift * bow;
            let c = root + out * (length * t) + up * y_curve;
            let w_t = width * (0.86 + 0.24 * bow);
            let col = [
                col_base[0] + (col_tip[0] - col_base[0]) * t,
                col_base[1] + (col_tip[1] - col_base[1]) * t,
                col_base[2] + (col_tip[2] - col_base[2]) * t,
                1.0,
            ];
            for &side in &[-1.0_f32, 1.0] {
                let cup = -0.10 * width * (1.0 - 0.3 * t);
                let p = c + right * (side * w_t * 0.5) + up * cup;
                let n = (up + right * (side * 0.22) + out * (0.15 * t)).normalize_or_zero();
                self.positions.push(p.to_array());
                self.normals.push(n.to_array());
                self.uvs.push([if side < 0.0 { 0.0 } else { 1.0 }, 1.0 - t]);
                self.colors.push(col);
            }
            let _ = row;
        }
        self.indices.extend_from_slice(&[
            base_i,
            base_i + 1,
            base_i + 3,
            base_i,
            base_i + 3,
            base_i + 2,
            base_i + 2,
            base_i + 3,
            base_i + 5,
            base_i + 2,
            base_i + 5,
            base_i + 4,
        ]);
    }

    fn finish(self) -> Option<Mesh> {
        if self.indices.is_empty() {
            return None;
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        mesh.insert_indices(Indices::U32(self.indices));
        let _ = mesh.generate_tangents();
        Some(mesh)
    }
}

/// `v37` Botanical Branched Alpine Forest Mesh Builder — completely retires blocky stacked cones!
///
/// Builds 3 GPU-batched high-craft botanical meshes for any forest slice:
/// 1. `bark`: furrowed, root-flared, gently leaning 3D trunks + 16–24 sweeping woody structural boughs.
/// 2. `foliage`: Fibonacci golden-angle (`137.5°`) feathered alpha-cutout 1K needle-bough spray fans
///    (deep emerald *Picea abies* spruce & radiant autumn *Larix decidua* golden larch) with
///    vertical X-cross volume blades, organic sky-glimpse gaps & delicate feathered spire tips.
/// 3. `snow_foliage`: snow-laden upper bough sprays draping naturally over windward/upper tiers!
fn build_botanical_alpine_forest_meshes(
    trees: &[(Vec3, f32, bool, bool)],
    wind_sculpted_krummholz: bool,
) -> (Option<Mesh>, Option<Mesh>, Option<Mesh>) {
    let mut bark = BotanicalMeshBuf::default();
    let mut foliage = BotanicalMeshBuf::default();
    let mut snow_foliage = BotanicalMeshBuf::default();

    const GOLDEN_ANGLE: f32 = 2.399_963_2; // 137.508 deg Fibonacci phyllotaxis!

    for (ti, &(origin, height, is_golden_larch, snow_dusted)) in trees.iter().enumerate() {
        let seed = ti as f32 * 1.73 + origin.x * 0.19 - origin.z * 0.23;
        let lean_scale = if wind_sculpted_krummholz { 0.22 } else { 0.055 };
        let lean_x = (seed.sin() * 0.6 + if wind_sculpted_krummholz { 0.75 } else { 0.0 })
            * height
            * lean_scale;
        let lean_z = (seed * 1.37).cos() * height * lean_scale * 0.7;
        let base_r = height
            * if wind_sculpted_krummholz {
                0.044
            } else {
                0.033
            };

        // 1. Organically curved, root-flared 8-sided main bark trunk
        let trunk_pt = |f: f32| -> Vec3 {
            let bend = f * f;
            let s_wiggle = (f * PI * 1.5 + seed).sin()
                * height
                * if wind_sculpted_krummholz { 0.04 } else { 0.014 };
            origin + Vec3::new(lean_x * bend + s_wiggle, height * f, lean_z * bend)
        };
        let trunk_rings = [
            (origin - Vec3::Y * 0.22, base_r * 1.62),
            (trunk_pt(0.05), base_r * 1.24),
            (trunk_pt(0.22), base_r * 0.86),
            (trunk_pt(0.46), base_r * 0.58),
            (trunk_pt(0.72), base_r * 0.30),
            (trunk_pt(0.95), base_r * 0.09),
            (trunk_pt(1.01), base_r * 0.025),
        ];
        let bark_tint = if is_golden_larch {
            [0.86, 0.76, 0.68, 1.0]
        } else {
            [0.74, 0.66, 0.60, 1.0]
        };
        bark.push_tube(&trunk_rings, 7, seed, bark_tint);

        // Report 60 backlit translucent canopy calibration: luminous golden-honey larch & sunlit emerald spruce!
        let (col_inner, col_outer) = if is_golden_larch {
            ([0.92, 0.62, 0.16, 1.0], [1.36, 1.04, 0.30, 1.0])
        } else {
            ([0.26, 0.46, 0.28, 1.0], [0.48, 0.76, 0.44, 1.0])
        };
        let (snow_inner, snow_outer) = if is_golden_larch {
            ([0.92, 0.80, 0.56, 1.0], [1.14, 1.08, 0.96, 1.0])
        } else {
            ([0.52, 0.66, 0.58, 1.0], [0.96, 1.02, 1.06, 1.0])
        };

        // 2. Bare lower weathered deadwood branch stubs on tall mature timberline conifers
        if !wind_sculpted_krummholz && height >= 5.8 {
            for s_idx in 0..3usize {
                let sf = 0.13 + s_idx as f32 * 0.042;
                let a = seed + s_idx as f32 * GOLDEN_ANGLE * 1.3;
                let dir = Vec3::new(a.cos(), -0.22, a.sin()).normalize();
                let p0 = trunk_pt(sf);
                let p1 = p0 + dir * (height * 0.085);
                let p2 = p1 + (dir + Vec3::new(0.0, -0.15, 0.0)) * (height * 0.055);
                bark.push_tube(
                    &[
                        (p0, base_r * 0.28),
                        (p1, base_r * 0.16),
                        (p2, base_r * 0.06),
                    ],
                    4,
                    a,
                    [0.62, 0.56, 0.52, 1.0],
                );
            }
        }

        // 3. Sweeping 3D Structural Boughs + Multi-Angle Feathered Needle Fronds (Fibonacci spiral!)
        let bough_count = if wind_sculpted_krummholz {
            20usize
        } else {
            28usize
        };
        let crown_start = if wind_sculpted_krummholz { 0.16 } else { 0.20 };
        let crown_end = 0.94_f32;
        let max_radius = height * if wind_sculpted_krummholz { 0.42 } else { 0.30 };

        for bi in 0..bough_count {
            let u = bi as f32 / (bough_count - 1).max(1) as f32;
            let h_frac = crown_start + u * (crown_end - crown_start);
            // Asymmetric organic crown profile (broad bowed skirt at bottom, graceful spire taper at top!)
            let profile = (1.0 - u).powf(0.84) * (0.88 + 0.24 * (u * PI).sin());
            let jitter = 0.84 + 0.30 * ((seed + bi as f32 * 3.17).sin() * 0.5 + 0.5);
            let mut yaw = seed + bi as f32 * GOLDEN_ANGLE + ((bi as f32 * 1.9).sin() * 0.18);
            // High-altitude krummholz flags strongly downwind (+X) from relentless alpine gales!
            let wind_reach = if wind_sculpted_krummholz {
                let lee_bias = yaw.cos() * 0.36;
                yaw += (seed + bi as f32).sin() * 0.12;
                (1.0 + lee_bias).clamp(0.55, 1.38)
            } else {
                1.0
            };

            let bough_len = (max_radius * profile * jitter * wind_reach).max(height * 0.055);
            let radial = Vec3::new(yaw.cos(), 0.0, yaw.sin());
            let p_root = trunk_pt(h_frac);
            // Lower boughs sweep steeply down under winter snow load then curl gracefully upward at tip;
            // upper boughs lift skyward at +15..+35 deg!
            let sag_mid = height * (-0.068 * (1.0 - u) + 0.032 * u);
            let tip_lift = height * (-0.030 * (1.0 - u) + 0.075 * u);
            let p_mid = p_root + radial * (bough_len * 0.56) + Vec3::Y * sag_mid;
            let p_tip = p_root + radial * bough_len + Vec3::Y * tip_lift;

            // Emit visible 3D woody limb inside crown (lower & mid boughs clearly read through needle gaps!)
            if bough_len > height * 0.09 {
                let r_b = base_r * (0.34 - 0.22 * u).max(0.08);
                bark.push_tube(
                    &[(p_root, r_b), (p_mid, r_b * 0.58), (p_tip, r_b * 0.18)],
                    4,
                    yaw,
                    bark_tint,
                );
            }

            // Pick target mesh: snow-laden upper/outer fronds for snow-dusted trees vs pure green/gold!
            let use_snow_upper =
                snow_dusted && (u >= 0.38 || (wind_sculpted_krummholz && u >= 0.20));
            let bough_dir = (p_tip - p_root).normalize_or_zero();
            let side_dir = Vec3::Y.cross(bough_dir).normalize_or_zero();
            let frond_len = (bough_len * 0.86).clamp(0.45, 2.35);
            let frond_w = (frond_len * 0.78).clamp(0.42, 1.75);

            // (a) Main sweeping horizontal needle drape along the limb
            let (ci_m, co_m, target_main) = if use_snow_upper {
                (snow_inner, snow_outer, &mut snow_foliage)
            } else {
                (col_inner, col_outer, &mut foliage)
            };
            target_main.push_arched_spray(
                p_root.lerp(p_mid, 0.32),
                bough_dir,
                Vec3::Y,
                frond_len * 1.12,
                frond_w * 1.06,
                -0.16 * frond_len * (1.0 - 0.7 * u),
                0.12 * frond_len,
                ((bi as f32 * 2.1).sin()) * 0.22,
                ci_m,
                co_m,
            );

            // (b) Left & right flanking side branchlet plumes (splayed ±38 deg for natural broad fan)
            for &side_sign in &[-1.0_f32, 1.0] {
                let fl_dir = (bough_dir * 0.78
                    + side_dir * (side_sign * 0.62)
                    + Vec3::Y * (0.08 - 0.14 * (1.0 - u)))
                    .normalize_or_zero();
                let fl_roll = side_sign * (0.36 + 0.15 * (1.0 - u));
                // Keep lower underside flank dark emerald even on snow-dusted trees for crisp contrast!
                let (ci_f, co_f, target_fl) = if use_snow_upper && side_sign > 0.0 && u > 0.52 {
                    (snow_inner, snow_outer, &mut snow_foliage)
                } else {
                    (col_inner, col_outer, &mut foliage)
                };
                target_fl.push_arched_spray(
                    p_root.lerp(p_mid, 0.62),
                    fl_dir,
                    Vec3::Y,
                    frond_len * 0.80,
                    frond_w * 0.84,
                    -0.14 * frond_len * (1.0 - 0.5 * u),
                    0.09 * frond_len,
                    fl_roll,
                    ci_f,
                    co_f,
                );
            }

            // (c) Vertical X-cross volume blade (tilted 62 deg) so the bough NEVER reads paper-flat edge-on!
            let (ci_v, co_v, target_v) = if use_snow_upper && u > 0.62 {
                (snow_inner, snow_outer, &mut snow_foliage)
            } else {
                (col_inner, col_outer, &mut foliage)
            };
            target_v.push_arched_spray(
                p_root.lerp(p_mid, 0.45),
                (bough_dir + Vec3::Y * 0.14).normalize_or_zero(),
                Vec3::Y,
                frond_len * 0.92,
                frond_w * 0.74,
                -0.10 * frond_len,
                0.08 * frond_len,
                if bi.is_multiple_of(2) { 1.08 } else { -1.08 },
                ci_v,
                co_v,
            );
        }

        // 4. Delicate feathered vertical spire leader tufts crowning the apex (`h = 0.88..1.04 * height`)
        let apex_base = trunk_pt(0.89);
        let leader_h = height * 0.16;
        let leader_w = height * 0.11;
        let (ci_top, co_top, target_top) = if snow_dusted {
            (snow_inner, snow_outer, &mut snow_foliage)
        } else {
            (col_inner, col_outer, &mut foliage)
        };
        for li in 0..3usize {
            let a = seed + li as f32 * (TAU / 3.0);
            let dir = Vec3::new(a.cos() * 0.24, 0.97, a.sin() * 0.24).normalize();
            target_top.push_arched_spray(
                apex_base - Vec3::Y * (leader_h * 0.12),
                dir,
                Vec3::new(-a.sin(), 0.0, a.cos()),
                leader_h,
                leader_w,
                0.0,
                0.03 * leader_h,
                0.0,
                ci_top,
                co_top,
            );
        }
    }

    (bark.finish(), foliage.finish(), snow_foliage.finish())
}

/// Spawn a complete `v37` botanical branched alpine conifer grove (3 GPU-batched PBR draw calls:
/// furrowed bark trunks/limbs + alpha-cutout translucent needle sprays + snow-laden upper boughs).
#[allow(clippy::too_many_arguments)]
fn spawn_botanical_alpine_forest(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    root: Entity,
    name_prefix: &str,
    trees: &[(Vec3, f32, bool, bool)],
    wind_sculpted_krummholz: bool,
) {
    let (bark_mesh, foliage_mesh, snow_mesh) =
        build_botanical_alpine_forest_meshes(trees, wind_sculpted_krummholz);

    if let Some(m) = bark_mesh {
        let bark_mat = load_alpine_bark_material(asset_server, materials);
        commands.spawn((
            Name::new(format!("{name_prefix}_Bark")),
            Mesh3d(meshes.add(m)),
            MeshMaterial3d(bark_mat),
            Transform::IDENTITY,
            ChildOf(root),
        ));
    }
    if let Some(m) = foliage_mesh {
        let fol_mat = load_alpine_conifer_spray_material(
            asset_server,
            materials,
            "alpine-conifer-spray",
            0.44,
        );
        commands.spawn((
            Name::new(format!("{name_prefix}_Foliage")),
            Mesh3d(meshes.add(m)),
            MeshMaterial3d(fol_mat),
            Transform::IDENTITY,
            ChildOf(root),
        ));
    }
    if let Some(m) = snow_mesh {
        let snow_mat = load_alpine_conifer_spray_material(
            asset_server,
            materials,
            "alpine-conifer-snow-spray",
            0.32,
        );
        commands.spawn((
            Name::new(format!("{name_prefix}_SnowFoliage")),
            Mesh3d(meshes.add(m)),
            MeshMaterial3d(snow_mat),
            Transform::IDENTITY,
            ChildOf(root),
        ));
    }
}

/// Sweep a mathematically exact smooth hyperboloid concrete cooling tower shell using
/// `worldgen::digital_twin_compiler::cooling_tower_radius_at_z()` with dense 1K formwork UVs + tangents.
fn build_hyperboloid_tower_mesh(bp: &PublicNuclearBlueprintSpec, scale: f32) -> Mesh {
    let segs = 32usize;
    let rings = 18usize;
    let mut positions = Vec::with_capacity((rings + 1) * (segs + 1));
    let mut normals = Vec::with_capacity((rings + 1) * (segs + 1));
    let mut uvs = Vec::with_capacity((rings + 1) * (segs + 1));
    let mut indices = Vec::with_capacity(rings * segs * 6);

    let z_min = bp.cooling_tower_height_m * 0.11;
    let z_max = bp.cooling_tower_height_m;
    for r in 0..=rings {
        let v = r as f32 / rings as f32;
        let z_m = z_min + v * (z_max - z_min);
        let rad = cooling_tower_radius_at_z(bp, z_m) * scale;
        let rad_n = cooling_tower_radius_at_z(bp, (z_m + 1.0).min(z_max)) * scale;
        let dr_dz = (rad_n - rad) / scale.max(1e-4);
        let y = z_m * scale;
        for s in 0..=segs {
            let u = s as f32 / segs as f32;
            let a = u * TAU;
            let (sa, ca) = a.sin_cos();
            positions.push([rad * sa, y, rad * ca]);
            normals.push(Vec3::new(sa, -dr_dz * 0.5, ca).normalize().to_array());
            uvs.push([u * 7.0, v * 4.5]);
        }
    }
    let stride = (segs + 1) as u32;
    for r in 0..rings as u32 {
        for s in 0..segs as u32 {
            let a = r * stride + s;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            indices.extend_from_slice(&[a, b, c, b, d, c]);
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
    let _ = mesh.generate_tangents();
    mesh
}

/// Build a smooth prestressed concrete nuclear reactor containment cylinder + hemispherical dome
/// with generated tangent space for `weathered-formwork-concrete` 1K normal/ARM detail.
fn build_containment_dome_mesh(radius: f32, cyl_h: f32) -> Mesh {
    let segs = 32usize;
    let dome_rings = 12usize;
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();

    let total_rings = 2 + dome_rings;
    for r in 0..=total_rings {
        let (y, rad, ny, nr) = if r == 0 {
            (0.0, radius, 0.0, 1.0)
        } else if r == 1 {
            (cyl_h, radius, 0.0, 1.0)
        } else {
            let phi = ((r - 1) as f32 / dome_rings as f32) * FRAC_PI_2;
            (
                cyl_h + radius * phi.sin(),
                radius * phi.cos(),
                phi.sin(),
                phi.cos(),
            )
        };
        let v = r as f32 / total_rings as f32;
        for s in 0..=segs {
            let u = s as f32 / segs as f32;
            let a = u * TAU;
            let (sa, ca) = a.sin_cos();
            positions.push([rad * sa, y, rad * ca]);
            normals.push(Vec3::new(nr * sa, ny, nr * ca).normalize().to_array());
            uvs.push([u * 5.0, v * 3.0]);
        }
    }
    let stride = (segs + 1) as u32;
    for r in 0..total_rings as u32 {
        for s in 0..segs as u32 {
            let a = r * stride + s;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            indices.extend_from_slice(&[a, b, c, b, d, c]);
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
    let _ = mesh.generate_tangents();
    mesh
}

// ============================================================================
// SCENE 1: `--visit alpine-pilgrim` — HIGH-ALTITUDE STONE PILGRIM COMPOUND & ORDEAL RIDGE
// ============================================================================

pub(super) fn build_alpine_pilgrim_scene(
    archviz: bool,
) -> (Batch, Batch, Vec<(Vec3, f32, [f32; 3])>) {
    let mut batch = Batch::default();
    let mut bulbs = Batch::default();
    let mut lights = Vec::new();

    let alpine_stone = color([0.62, 0.61, 0.60], 1.0);
    let stone_dark = color([0.40, 0.41, 0.44], 1.0);
    let slate_roof = color([0.24, 0.27, 0.32], 1.0);
    let snow_drift = color([0.94, 0.96, 1.0], 1.0);
    let cedar_weathered = color([0.52, 0.36, 0.23], 1.0);
    let bronze_bell = color([0.82, 0.64, 0.28], 1.0);
    let iron_piton = color([0.22, 0.24, 0.28], 1.0);
    let rope_gold = color([0.90, 0.66, 0.24], 1.0);
    let hearth_amber = color([1.0, 0.74, 0.32], 1.0);

    // 1. Sub-foundation stone bedrock plinth (covered cleanly above by the sculpted 1K snow/granite skirt!)
    batch.surface_box(
        Vec3::new(0.0, -0.52, 0.0),
        Vec3::new(26.0, 0.90, 22.0),
        stone_dark,
        Surface::TowerDressedStone,
    );
    // Upper dressed-stone sanctuary terrace (`x = -2.2..+7.6, z = -3.0..-10.6, top y = +2.10 m`)
    batch.surface_box(
        Vec3::new(2.70, 1.05, -6.80),
        Vec3::new(10.0, 2.10, 7.80),
        alpine_stone,
        Surface::TowerDressedStone,
    );
    // Carved stone balustrade parapet lip bordering the sanctuary terrace
    batch.surface_box(
        Vec3::new(2.70, 2.16, -2.96),
        Vec3::new(9.8, 0.16, 0.42),
        snow_drift,
        Surface::TowerDressedStone,
    );

    // 2. THE MOUNTAINEERING CLIMBING ORDEAL TRAIL (Stepped dry-stone switchbacks climbing from SW spur!)
    for step in 0..16usize {
        let frac = step as f32 / 15.0;
        let sx = -7.2 + frac * 6.2 + (frac * PI * 1.4).sin() * 0.95;
        let sz = 5.4 - frac * 8.2;
        let sy = 0.18 + frac * 1.92;
        batch.surface_box(
            Vec3::new(sx, sy * 0.5, sz),
            Vec3::new(2.35, sy, 1.05),
            if step % 3 == 0 {
                stone_dark
            } else {
                alpine_stone
            },
            Surface::TowerDressedStone,
        );
    }

    // 6 Stacked Alpine Stone Trail Cairns + Steel Pitons + Tensioned Fixed Climbing Rope!
    let cairns = [
        Vec3::new(-5.8, 0.34, 4.4),
        Vec3::new(-4.1, 0.76, 2.3),
        Vec3::new(-2.8, 1.20, 0.4),
        Vec3::new(-2.2, 1.64, -1.4),
        Vec3::new(-1.3, 2.10, -3.1),
        Vec3::new(0.8, 2.10, -3.2),
    ];
    for (ci, c) in cairns.iter().enumerate() {
        for tier in 0..4usize {
            let s = 0.52 - tier as f32 * 0.10;
            batch.surface_box(
                Vec3::new(c.x, c.y + 0.10 + tier as f32 * 0.16, c.z),
                Vec3::new(s, 0.16, s * 0.92),
                if tier % 2 == 0 {
                    alpine_stone
                } else {
                    stone_dark
                },
                Surface::TowerDressedStone,
            );
        }
        if ci < 5 {
            batch.surface_box(
                Vec3::new(c.x + 0.55, c.y + 0.52, c.z),
                Vec3::new(0.06, 1.04, 0.06),
                iron_piton,
                Surface::Sheet,
            );
            if ci < 4 {
                let p0 = Vec3::new(c.x + 0.55, c.y + 0.92, c.z);
                let next = cairns[ci + 1];
                let p1 = Vec3::new(next.x + 0.55, next.y + 0.92, next.z);
                let mid = (p0 + p1) * 0.5;
                let dir = p1 - p0;
                let len = dir.length();
                let rot = Quat::from_rotation_arc(Vec3::X, dir.normalize_or(Vec3::X));
                batch.surface_oriented_box(
                    mid,
                    Vec3::new(len, 0.045, 0.045),
                    rot,
                    rope_gold,
                    Surface::Oak,
                );
            }
        }
    }

    // Climber's Bivouac Rest Ledge (`x = -4.2, y = 0.85, z = 1.6`) — Pack, Steel Ice Axe & Warm Lantern!
    batch.surface_box(
        Vec3::new(-4.85, 1.08, 1.75),
        Vec3::new(0.46, 0.58, 0.30),
        color([0.74, 0.24, 0.16], 1.0),
        Surface::CinemaCloth,
    );
    batch.surface_oriented_box(
        Vec3::new(-4.25, 1.24, 1.85),
        Vec3::new(0.045, 0.78, 0.045),
        Quat::from_rotation_z(-0.24),
        iron_piton,
        Surface::Sheet,
    );
    batch.surface_oriented_box(
        Vec3::new(-4.33, 1.60, 1.85),
        Vec3::new(0.32, 0.055, 0.04),
        Quat::from_rotation_z(-0.18),
        color([0.82, 0.86, 0.92], 1.0),
        Surface::Sheet,
    );
    bulbs.box_at(
        Vec3::new(-3.82, 1.04, 1.60),
        Vec3::new(0.16, 0.22, 0.16),
        hearth_amber,
    );
    lights.push((Vec3::new(-3.82, 1.35, 1.65), 950_000.0, [1.0, 0.76, 0.38]));

    // Carved Granite Ordeal Trailhead Tablet
    batch.surface_box(
        Vec3::new(-0.85, 1.78, 0.35),
        Vec3::new(0.24, 1.25, 0.24),
        stone_dark,
        Surface::TowerDressedStone,
    );
    batch.add_sign(DiegeticSign::new(
        Vec3::new(-0.85, 2.25, 0.50),
        Quat::from_rotation_y(-0.28),
        2.35,
        0.58,
        SignStyle::CarvedStone,
        [
            "ORDEAL RIDGE  -  3,320M ICE COULOIR",
            "CRAMPONS, ICE AXE & FIXED LINE | SPO2 86%",
        ],
    ));

    // 3. HIGH-ALTITUDE STONE PILGRIM COMPOUND (`SIA 261`, `y_floor = +2.10 m`)
    let yc = 2.10_f32;
    batch.surface_box(
        Vec3::new(2.85, yc + 1.95, -7.25),
        Vec3::new(6.80, 3.90, 4.60),
        alpine_stone,
        Surface::TowerDressedStone,
    );
    // Heavy Upslope Stone Avalanche-Deflection Wedge (`SIA 261`)
    batch.surface_oriented_box(
        Vec3::new(2.85, yc + 1.85, -9.85),
        Vec3::new(4.80, 3.60, 2.20),
        Quat::from_rotation_y(FRAC_PI_2 * 0.5),
        stone_dark,
        Surface::TowerDressedStone,
    );
    if archviz {
        batch.surface_oriented_box(
            Vec3::new(2.85, yc + 4.95, -6.10),
            Vec3::new(7.45, 0.24, 3.65),
            Quat::from_rotation_x(0.74),
            slate_roof,
            Surface::Slate,
        );
        batch.surface_oriented_box(
            Vec3::new(2.85, yc + 4.95, -8.40),
            Vec3::new(7.45, 0.24, 3.65),
            Quat::from_rotation_x(-0.74),
            slate_roof,
            Surface::Slate,
        );
        batch.surface_box(
            Vec3::new(2.85, yc + 6.18, -7.25),
            Vec3::new(7.30, 0.24, 0.68),
            snow_drift,
            Surface::TowerDressedStone,
        );
        batch.surface_box(
            Vec3::new(4.95, yc + 6.45, -6.65),
            Vec3::new(0.88, 2.20, 0.88),
            stone_dark,
            Surface::TowerDressedStone,
        );
    }

    // Warm Glowing Timber-Framed Sanctuary Hearth Windows (`2700K` amber beacon!)
    for wx in [0.95_f32, 2.85, 4.75] {
        batch.surface_box(
            Vec3::new(wx, yc + 2.05, -4.92),
            Vec3::new(1.18, 1.56, 0.16),
            cedar_weathered,
            Surface::Oak,
        );
        bulbs.box_at(
            Vec3::new(wx, yc + 2.05, -4.88),
            Vec3::new(0.92, 1.30, 0.12),
            hearth_amber,
        );
    }
    // Cantilevered Cedar Pilgrim Viewing Gallery
    batch.surface_box(
        Vec3::new(2.85, yc + 0.18, -4.15),
        Vec3::new(7.20, 0.22, 1.55),
        cedar_weathered,
        Surface::Oak,
    );
    batch.surface_box(
        Vec3::new(2.85, yc + 1.05, -3.42),
        Vec3::new(7.20, 0.08, 0.09),
        cedar_weathered,
        Surface::Oak,
    );
    for px in [-0.55_f32, 0.85, 2.25, 3.65, 5.05, 6.25] {
        batch.surface_box(
            Vec3::new(px, yc + 0.62, -3.42),
            Vec3::new(0.09, 0.86, 0.09),
            cedar_weathered,
            Surface::Oak,
        );
    }

    // Slender Alpine Stone Bell-Tower *Campanile*
    batch.surface_box(
        Vec3::new(-1.35, yc + 3.45, -6.85),
        Vec3::new(2.15, 6.90, 2.15),
        alpine_stone,
        Surface::TowerDressedStone,
    );
    for &(bx, bz) in &[
        (-2.15_f32, -7.65_f32),
        (-0.55, -7.65),
        (-2.15, -6.05),
        (-0.55, -6.05),
    ] {
        batch.surface_box(
            Vec3::new(bx, yc + 7.55, bz),
            Vec3::new(0.32, 1.45, 0.32),
            stone_dark,
            Surface::TowerDressedStone,
        );
    }
    batch.surface_box(
        Vec3::new(-1.35, yc + 7.65, -6.85),
        Vec3::new(0.68, 0.78, 0.68),
        bronze_bell,
        Surface::Sheet,
    );
    batch.surface_box(
        Vec3::new(-1.35, yc + 8.55, -6.85),
        Vec3::new(2.45, 0.42, 2.45),
        slate_roof,
        Surface::Slate,
    );
    batch.surface_box(
        Vec3::new(-1.35, yc + 9.20, -6.85),
        Vec3::new(1.55, 0.92, 1.55),
        slate_roof,
        Surface::Slate,
    );
    batch.surface_box(
        Vec3::new(-1.35, yc + 9.95, -6.85),
        Vec3::new(0.65, 0.72, 0.65),
        snow_drift,
        Surface::TowerDressedStone,
    );

    // Outdoor Courtyard Sanctuary Stone Hearth Firepit, Furnished Refuge Terrace & Monument Plaque
    batch.surface_box(
        Vec3::new(1.55, yc + 0.24, -4.25),
        Vec3::new(1.05, 0.42, 1.05),
        stone_dark,
        Surface::TowerDressedStone,
    );
    bulbs.box_at(
        Vec3::new(1.55, yc + 0.46, -4.25),
        Vec3::new(0.62, 0.14, 0.62),
        hearth_amber,
    );
    // `v35` Alpine Refuge Terrace Furnishing: timber rest bench, stacked birch firewood crate,
    // hearthside mountain tea carafe, stoneware mug & storm lantern (`y = 2.10 m` deck!)
    add_prop_glb(
        &mut batch,
        "kits/models/park126-bench-timber.glb",
        Vec3::new(2.75, yc, -4.22),
        -FRAC_PI_2,
        1.32,
    );
    add_prop_glb(
        &mut batch,
        "kits/models/market162-produce-crate.glb",
        Vec3::new(-0.18, yc, -4.42),
        0.14,
        0.92,
    );
    for (li, &(lx, ly, lz)) in [
        (-0.28_f32, yc + 0.26, -4.42_f32),
        (-0.14, yc + 0.26, -4.40),
        (-0.21, yc + 0.34, -4.41),
    ]
    .iter()
    .enumerate()
    {
        batch.surface_oriented_box(
            Vec3::new(lx, ly, lz),
            Vec3::new(0.085, 0.085, 0.42),
            Quat::from_rotation_y(0.14 + li as f32 * 0.06),
            cedar_weathered,
            Surface::Oak,
        );
    }
    add_prop_glb(
        &mut batch,
        "kits/models/service-carafe.glb",
        Vec3::new(1.90, yc + 0.45, -3.90),
        0.42,
        0.74,
    );
    add_prop_glb(
        &mut batch,
        "kits/models/pottery-mug-ochre.glb",
        Vec3::new(1.66, yc + 0.45, -3.86),
        -0.35,
        0.62,
    );
    add_prop_glb(
        &mut batch,
        "kits/models/survey-lamp.glb",
        Vec3::new(-3.82, 0.72, 1.60),
        0.25,
        0.66,
    );
    batch.add_sign(DiegeticSign::new(
        Vec3::new(2.85, yc + 3.45, -4.88),
        Quat::IDENTITY,
        4.45,
        0.64,
        SignStyle::CarvedStone,
        [
            "SANCTUARY OF THE HIGH PASS  -  3,680M",
            "SIA 261 SNOW LOAD 6.2 KN/M2 | WARM HEARTH & REFUGE",
        ],
    ));

    for mx in [-2.20_f32, 2.40] {
        batch.surface_box(
            Vec3::new(mx, yc + 1.85, -3.35),
            Vec3::new(0.11, 3.70, 0.11),
            cedar_weathered,
            Surface::Oak,
        );
    }

    lights.push((
        Vec3::new(2.85, yc + 2.85, -3.55),
        2_200_000.0,
        [1.0, 0.78, 0.42],
    ));
    lights.push((
        Vec3::new(-1.35, yc + 7.45, -6.20),
        1_150_000.0,
        [1.0, 0.82, 0.48],
    ));
    lights.push((
        Vec3::new(1.55, yc + 1.25, -4.05),
        1_350_000.0,
        [1.0, 0.70, 0.30],
    ));

    (batch, bulbs, lights)
}

pub(super) fn spawn_alpine_pilgrim_extras(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    anim_graphs: Option<&mut Assets<AnimationGraph>>,
    root: Entity,
    archviz: bool,
) {
    // 1. Continuous Sculpted 1K-PBR Sastrugi Snow & Glacial Ice Couloir Foreground Terrain!
    let snow_mat = load_tiled_pbr_material(
        asset_server,
        materials,
        "alpine-neve-snow",
        Color::WHITE,
        false,
    );
    commands.spawn((
        Name::new("AlpineForegroundSnowAndCouloir"),
        Mesh3d(meshes.add(build_alpine_snow_and_couloir_mesh())),
        MeshMaterial3d(snow_mat),
        Transform::IDENTITY,
        ChildOf(root),
    ));

    // 2. Sculpted 1K-PBR Fractured Granite Scree Erratic Boulders flanking the ordeal spur!
    let granite_mat = load_tiled_pbr_material(
        asset_server,
        materials,
        "alpine-granite-cliff",
        Color::WHITE,
        false,
    );
    // 2. Report 54 Phase 1 Offline 6-DoF Settled Granite Scree Erratics & Expedition Crates
    //    (dropped onto exact analytic snow/couloir terrain at scene build -> 0.000 ms live cost!)
    let boulder_specs = [
        (
            Vec3::new(2.8, 0.0, 4.2),
            Vec3::new(1.28, 0.72, 1.05),
            1.1_f32,
            [0.42, 0.44, 0.48, 1.0],
        ),
        (
            Vec3::new(6.4, 0.0, 2.2),
            Vec3::new(1.75, 1.08, 1.42),
            2.4,
            [0.38, 0.40, 0.44, 1.0],
        ),
        (
            Vec3::new(-1.8, 0.0, 5.1),
            Vec3::new(1.15, 0.62, 0.92),
            3.7,
            [0.45, 0.47, 0.52, 1.0],
        ),
        (
            Vec3::new(8.2, 0.0, -2.4),
            Vec3::new(1.92, 1.20, 1.58),
            5.2,
            [0.40, 0.42, 0.46, 1.0],
        ),
        (
            Vec3::new(-7.4, 0.0, 0.8),
            Vec3::new(1.52, 0.96, 1.28),
            6.5,
            [0.44, 0.48, 0.54, 1.0],
        ),
        (
            Vec3::new(-9.0, 0.0, -3.6),
            Vec3::new(1.82, 1.18, 1.48),
            7.8,
            [0.40, 0.44, 0.50, 1.0],
        ),
        (
            Vec3::new(4.1, 0.0, -0.4),
            Vec3::new(0.95, 0.52, 0.86),
            9.1,
            [0.46, 0.48, 0.52, 1.0],
        ),
    ];
    let boulder_inputs: Vec<SettlingPropInput> = boulder_specs
        .iter()
        .enumerate()
        .map(|(i, &(p, rad, seed, _))| SettlingPropInput {
            id: i as u32,
            pos: [
                p.x,
                alpine_snow_terrain_height(p.x, p.z) + rad.y + 0.45,
                p.z,
            ],
            half_extents: [rad.x * 0.65, rad.y * 0.52, rad.z * 0.65],
            yaw_rad: seed,
            mass_kg: 480.0,
        })
        .collect();
    let (settled_boulders, _) = settle_slope_props(
        &boulder_inputs,
        alpine_snow_terrain_height,
        alpine_snow_terrain_normal,
        75,
    );
    let scree_boulders: Vec<(Vec3, Vec3, f32, [f32; 4])> = boulder_specs
        .iter()
        .zip(settled_boulders.iter())
        .map(|(&(_, rad, seed, col), pose)| {
            // Embed erratic base ~24% into snowdrift so granite anchors organically with zero float!
            let center = Vec3::new(pose.pos[0], pose.pos[1] - rad.y * 0.24, pose.pos[2]);
            (center, rad, seed, col)
        })
        .collect();
    commands.spawn((
        Name::new("AlpineGraniteScreeBoulders"),
        Mesh3d(meshes.add(build_sculpted_boulders_mesh(&scree_boulders))),
        MeshMaterial3d(granite_mat.clone()),
        Transform::IDENTITY,
        ChildOf(root),
    ));

    // Phase 1 Settled Expedition Supply Crates conforming organically to the sloped snow trailhead!
    let crate_inputs = [
        SettlingPropInput {
            id: 101,
            pos: [1.55, alpine_snow_terrain_height(1.55, 2.75) + 0.65, 2.75],
            half_extents: [0.34, 0.24, 0.26],
            yaw_rad: 0.34,
            mass_kg: 38.0,
        },
        SettlingPropInput {
            id: 102,
            pos: [2.28, alpine_snow_terrain_height(2.28, 2.38) + 0.65, 2.38],
            half_extents: [0.28, 0.20, 0.24],
            yaw_rad: -0.48,
            mass_kg: 26.0,
        },
        SettlingPropInput {
            id: 103,
            pos: [-2.65, alpine_snow_terrain_height(-2.65, 3.85) + 0.65, 3.85],
            half_extents: [0.32, 0.22, 0.25],
            yaw_rad: 0.62,
            mass_kg: 32.0,
        },
    ];
    let (settled_crates, _) = settle_slope_props(
        &crate_inputs,
        alpine_snow_terrain_height,
        alpine_snow_terrain_normal,
        80,
    );
    let crate_mat = load_tiled_pbr_material(
        asset_server,
        materials,
        "upper-strip-oak",
        Color::srgb(0.68, 0.54, 0.38),
        false,
    );
    for (ci, (inp, pose)) in crate_inputs.iter().zip(settled_crates.iter()).enumerate() {
        let size = Vec3::new(
            inp.half_extents[0] * 2.0,
            inp.half_extents[1] * 2.0,
            inp.half_extents[2] * 2.0,
        );
        commands.spawn((
            Name::new(format!("AlpineSettledSupplyCrate_{}", ci + 1)),
            Mesh3d(meshes.add(build_tiled_box_mesh(size, 0.85))),
            MeshMaterial3d(crate_mat.clone()),
            Transform::from_translation(Vec3::from_array(pose.pos)).with_rotation(Quat::from_xyzw(
                pose.rot_xyzw[0],
                pose.rot_xyzw[1],
                pose.rot_xyzw[2],
                pose.rot_xyzw[3],
            )),
            ChildOf(root),
        ));
    }

    // 3. Soaring 34-meter 1K-PBR Normal-Mapped Alpine Granite Peak Massif + 1.08 km Layered Horizon Ring & Textured Krummholz Trees!
    if archviz {
        let massif = build_alpine_massif_mesh(0.0, -14.0, 74.0, 56.0, 34.0, 6.8, false, 1.35);
        commands.spawn((
            Name::new("AlpinePilgrimMassifCirque"),
            Mesh3d(meshes.add(massif)),
            MeshMaterial3d(granite_mat.clone()),
            Transform::IDENTITY,
            ChildOf(root),
        ));
        let horizon_ring = build_distant_alpine_horizon_ring(34.0, 540.0, 128.0, 18.0, 1.35);
        commands.spawn((
            Name::new("AlpinePilgrimKilometerHorizonCirque"),
            Mesh3d(meshes.add(horizon_ring)),
            MeshMaterial3d(granite_mat),
            Transform::IDENTITY,
            ChildOf(root),
        ));

        let krummholz = [
            (
                Vec3::new(-9.4, alpine_snow_terrain_height(-9.4, 2.2), 2.2),
                4.2,
                false,
                true,
            ),
            (
                Vec3::new(-10.8, alpine_snow_terrain_height(-10.8, -0.8), -0.8),
                3.6,
                true,
                true,
            ),
            (
                Vec3::new(-8.3, alpine_snow_terrain_height(-8.3, 3.9), 3.9),
                3.2,
                false,
                true,
            ),
            (
                Vec3::new(9.2, alpine_snow_terrain_height(9.2, -1.6), -1.6),
                4.4,
                false,
                true,
            ),
            (
                Vec3::new(10.5, alpine_snow_terrain_height(10.5, -4.5), -4.5),
                3.7,
                true,
                true,
            ),
            (
                Vec3::new(7.4, alpine_snow_terrain_height(7.4, 3.6), 3.6),
                3.5,
                false,
                true,
            ),
        ];
        spawn_botanical_alpine_forest(
            commands,
            asset_server,
            meshes,
            materials,
            root,
            "AlpineKrummholzTrees",
            &krummholz,
            true,
        );
    }

    // 4. Five Live XPBD Soft-Body Alpine/Himalayan Pilgrim Prayer Flags streaming in the ridge gale!
    let flag_colors = [
        Color::srgb(0.16, 0.36, 0.78),
        Color::srgb(0.94, 0.95, 0.98),
        Color::srgb(0.78, 0.18, 0.16),
        Color::srgb(0.16, 0.56, 0.34),
        Color::srgb(0.92, 0.72, 0.18),
    ];
    for (i, &col) in flag_colors.iter().enumerate() {
        let fx = -1.65 + i as f32 * 0.88;
        let patch = DynamicClothPatch::new_hanging(
            7,
            6,
            0.66,
            0.54,
            Vec3::new(0.45, 0.12, 0.88),
            12.5,
            i as f32 * 0.75,
            0.0,
            None,
        );
        spawn_cloth_patch(
            commands,
            meshes,
            materials,
            root,
            Transform::from_xyz(fx, 5.58, -3.35),
            patch,
            col,
            0.84,
        );
    }

    // 5. Rising Sanctuary Chimney Smoke, Valley Cloud-Sea Mist & Wind-Driven High-Altitude Snow Spindrift!
    spawn_vfx_cluster(
        commands,
        meshes,
        materials,
        root,
        AmbientVfxKind::SteamWisp,
        Vec3::new(4.95, 9.65, -6.65),
        9,
        2.6,
        0.22,
    );
    spawn_vfx_cluster(
        commands,
        meshes,
        materials,
        root,
        AmbientVfxKind::SteamWisp,
        Vec3::new(1.55, 2.75, -4.25),
        6,
        1.15,
        0.10,
    );
    // Atmospheric high-alpine cloud-sea drift along the valley chasm
    spawn_vfx_cluster(
        commands,
        meshes,
        materials,
        root,
        AmbientVfxKind::SteamWisp,
        Vec3::new(8.5, 1.4, -8.2),
        8,
        1.8,
        0.72,
    );
    spawn_vfx_cluster(
        commands,
        meshes,
        materials,
        root,
        AmbientVfxKind::FrostCrystal,
        Vec3::new(-1.5, 3.2, -1.0),
        18,
        2.4,
        0.026,
    );

    // 6. `v35` Sim-Engine-Driven Alpine Mountaineering Pilgrims & Sanctuary Keeper (`SiteCastSim`,
    //    driven live by `AlpinePilgrimageReport` `SpO2`/AMS along exact dry-stone switchback risers!)
    let _ = anim_graphs;
    commands.entity(root).insert(SiteCastRoot {
        site: SiteCastSite::AlpinePilgrim,
    });
}

// ============================================================================
// SCENE 2: `--visit glacial-lake` — SACRED GLACIAL TARN, TIMBER PIER & MIRROR PEAKS
// ============================================================================

pub(super) fn build_glacial_lake_scene(
    archviz: bool,
) -> (Batch, Batch, Vec<(Vec3, f32, [f32; 3])>) {
    let mut batch = Batch::default();
    let mut bulbs = Batch::default();
    let mut lights = Vec::new();

    let granite_shore = color([0.56, 0.57, 0.58], 1.0);
    let silt_littoral = color([0.66, 0.74, 0.74], 1.0);
    let cedar_pier = color([0.52, 0.37, 0.24], 1.0);
    let cedar_dark = color([0.34, 0.23, 0.16], 1.0);
    let slate_roof = color([0.24, 0.27, 0.32], 1.0);
    let lantern_gold = color([1.0, 0.80, 0.40], 1.0);
    let brass_cleat = color([0.82, 0.66, 0.28], 1.0);

    // 1. Sub-lakebed & Expansive Animated Forel-Ule 3 Crystal Turquoise Glacial Tarn (`y = 0.0`)
    batch.surface_box(
        Vec3::new(0.0, -0.95, -2.5),
        Vec3::new(34.0, 0.45, 28.0),
        silt_littoral,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        Vec3::new(0.0, -0.06, -3.5),
        Vec3::new(30.0, 0.14, 24.0),
        color([0.10, 0.78, 0.86], 0.94),
        Surface::PoolWater,
    );

    // 2. WEATHERED CEDAR PILGRIM SANCTUARY PIER (`x = 0.0, z = +5.2 -> -1.4`, pilings into lakebed!)
    for &pz in &[4.4_f32, 2.8, 1.2, -0.4, -1.4] {
        for &px in &[-0.95_f32, 0.95] {
            batch.surface_box(
                Vec3::new(px, 0.10, pz),
                Vec3::new(0.16, 1.48, 0.16),
                cedar_dark,
                Surface::Oak,
            );
            batch.surface_box(
                Vec3::new(px, 0.88, pz),
                Vec3::new(0.18, 0.07, 0.18),
                brass_cleat,
                Surface::Sheet,
            );
        }
    }
    for i in 0..24usize {
        let pz = 4.75 - i as f32 * 0.275;
        batch.surface_box(
            Vec3::new(0.0, 0.44, pz),
            Vec3::new(2.24, 0.07, 0.22),
            if i % 3 == 0 { cedar_dark } else { cedar_pier },
            Surface::Oak,
        );
    }
    batch.surface_box(
        Vec3::new(0.95, 1.42, -1.40),
        Vec3::new(0.10, 1.65, 0.10),
        cedar_dark,
        Surface::Oak,
    );
    bulbs.box_at(
        Vec3::new(0.95, 2.26, -1.40),
        Vec3::new(0.24, 0.28, 0.24),
        lantern_gold,
    );
    lights.push((Vec3::new(0.95, 2.25, -1.35), 1_150_000.0, [1.0, 0.80, 0.44]));

    // 3. LAKESIDE STONE & CEDAR CONTEMPLATION PAVILION (`x = -5.8, z = +4.6`)
    batch.surface_box(
        Vec3::new(-5.8, 0.72, 4.6),
        Vec3::new(4.4, 0.42, 3.8),
        granite_shore,
        Surface::TowerDressedStone,
    );
    for &(px, pz) in &[(-7.7_f32, 2.9_f32), (-3.9, 2.9), (-7.7, 6.3), (-3.9, 6.3)] {
        batch.surface_box(
            Vec3::new(px, 2.15, pz),
            Vec3::new(0.22, 2.55, 0.22),
            cedar_dark,
            Surface::Oak,
        );
    }
    if archviz {
        batch.surface_oriented_box(
            Vec3::new(-5.8, 3.82, 3.65),
            Vec3::new(5.1, 0.18, 2.65),
            Quat::from_rotation_x(0.56),
            slate_roof,
            Surface::Slate,
        );
        batch.surface_oriented_box(
            Vec3::new(-5.8, 3.82, 5.55),
            Vec3::new(5.1, 0.18, 2.65),
            Quat::from_rotation_x(-0.56),
            slate_roof,
            Surface::Slate,
        );
    }
    // `v35` Furnished Lakeside Tea Contemplation Pavilion (`y_deck = 0.93 m`, tabletop = `1.576 m`):
    // Woven wool rug, east dining chair aligned under seated Elena (`(-4.92, 0.93, 4.58)`),
    // west companion chair, ceramic tea carafe, stoneware mugs, tea bowl, journal & storm lantern!
    add_prop_glb(
        &mut batch,
        "kits/models/parlor-hearth-rug.glb",
        Vec3::new(-5.80, 0.931, 4.60),
        0.04,
        2.65,
    );
    add_glb(
        &mut batch,
        "kits/models/home-activity-trestle-table.glb",
        Vec3::new(-5.8, 0.94, 4.6),
        0.0,
        0.85,
    );
    add_glb(
        &mut batch,
        "kits/models/home-activity-dining-chair.glb",
        Vec3::new(-4.92, 0.93, 4.58),
        -FRAC_PI_2,
        0.88,
    );
    add_glb(
        &mut batch,
        "kits/models/home-activity-dining-chair.glb",
        Vec3::new(-6.68, 0.93, 4.66),
        FRAC_PI_2 + 0.16,
        0.88,
    );
    // Exact tabletop surface (`0.94 + 0.751 * 0.85 = 1.576 m`, zero-float contact!)
    add_prop_glb(
        &mut batch,
        "kits/models/service-carafe.glb",
        Vec3::new(-5.96, 1.576, 4.52),
        0.38,
        0.76,
    );
    add_prop_glb(
        &mut batch,
        "kits/models/pottery-mug-celadon.glb",
        Vec3::new(-5.30, 1.576, 4.56),
        -0.42,
        0.62,
    );
    add_prop_glb(
        &mut batch,
        "kits/models/pottery-mug-ochre.glb",
        Vec3::new(-6.22, 1.576, 4.72),
        0.64,
        0.62,
    );
    add_prop_glb(
        &mut batch,
        "kits/models/pottery-bowl-ochre.glb",
        Vec3::new(-5.76, 1.576, 4.76),
        0.15,
        0.74,
    );
    add_prop_glb(
        &mut batch,
        "kits/models/pottery-display64-book-kiln.glb",
        Vec3::new(-5.42, 1.576, 4.82),
        0.74,
        0.82,
    );
    add_prop_glb(
        &mut batch,
        "kits/models/survey-lamp.glb",
        Vec3::new(-5.64, 1.576, 4.36),
        -0.28,
        0.58,
    );
    // Wooden hiking staff resting against pier lantern post
    // (Note `v36`: the former static rigid mooring bar is replaced in `spawn_glacial_lake_extras`
    // by a live 8-segment SIGGRAPH 2025 `AvbdCableChain` dynamic catenary mooring rope!)
    batch.surface_oriented_box(
        Vec3::new(0.82, 1.15, -1.32),
        Vec3::new(0.036, 1.48, 0.036),
        Quat::from_rotation_z(-0.14) * Quat::from_rotation_x(0.08),
        cedar_pier,
        Surface::Oak,
    );
    bulbs.box_at(
        Vec3::new(-5.8, 3.10, 4.6),
        Vec3::new(0.32, 0.36, 0.32),
        lantern_gold,
    );
    lights.push((Vec3::new(-5.8, 2.95, 4.6), 1_450_000.0, [1.0, 0.82, 0.48]));

    // Carved Granite Lakeshore Reverence Tablet placed cleanly in the open lakeside foreground (100% unobstructed!)
    batch.surface_box(
        Vec3::new(-2.70, 0.84, 2.75),
        Vec3::new(0.20, 0.98, 0.20),
        granite_shore,
        Surface::TowerDressedStone,
    );
    batch.add_sign(DiegeticSign::new(
        Vec3::new(-2.70, 1.30, 2.88),
        Quat::from_rotation_y(0.24),
        1.95,
        0.48,
        SignStyle::CarvedStone,
        [
            "SACRED GLACIAL TARN  -  1,850M",
            "FOREL-ULE 3 ROCK FLOUR | 4.0C DEPTH",
        ],
    ));

    // Tall cedar pennant mast beside pier head
    batch.surface_box(
        Vec3::new(-1.25, 2.05, 4.65),
        Vec3::new(0.10, 3.55, 0.10),
        cedar_dark,
        Surface::Oak,
    );

    // Balanced alpine sky-bounce & shore fill
    lights.push((Vec3::new(0.0, 7.5, 4.5), 3_200_000.0, [0.92, 0.96, 1.0]));
    lights.push((Vec3::new(4.2, 4.5, -4.0), 2_200_000.0, [0.95, 0.92, 0.86]));

    (batch, bulbs, lights)
}

pub(super) fn spawn_glacial_lake_extras(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    anim_graphs: Option<&mut Assets<AnimationGraph>>,
    root: Entity,
    archviz: bool,
) {
    // 1. Continuous Sculpted Curving Moraine Shoreline + 1K-PBR Organic Displaced Granite Boulders!
    let granite_mat = load_tiled_pbr_material(
        asset_server,
        materials,
        "alpine-granite-cliff",
        Color::WHITE,
        false,
    );
    commands.spawn((
        Name::new("GlacialTarnCurvedMoraineShore"),
        Mesh3d(meshes.add(build_glacial_shoreline_mesh())),
        MeshMaterial3d(granite_mat.clone()),
        Transform::IDENTITY,
        ChildOf(root),
    ));

    let shore_boulders = [
        (
            Vec3::new(-4.8, 0.24, 4.2),
            Vec3::new(1.25, 0.68, 1.05),
            0.4,
            [0.46, 0.49, 0.46, 1.0],
        ),
        (
            Vec3::new(-2.4, 0.08, 4.5),
            Vec3::new(0.88, 0.48, 0.78),
            1.1,
            [0.44, 0.47, 0.45, 1.0],
        ),
        (
            Vec3::new(3.6, 0.22, 4.3),
            Vec3::new(1.38, 0.72, 1.12),
            2.2,
            [0.45, 0.48, 0.44, 1.0],
        ),
        (
            Vec3::new(6.4, 0.40, 3.6),
            Vec3::new(1.65, 0.95, 1.35),
            3.5,
            [0.42, 0.46, 0.42, 1.0],
        ),
        (
            Vec3::new(-7.6, 0.36, -1.6),
            Vec3::new(1.60, 0.92, 1.32),
            4.7,
            [0.44, 0.48, 0.44, 1.0],
        ),
        (
            Vec3::new(8.2, 0.34, -2.4),
            Vec3::new(1.52, 0.85, 1.24),
            5.9,
            [0.46, 0.50, 0.46, 1.0],
        ),
        (
            Vec3::new(1.6, -0.22, 1.8),
            Vec3::new(0.75, 0.34, 0.68),
            7.1,
            [0.42, 0.52, 0.54, 1.0],
        ),
        (
            Vec3::new(-1.8, -0.20, 0.6),
            Vec3::new(0.72, 0.32, 0.64),
            8.3,
            [0.42, 0.52, 0.54, 1.0],
        ),
        (
            Vec3::new(4.9, 0.16, 2.2),
            Vec3::new(0.95, 0.52, 0.82),
            9.4,
            [0.45, 0.49, 0.46, 1.0],
        ),
        (
            Vec3::new(-6.4, 0.22, 1.2),
            Vec3::new(1.15, 0.62, 0.94),
            10.6,
            [0.44, 0.48, 0.45, 1.0],
        ),
    ];
    commands.spawn((
        Name::new("GlacialTarnSculptedBoulders"),
        Mesh3d(meshes.add(build_sculpted_boulders_mesh(&shore_boulders))),
        MeshMaterial3d(granite_mat.clone()),
        Transform::IDENTITY,
        ChildOf(root),
    ));

    // 2. Live 8-Pontoon Archimedean Hydrostatic Cedar Rowboat + SIGGRAPH 2025 AVBD Catenary Rope!
    let wood_mat = load_tiled_pbr_material(
        asset_server,
        materials,
        "upper-strip-oak",
        Color::srgb(0.86, 0.74, 0.58),
        false,
    );
    let boat_yaw = 0.22_f32;
    let mut boat_body = ArchimedeanBoatBody::glacial_tarn_rowboat([2.15, 0.15], boat_yaw);
    // Pre-settle hydrostatic equilibrium for 1.0s so frame 0 opens calmly floating at exact waterline!
    for s in 0..60 {
        boat_body.step(1.0 / 60.0, s as f32 / 60.0);
    }
    let visual_y_offset = 0.035_f32;
    let boat_root = commands
        .spawn((
            Name::new("GlacialTarnMooredRowboat"),
            Transform::from_xyz(
                boat_body.anchor_xz[0],
                boat_body.y + visual_y_offset,
                boat_body.anchor_xz[1],
            )
            .with_rotation(
                Quat::from_rotation_y(boat_yaw)
                    * Quat::from_rotation_z(boat_body.roll_rad)
                    * Quat::from_rotation_x(boat_body.pitch_rad),
            ),
            Visibility::Visible,
            LakeBobbingProp {
                body: boat_body.clone(),
                base_yaw: boat_yaw,
                visual_y_offset,
            },
            ChildOf(root),
        ))
        .id();
    let hull_parts = [
        (Vec3::new(0.0, 0.02, 0.0), Vec3::new(1.12, 0.14, 2.75)),
        (Vec3::new(-0.52, 0.22, 0.0), Vec3::new(0.09, 0.34, 2.68)),
        (Vec3::new(0.52, 0.22, 0.0), Vec3::new(0.09, 0.34, 2.68)),
        (Vec3::new(0.0, 0.22, -1.32), Vec3::new(1.10, 0.34, 0.12)),
        (Vec3::new(0.0, 0.22, 1.32), Vec3::new(0.92, 0.34, 0.12)),
        (Vec3::new(0.0, 0.22, -0.65), Vec3::new(1.02, 0.06, 0.26)),
        (Vec3::new(0.0, 0.22, 0.05), Vec3::new(1.02, 0.06, 0.26)),
        (Vec3::new(0.0, 0.22, 0.75), Vec3::new(0.96, 0.06, 0.26)),
        (Vec3::new(0.18, 0.30, 0.10), Vec3::new(0.055, 0.05, 2.35)),
    ];
    for (p, s) in hull_parts {
        let mut m = Mesh::from(Cuboid::from_size(s));
        let _ = m.generate_tangents();
        commands.spawn((
            Mesh3d(meshes.add(m)),
            MeshMaterial3d(wood_mat.clone()),
            Transform::from_translation(p),
            ChildOf(boat_root),
        ));
    }

    // Live 8-Segment AVBD Catenary Hemp Mooring Rope from brass pier cleat -> bobbing rowboat bow!
    let cleat_pos = [0.95_f32, 0.85, 1.20];
    let mut bow_pos = boat_body.bow_mooring_world_pos();
    bow_pos[1] += visual_y_offset;
    let mut rope_chain = AvbdCableChain::new_between(cleat_pos, bow_pos, 8, 1.12, 0.35, true);
    for _ in 0..24 {
        rope_chain.step_avbd(1.0 / 60.0, 10, Some(bow_pos));
    }
    let rope_mat = load_tiled_pbr_material(
        asset_server,
        materials,
        "upper-strip-oak",
        Color::srgb(0.76, 0.67, 0.48),
        false,
    );
    let rope_unit_mesh = meshes.add(build_tiled_box_mesh(Vec3::new(1.0, 0.028, 0.028), 0.35));
    let mut segment_entities = Vec::with_capacity(8);
    for i in 0..8usize {
        let a = Vec3::from_array(rope_chain.positions[i]);
        let b = Vec3::from_array(rope_chain.positions[i + 1]);
        let diff = b - a;
        let len = diff.length().max(0.01);
        let seg = commands
            .spawn((
                Name::new(format!("AvbdMooringRopeSeg_{i}")),
                Mesh3d(rope_unit_mesh.clone()),
                MeshMaterial3d(rope_mat.clone()),
                Transform::from_translation((a + b) * 0.5)
                    .with_rotation(Quat::from_rotation_arc(Vec3::X, diff / len))
                    .with_scale(Vec3::new(len + 0.012, 1.0, 1.0)),
                ChildOf(root),
            ))
            .id();
        segment_entities.push(seg);
    }
    commands.spawn((
        Name::new("GlacialTarnAvbdMooringRope"),
        AvbdMooringRope {
            chain: rope_chain,
            boat_entity: boat_root,
            segment_entities,
        },
        ChildOf(root),
    ));

    // 3. Soaring 1K-PBR Twin Snow-Crowned Granite Cathedral Peaks + 1.08 km Layered Alpine Valley Horizon & Subalpine Conifers!
    if archviz {
        let peaks = build_alpine_massif_mesh(0.0, -14.5, 76.0, 54.0, 32.0, 6.2, true, 2.75);
        commands.spawn((
            Name::new("GlacialTarnCathedralPeaks"),
            Mesh3d(meshes.add(peaks)),
            MeshMaterial3d(granite_mat.clone()),
            Transform::IDENTITY,
            ChildOf(root),
        ));
        let valley_horizon = build_distant_alpine_horizon_ring(34.0, 540.0, 118.0, 16.0, 2.75);
        commands.spawn((
            Name::new("GlacialTarnKilometerHorizonRange"),
            Mesh3d(meshes.add(valley_horizon)),
            MeshMaterial3d(granite_mat),
            Transform::IDENTITY,
            ChildOf(root),
        ));

        let conifers = [
            (Vec3::new(-11.2, 0.62, 4.2), 7.8, false, false),
            (Vec3::new(-9.6, 0.54, 1.4), 6.4, true, false),
            (Vec3::new(-12.4, 0.70, -1.6), 8.2, false, false),
            (Vec3::new(-10.5, 0.58, -4.4), 6.8, true, true),
            (Vec3::new(-13.8, 1.05, -7.8), 7.4, false, true),
            (Vec3::new(-8.4, 0.66, 5.8), 5.6, true, false),
            (Vec3::new(9.8, 0.60, 4.6), 7.6, false, false),
            (Vec3::new(11.6, 0.68, 1.8), 6.9, true, false),
            (Vec3::new(9.2, 0.54, -1.2), 6.2, false, false),
            (Vec3::new(12.2, 0.72, -4.2), 8.1, false, true),
            (Vec3::new(10.8, 0.66, -6.8), 6.5, true, true),
            (Vec3::new(7.4, 0.56, 6.2), 5.4, false, false),
            (Vec3::new(-14.2, 1.8, -12.6), 6.8, false, true),
            (Vec3::new(-9.8, 1.5, -14.2), 5.9, true, true),
            (Vec3::new(-5.2, 1.4, -15.4), 5.4, false, true),
            (Vec3::new(4.8, 1.3, -15.2), 5.8, true, true),
            (Vec3::new(9.5, 1.6, -14.0), 6.4, false, true),
            (Vec3::new(14.5, 1.9, -12.4), 7.1, false, true),
        ];
        spawn_botanical_alpine_forest(
            commands,
            asset_server,
            meshes,
            materials,
            root,
            "GlacialTarnTimberlineConifers",
            &conifers,
            false,
        );
    }

    // 4. Live XPBD Soft-Body Linen Sanctuary Pennant + Drifting Lake Mist + Golden Sunbeams!
    let pennant = DynamicClothPatch::new_hanging(
        8,
        6,
        0.85,
        0.52,
        Vec3::new(0.88, 0.05, -0.45),
        5.8,
        0.5,
        0.0,
        None,
    );
    spawn_cloth_patch(
        commands,
        meshes,
        materials,
        root,
        Transform::from_xyz(-0.82, 3.68, 4.65),
        pennant,
        Color::srgb(0.94, 0.92, 0.84),
        0.88,
    );

    spawn_vfx_cluster(
        commands,
        meshes,
        materials,
        root,
        AmbientVfxKind::SteamWisp,
        Vec3::new(-1.5, 0.15, -3.5),
        10,
        1.45,
        0.34,
    );
    spawn_vfx_cluster(
        commands,
        meshes,
        materials,
        root,
        AmbientVfxKind::SunbeamMote,
        Vec3::new(0.5, 2.4, 0.0),
        16,
        2.1,
        0.025,
    );

    // 5. `v35` Sim-Engine-Driven Lakeside Pilgrims (`SiteCastSim`: pier walker Claire +
    //    action-grounded pavilion tea guest Elena seated on exact chair at `(-4.92, 0.93, 4.58)`!)
    let _ = anim_graphs;
    commands.entity(root).insert(SiteCastRoot {
        site: SiteCastSite::GlacialLake,
    });
}

// ============================================================================
// SCENE 3: `--visit nuclear-twin` — REPORT 47 PROGRAMMABLE GEN-III+ DIGITAL TWIN
// ============================================================================

pub(super) fn build_nuclear_twin_scene(
    archviz: bool,
) -> (Batch, Batch, Vec<(Vec3, f32, [f32; 3])>) {
    let mut batch = Batch::default();
    let mut bulbs = Batch::default();
    let mut lights = Vec::new();

    let units = [
        GridGeneratorUnit {
            label: "Unit1",
            capacity_mw: 1_100.0,
        },
        GridGeneratorUnit {
            label: "Unit2",
            capacity_mw: 1_100.0,
        },
        GridGeneratorUnit {
            label: "HydroA",
            capacity_mw: 480.0,
        },
        GridGeneratorUnit {
            label: "HydroB",
            capacity_mw: 480.0,
        },
        GridGeneratorUnit {
            label: "Peaker",
            capacity_mw: 420.0,
        },
    ];
    let bp = PublicNuclearBlueprintSpec::gen3_plus_twin_2200mwe();
    let twin = compile_nuclear_digital_twin(
        bp,
        SiteContextIngredient::river_valley_coastal_reference(),
        MaterialContextIngredient::realistic_weathered_industrial(),
        &units,
        2_345.5,
    );
    let n_pass = twin.checks.iter().filter(|c| c.passed).count();

    let concrete_weath = color([0.66, 0.65, 0.62], 1.0);
    let concrete_dark = color([0.40, 0.41, 0.43], 1.0);
    let steel_cladding = color([0.46, 0.52, 0.58], 1.0);
    let steel_gantry = color([0.26, 0.29, 0.33], 1.0);
    let safety_yellow = color([0.92, 0.72, 0.16], 1.0);
    let edg_olive = color([0.38, 0.42, 0.35], 1.0);
    let asphalt = color([0.26, 0.27, 0.29], 1.0);
    let beacon_red = color([1.0, 0.24, 0.18], 1.0);
    let flood_warm = color([1.0, 0.92, 0.78], 1.0);

    batch.surface_box(
        Vec3::new(0.0, -0.35, 0.0),
        Vec3::new(34.0, 0.70, 26.0),
        asphalt,
        Surface::Asphalt,
    );
    batch.surface_box(
        Vec3::new(0.0, -0.02, 10.2),
        Vec3::new(32.5, 0.14, 4.4),
        color([0.12, 0.54, 0.68], 0.94),
        Surface::PoolWater,
    );
    batch.surface_box(
        Vec3::new(0.0, 0.14, 7.85),
        Vec3::new(32.5, 0.36, 0.32),
        concrete_dark,
        Surface::TowerDressedStone,
    );

    // Tangential Turbine Hall (`NRC 10 CFR 50`)
    batch.surface_box(
        Vec3::new(0.0, 1.65, 2.45),
        Vec3::new(14.5, 3.30, 3.45),
        steel_cladding,
        Surface::Sheet,
    );
    bulbs.box_at(
        Vec3::new(0.0, 2.75, 4.18),
        Vec3::new(13.2, 0.42, 0.08),
        flood_warm,
    );
    for gx in [-4.5_f32, 0.0, 4.5] {
        batch.surface_box(
            Vec3::new(gx, 3.48, 2.45),
            Vec3::new(1.6, 0.36, 1.4),
            steel_gantry,
            Surface::Sheet,
        );
    }

    // Spent-Fuel Pool & Polar Crane Bridge
    batch.surface_box(
        Vec3::new(0.0, 1.85, -2.15),
        Vec3::new(4.6, 3.70, 3.8),
        concrete_weath,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        Vec3::new(0.0, 3.92, -2.15),
        Vec3::new(4.8, 0.32, 0.55),
        safety_yellow,
        Surface::Sheet,
    );

    // N+2 Emergency Diesel Generator Yard
    for i in 0..4usize {
        let ez = -0.6 + i as f32 * 1.65;
        batch.surface_box(
            Vec3::new(-11.4, 1.05, ez),
            Vec3::new(3.2, 2.10, 1.25),
            edg_olive,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(-12.6, 2.45, ez),
            Vec3::new(0.24, 0.95, 0.24),
            steel_gantry,
            Surface::Sheet,
        );
    }

    // 345/500 kV GIS Switchyard + Ribbed Porcelain Bushings + Sagging Parabolic Catenary HV Lines
    batch.surface_box(
        Vec3::new(11.2, 0.08, 1.6),
        Vec3::new(5.8, 0.16, 7.6),
        concrete_dark,
        Surface::Gravel,
    );
    let ceramic_bushing = color([0.82, 0.78, 0.72], 1.0);
    let valve_crimson = color([0.82, 0.14, 0.12], 1.0);
    let stainless_pipe = color([0.74, 0.77, 0.80], 1.0);
    for row in 0..3usize {
        let gz = -1.2 + row as f32 * 2.8;
        for px in [9.2_f32, 13.2] {
            batch.surface_box(
                Vec3::new(px, 2.15, gz),
                Vec3::new(0.18, 4.2, 0.18),
                steel_gantry,
                Surface::Sheet,
            );
        }
        batch.surface_box(
            Vec3::new(11.2, 4.15, gz),
            Vec3::new(4.4, 0.16, 0.16),
            steel_gantry,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(11.2, 0.85, gz),
            Vec3::new(1.5, 1.5, 1.1),
            color([0.38, 0.44, 0.48], 1.0),
            Surface::Sheet,
        );
        for bx in [10.75_f32, 11.20, 11.65] {
            batch.surface_box(
                Vec3::new(bx, 1.92, gz),
                Vec3::new(0.11, 0.72, 0.11),
                ceramic_bushing,
                Surface::TowerDressedStone,
            );
        }
        batch.surface_box(
            Vec3::new(11.2, 1.35, gz - 1.38),
            Vec3::new(2.8, 2.6, 0.22),
            concrete_weath,
            Surface::TowerDressedStone,
        );
        for seg in 0..8usize {
            let t0 = seg as f32 / 8.0;
            let t1 = (seg + 1) as f32 / 8.0;
            let tm = 0.5 * (t0 + t1);
            let x_mid = 13.2 + tm * 8.4;
            let sag = 0.85 * 4.0 * tm * (1.0 - tm);
            let y_mid = 4.12 + tm * 1.65 - sag;
            let dy_dx = (1.65 - 0.85 * 4.0 * (1.0 - 2.0 * tm)) / 8.4;
            batch.surface_oriented_box(
                Vec3::new(x_mid, y_mid, gz),
                Vec3::new(1.08, 0.045, 0.045),
                Quat::from_rotation_z(dy_dx.atan()),
                steel_gantry,
                Surface::Sheet,
            );
        }
    }

    // `v33` Report 48 Foreground Hero MEP Craft: Bolted Stainless Main-Steam Pipe Rack,
    // Concrete Catwalk Plinth, Safety-Yellow Handrails & 3 Crimson Hand-Wheel Gate Valves!
    batch.surface_box(
        Vec3::new(-5.4, 0.22, 7.32),
        Vec3::new(14.6, 0.44, 1.28),
        concrete_dark,
        Surface::TowerDressedStone,
    );
    batch.surface_box(
        Vec3::new(-5.4, 0.50, 7.92),
        Vec3::new(14.5, 0.14, 0.05),
        safety_yellow,
        Surface::Sheet,
    );
    for ry in [0.95_f32, 1.42] {
        batch.surface_box(
            Vec3::new(-5.4, ry, 7.92),
            Vec3::new(14.5, 0.055, 0.055),
            safety_yellow,
            Surface::Sheet,
        );
    }
    for post_i in 0..10usize {
        let px = -12.4 + post_i as f32 * 1.56;
        batch.surface_box(
            Vec3::new(px, 0.94, 7.92),
            Vec3::new(0.06, 1.02, 0.06),
            safety_yellow,
            Surface::Sheet,
        );
    }
    // West-Flank Structural H-beam Pipe-Rack Stanchions + Twin Parallel Stainless Main-Steam Pipes
    // Framing the left industrial foreground (`x = -13.4..-6.4`, leaving the central sightline
    // across the wet dawn apron to the 2K Turbine Hall, Shield Domes & Cooling Towers 100% open!)
    for stanch_x in [-13.2_f32, -10.8, -8.4, -6.4] {
        for pz in [4.65_f32, 5.45] {
            batch.surface_box(
                Vec3::new(stanch_x, 1.35, pz),
                Vec3::new(0.14, 2.70, 0.14),
                steel_gantry,
                Surface::Sheet,
            );
        }
        batch.surface_box(
            Vec3::new(stanch_x, 1.48, 5.05),
            Vec3::new(0.16, 0.14, 1.05),
            steel_gantry,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(stanch_x, 2.02, 5.05),
            Vec3::new(0.16, 0.14, 1.05),
            steel_gantry,
            Surface::Sheet,
        );
    }
    for (py, pz) in [(1.68_f32, 4.82_f32), (2.22, 5.28)] {
        batch.surface_box(
            Vec3::new(-9.8, py, pz),
            Vec3::new(7.4, 0.24, 0.24),
            stainless_pipe,
            Surface::Sheet,
        );
        for fi in 0..5usize {
            let fx = -12.8 + fi as f32 * 1.50;
            batch.surface_box(
                Vec3::new(fx, py, pz),
                Vec3::new(0.10, 0.34, 0.34),
                steel_gantry,
                Surface::Sheet,
            );
        }
    }
    // 3 Crimson Cast-Iron Hand-Wheel Gate Valves on Low Foreground Insulated Steam Risers (`z = +6.55`)
    for &vx in &[-10.4_f32, -7.8, -5.2] {
        batch.surface_box(
            Vec3::new(vx, 0.72, 6.55),
            Vec3::new(0.20, 1.25, 0.20),
            stainless_pipe,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(vx, 1.05, 6.55),
            Vec3::new(0.32, 0.30, 0.32),
            valve_crimson,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(vx, 1.05, 6.82),
            Vec3::new(0.07, 0.07, 0.30),
            steel_gantry,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(vx, 1.05, 6.96),
            Vec3::new(0.36, 0.36, 0.055),
            valve_crimson,
            Surface::Sheet,
        );
    }

    // `v35` NRC Safety & Steam-Manifold Instrumentation Station positioned prominently in open
    // dawn view right beside Marcus's `InspectingSteamValves` patrol station (`(-4.10, 0.015, 4.45)`):
    // Brushed-steel control cabinet plinth, real `works81-receiving-control.glb` gauge panel,
    // glowing green/amber SCADA telemetry indicators, safety bollards & NRC tool trolley!
    batch.surface_box(
        Vec3::new(-3.10, 0.42, 4.45),
        Vec3::new(0.68, 0.82, 0.36),
        steel_gantry,
        Surface::Sheet,
    );
    add_prop_glb(
        &mut batch,
        "kits/models/works81-receiving-control.glb",
        Vec3::new(-3.10, 0.02, 4.45),
        0.0,
        1.0,
    );
    // Live illuminated SCADA status indicators on the instrumentation manifold
    bulbs.box_at(
        Vec3::new(-3.22, 1.56, 4.56),
        Vec3::new(0.06, 0.06, 0.03),
        color([0.24, 0.96, 0.46], 1.0),
    );
    bulbs.box_at(
        Vec3::new(-2.98, 1.56, 4.56),
        Vec3::new(0.06, 0.06, 0.03),
        color([1.0, 0.78, 0.20], 1.0),
    );
    for &bx in &[-3.82_f32, -2.38] {
        batch.surface_box(
            Vec3::new(bx, 0.48, 4.78),
            Vec3::new(0.11, 0.92, 0.11),
            safety_yellow,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(bx, 0.95, 4.78),
            Vec3::new(0.13, 0.06, 0.13),
            steel_gantry,
            Surface::Sheet,
        );
    }
    add_prop_glb(
        &mut batch,
        "kits/models/workshop157-parts-trolley.glb",
        Vec3::new(-1.82, 0.015, 4.52),
        -0.28,
        1.02,
    );

    // Horizon Closure: East Perimeter Blast Wall & Receding 345 kV Lattice Transmission Pylons!
    batch.surface_box(
        Vec3::new(19.6, 1.65, -0.8),
        Vec3::new(0.45, 3.30, 22.0),
        concrete_weath,
        Surface::TowerDressedStone,
    );
    for &(px, pz) in &[(21.6_f32, -1.2_f32), (21.6, 4.4)] {
        batch.surface_box(
            Vec3::new(px, 4.2, pz),
            Vec3::new(0.55, 8.4, 0.55),
            steel_gantry,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(px, 6.2, pz),
            Vec3::new(0.24, 0.24, 3.4),
            steel_gantry,
            Surface::Sheet,
        );
        batch.surface_box(
            Vec3::new(px, 7.8, pz),
            Vec3::new(0.20, 0.20, 2.4),
            steel_gantry,
            Surface::Sheet,
        );
    }

    // V-Strut Air-Intake Legs & Obstruction Beacons
    let r_base = cooling_tower_radius_at_z(&bp, bp.cooling_tower_height_m * 0.11) * 0.092;
    let leg_h = bp.cooling_tower_height_m * 0.11 * 0.092;
    for &tx in &[-8.4_f32, 8.4] {
        batch.surface_box(
            Vec3::new(tx, 0.12, -7.8),
            Vec3::new(r_base * 2.15, 0.24, r_base * 2.15),
            color([0.14, 0.56, 0.72], 0.94),
            Surface::PoolWater,
        );
        for s in 0..16usize {
            let a = (s as f32 / 16.0) * TAU;
            let (sa, ca) = a.sin_cos();
            let lean = if s % 2 == 0 { 0.24 } else { -0.24 };
            batch.surface_oriented_box(
                Vec3::new(tx + r_base * sa, leg_h * 0.55, -7.8 + r_base * ca),
                Vec3::new(0.14, leg_h * 1.18, 0.14),
                Quat::from_rotation_y(a) * Quat::from_rotation_z(lean),
                concrete_weath,
                Surface::TowerDressedStone,
            );
        }
        let rim_y = bp.cooling_tower_height_m * 0.092;
        let rim_r = cooling_tower_radius_at_z(&bp, bp.cooling_tower_height_m) * 0.092;
        for b in 0..4usize {
            let a = b as f32 * FRAC_PI_2;
            bulbs.box_at(
                Vec3::new(tx + rim_r * a.cos(), rim_y + 0.16, -7.8 + rim_r * a.sin()),
                Vec3::new(0.22, 0.22, 0.22),
                beacon_red,
            );
        }
    }

    batch.surface_box(
        Vec3::new(0.0, 1.35, 6.95),
        Vec3::new(7.4, 1.55, 0.24),
        steel_gantry,
        Surface::Slate,
    );
    batch.add_sign(DiegeticSign::new(
        Vec3::new(0.0, 1.48, 7.12),
        Quat::IDENTITY,
        7.1,
        1.18,
        SignStyle::EnamelShopfront {
            bg: [22, 54, 88],
            ink: [255, 248, 224],
        },
        [
            "GEN-III+ TWIN NUCLEAR DIGITAL TWIN  -  2,200 MWE",
            if n_pass == twin.checks.len() {
                "7/7 NRC/ASME/NERC GATES PASS | CARNOT 128K M3/D | TANGENTIAL TURBINE"
            } else {
                "DIGITAL TWIN AUDIT ACTIVE | CARNOT 128K M3/D | ICAO 7.06 KM"
            },
        ],
    ));

    if archviz {
        lights.push((Vec3::new(0.0, 6.5, 4.5), 2_800_000.0, [1.0, 0.92, 0.80]));
        lights.push((Vec3::new(0.0, 2.4, 8.6), 1_550_000.0, [1.0, 0.94, 0.84]));
        lights.push((Vec3::new(-7.5, 4.6, 6.8), 1_850_000.0, [1.0, 0.84, 0.56]));
        lights.push((Vec3::new(-8.4, 5.5, -2.5), 1_650_000.0, [0.98, 0.92, 0.86]));
        lights.push((Vec3::new(8.4, 5.5, -2.5), 1_650_000.0, [0.98, 0.92, 0.86]));
    }

    (batch, bulbs, lights)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_nuclear_twin_extras(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    wet_mats: Option<&mut Assets<PatchyWetnessMaterial>>,
    weath_mats: Option<&mut Assets<FacadeWeatheringMaterial>>,
    anim_graphs: Option<&mut Assets<AnimationGraph>>,
    base_world_y: f32,
    root: Entity,
) {
    let bp = PublicNuclearBlueprintSpec::gen3_plus_twin_2200mwe();
    let scale = 0.092_f32;

    // Real-time `PatchyWetnessMaterial` wet dawn concrete apron (72% damp poured concrete + 28% puddles!)
    if let Some(w_mats) = wet_mats {
        let wet_apron_mat = load_patchy_wet_pbr_material(
            asset_server,
            w_mats,
            "cinema-nuclear-concrete",
            Color::srgb(0.76, 0.75, 0.72),
            0.88,
            0.54,
            0.28,
            Vec3::new(1.0, 0.78, 0.50),
            0.30,
        );
        commands.spawn((
            Name::new("NuclearPatchyWetConcreteApron2K"),
            Mesh3d(meshes.add(build_tiled_ground_mesh(
                Vec3::new(2.0, 0.014, -2.5),
                40.0,
                21.0,
                4.0,
            ))),
            MeshMaterial3d(wet_apron_mat),
            Transform::IDENTITY,
            ChildOf(root),
        ));
    }

    let turbine_mesh = meshes.add(build_tiled_box_mesh(Vec3::new(14.56, 3.34, 3.50), 3.0));
    let annex_mesh = meshes.add(build_tiled_box_mesh(Vec3::new(5.2, 4.4, 9.6), 3.0));
    let tower_mesh = meshes.add(build_hyperboloid_tower_mesh(&bp, scale));
    let dome_mesh = meshes.add(build_containment_dome_mesh(2.35, 3.85));
    let rim_y = bp.cooling_tower_height_m * scale;

    // `v34` Anti-Immaculate World-Space Weathered `2K` Nuclear Formwork Concrete & Riveted Steel!
    // Adds heavy cooling-basin splashback dirt-skirts, rainwater/rust runoff streaks down lift joints,
    // steam-rim mineral darkening, and industrial oil-grime base weathering on the turbine hall.
    if let Some(f_mats) = weath_mats {
        let tower_weath = load_weathered_facade_pbr_material(
            asset_server,
            f_mats,
            "cinema-nuclear-concrete",
            Color::srgb(0.95, 0.93, 0.89),
            true,
            base_world_y + 1.38,
            2.45,
            0.82,
            0.74,
            0.64,
            Vec3::new(0.40, 0.35, 0.30),
            11.8,
            Vec3::new(0.86, 0.82, 0.74),
            0.36,
            0.18,
        );
        let dome_weath = load_weathered_facade_pbr_material(
            asset_server,
            f_mats,
            "cinema-nuclear-concrete",
            Color::srgb(0.98, 0.96, 0.92),
            true,
            base_world_y,
            1.75,
            0.74,
            0.70,
            0.60,
            Vec3::new(0.43, 0.38, 0.33),
            0.0,
            Vec3::new(0.88, 0.84, 0.76),
            0.52,
            0.16,
        );
        let steel_weath = load_weathered_facade_pbr_material(
            asset_server,
            f_mats,
            "cinema-industrial-steel",
            Color::srgb(0.90, 0.93, 0.96),
            false,
            base_world_y,
            1.28,
            0.76,
            0.60,
            0.54,
            Vec3::new(0.34, 0.30, 0.26),
            3.35,
            Vec3::new(0.84, 0.78, 0.72),
            0.30,
            0.20,
        );

        commands.spawn((
            Name::new("NuclearTurbineHallSteel2K"),
            Mesh3d(turbine_mesh),
            MeshMaterial3d(steel_weath.clone()),
            Transform::from_xyz(0.0, 1.65, 2.45),
            ChildOf(root),
        ));
        commands.spawn((
            Name::new("NuclearAuxControlAnnexSteel2K"),
            Mesh3d(annex_mesh),
            MeshMaterial3d(steel_weath),
            Transform::from_xyz(16.8, 2.20, -4.8),
            ChildOf(root),
        ));
        for (ti, &tx) in [-8.4_f32, 8.4].iter().enumerate() {
            commands.spawn((
                Name::new(format!("NuclearHyperboloidCoolingTower_{}", ti + 1)),
                Mesh3d(tower_mesh.clone()),
                MeshMaterial3d(tower_weath.clone()),
                Transform::from_xyz(tx, 0.0, -7.8),
                ChildOf(root),
            ));
        }
        for (di, &dx) in [-5.2_f32, 5.2].iter().enumerate() {
            commands.spawn((
                Name::new(format!("NuclearContainmentDome_{}", di + 1)),
                Mesh3d(dome_mesh.clone()),
                MeshMaterial3d(dome_weath.clone()),
                Transform::from_xyz(dx, 0.0, -2.2),
                ChildOf(root),
            ));
        }
    } else {
        let tower_mat = load_tiled_pbr_material(
            asset_server,
            materials,
            "cinema-nuclear-concrete",
            Color::srgb(0.95, 0.93, 0.90),
            true,
        );
        let dome_mat = load_tiled_pbr_material(
            asset_server,
            materials,
            "cinema-nuclear-concrete",
            Color::srgb(1.0, 0.98, 0.95),
            true,
        );
        let steel_mat = load_tiled_pbr_material(
            asset_server,
            materials,
            "cinema-industrial-steel",
            Color::srgb(0.92, 0.95, 0.98),
            false,
        );
        commands.spawn((
            Name::new("NuclearTurbineHallSteel2K"),
            Mesh3d(turbine_mesh),
            MeshMaterial3d(steel_mat.clone()),
            Transform::from_xyz(0.0, 1.65, 2.45),
            ChildOf(root),
        ));
        commands.spawn((
            Name::new("NuclearAuxControlAnnexSteel2K"),
            Mesh3d(annex_mesh),
            MeshMaterial3d(steel_mat),
            Transform::from_xyz(16.8, 2.20, -4.8),
            ChildOf(root),
        ));
        for (ti, &tx) in [-8.4_f32, 8.4].iter().enumerate() {
            commands.spawn((
                Name::new(format!("NuclearHyperboloidCoolingTower_{}", ti + 1)),
                Mesh3d(tower_mesh.clone()),
                MeshMaterial3d(tower_mat.clone()),
                Transform::from_xyz(tx, 0.0, -7.8),
                ChildOf(root),
            ));
        }
        for (di, &dx) in [-5.2_f32, 5.2].iter().enumerate() {
            commands.spawn((
                Name::new(format!("NuclearContainmentDome_{}", di + 1)),
                Mesh3d(dome_mesh.clone()),
                MeshMaterial3d(dome_mat.clone()),
                Transform::from_xyz(dx, 0.0, -2.2),
                ChildOf(root),
            ));
        }
    }

    for &tx in &[-8.4_f32, 8.4] {
        spawn_vfx_cluster(
            commands,
            meshes,
            materials,
            root,
            AmbientVfxKind::SteamWisp,
            Vec3::new(tx, rim_y - 0.25, -7.8),
            12,
            4.8,
            0.78,
        );
    }

    // `v35` Sim-Engine-Driven NRC / ASME Nuclear Plant Safety Engineers (`SiteCastSim`,
    // Marcus inspects the live SCADA gauge cabinet & valves; Julien patrols the turbine apron!)
    let _ = anim_graphs;
    commands.entity(root).insert(SiteCastRoot {
        site: SiteCastSite::NuclearTwin,
    });
}
