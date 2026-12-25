//! Meter-scale deciduous trees for ordinary streamed habitat. Branches and
//! generated leaf sprays share the same attachment points at each level of detail.
use super::{Batch, Lod, color, ground_rel, terrain_y, weathering};
use crate::Expedition;
use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    material::OpaqueRendererMethod,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};
use sandbox_world::Sandbox;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};
use worldgen::{
    CHUNK_SIZE, ChunkCoord, Point, Terrain,
    ecology::{CanopyKind, CanopyStem},
    regional::{
        DENSE_HABITAT_COVER_REGION_GENERATOR_VERSION, GROUNDED_NATURE_REGION_GENERATOR_VERSION,
        ParkPlant, ParkPlantKind, REFINED_GARDEN_REGION_GENERATOR_VERSION,
    },
};

#[path = "canopy/refined.rs"]
mod refined;

const FORMS: usize = 3;
const CROWN_HALO: i32 = 5;
const CROWN_TILE_SIDE: usize = (CHUNK_SIZE + 2 * CROWN_HALO) as usize;

struct TreeModel {
    trunk: Handle<Mesh>,
    crown: Handle<Mesh>,
}

pub(super) struct TreeAssets {
    classic: Catalog,
    refined: Catalog,
    grounded: Catalog,
    woodland: Catalog,
    compact_birches: [[TreeModel; FORMS]; 3],
    compact_extents: [Vec2; FORMS],
    street_elms: [[TreeModel; FORMS]; 3],
    elm_extents: [(Vec2, f32); FORMS],
    elm_surface: TreeSurface,
    elm_fade: [Handle<StandardMaterial>; 3],
    /// v18 Whittaker biome specialty species: [MontanePine, Spruce, AlpineFir, DesertJuniper, RiparianWillow].
    biome_models: [[[TreeModel; FORMS]; 3]; 5],
    biome_extents: [[Vec2; FORMS]; 5],
    maple_surface: TreeSurface,
    maple_fade: [Handle<StandardMaterial>; 3],
    /// `v38` Region-wide botanical conifer needle spray (`alpine-conifer-spray-{Diffuse,nor_gl,arm}.ktx2`).
    conifer_surface: TreeSurface,
    conifer_fade: [Handle<StandardMaterial>; 3],
}

pub(super) struct Catalog {
    models: Vec<TreeModel>,
    extents: [[Vec2; FORMS]; 2],
    surfaces: [TreeSurface; 2],
    fades: [[Handle<StandardMaterial>; 3]; 2],
}

#[derive(Clone)]
pub(crate) struct TreeSurface {
    pub(crate) bark: Handle<StandardMaterial>,
    pub(crate) foliage: Handle<StandardMaterial>,
}

pub(crate) struct OrchardTree {
    pub(crate) trunk: Handle<Mesh>,
    pub(crate) crown: Handle<Mesh>,
    pub(crate) fruit: [Vec3; refined::ORCHARD_FRUIT_SOCKETS],
}

pub(crate) struct OrchardTrees {
    pub(crate) forms: [OrchardTree; FORMS],
    pub(crate) surface: TreeSurface,
}

impl OrchardTrees {
    pub(crate) fn load(
        server: &AssetServer,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Self {
        let forms = std::array::from_fn(|variant| {
            let (bark, canopy, fruit) = refined::orchard(variant);
            OrchardTree {
                trunk: meshes.add(bark),
                crown: meshes.add(canopy),
                fruit,
            }
        });
        Self {
            forms,
            surface: tree_surface(server, materials, "oak", 0.94),
        }
    }
}

fn tree_surface(
    server: &AssetServer,
    materials: &mut Assets<StandardMaterial>,
    species: &str,
    roughness: f32,
) -> TreeSurface {
    let image = |name: &str, is_srgb: bool, address_mode: ImageAddressMode| {
        server
            .load_builder()
            .with_settings(move |settings: &mut ImageLoaderSettings| {
                settings.is_srgb = is_srgb;
                settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: address_mode,
                    address_mode_v: address_mode,
                    anisotropy_clamp: 8,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load(format!("kits/vegetation/{species}-{name}.ktx2"))
    };
    let asset_root = std::path::Path::new("assets");
    let has_bark_arm =
        weathering::asset_file_exists(asset_root, &format!("kits/vegetation/{species}-arm.ktx2"));
    let bark_arm = has_bark_arm.then(|| image("arm", false, ImageAddressMode::Repeat));
    let bark = materials.add(StandardMaterial {
        base_color_texture: Some(image("bark", true, ImageAddressMode::Repeat)),
        normal_map_texture: Some(image("normal", false, ImageAddressMode::Repeat)),
        metallic_roughness_texture: bark_arm.clone(),
        occlusion_texture: bark_arm,
        metallic: 0.0,
        perceptual_roughness: if has_bark_arm { 1.0 } else { roughness },
        reflectance: 0.28,
        ..default()
    });
    let has_spray_norm = weathering::asset_file_exists(
        asset_root,
        &format!("kits/vegetation/{species}-spray-nor_gl.ktx2"),
    );
    let has_spray_arm = weathering::asset_file_exists(
        asset_root,
        &format!("kits/vegetation/{species}-spray-arm.ktx2"),
    );
    let spray_arm = has_spray_arm.then(|| image("spray-arm", false, ImageAddressMode::ClampToEdge));
    let foliage = materials.add(StandardMaterial {
        base_color: Color::linear_rgb(0.86, 0.90, 0.78),
        base_color_texture: Some(image("spray", true, ImageAddressMode::ClampToEdge)),
        normal_map_texture: has_spray_norm
            .then(|| image("spray-nor_gl", false, ImageAddressMode::ClampToEdge)),
        metallic_roughness_texture: spray_arm.clone(),
        occlusion_texture: spray_arm,
        alpha_mode: AlphaMode::Mask(0.36),
        cull_mode: None,
        double_sided: true,
        metallic: 0.0,
        perceptual_roughness: if has_spray_arm { 1.0 } else { 0.72 },
        reflectance: 0.26,
        diffuse_transmission: 0.46,
        thickness: 0.28,
        ..default()
    });
    TreeSurface { bark, foliage }
}

impl TreeAssets {
    pub fn load(
        server: &AssetServer,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Self {
        let classic = TreeSurface {
            bark: materials.add(StandardMaterial {
                base_color_texture: Some(server.load("kits/vegetation/oak-bark.ktx2")),
                perceptual_roughness: 0.99,
                ..default()
            }),
            foliage: materials.add(StandardMaterial {
                base_color_texture: Some(
                    server.load("kits/vegetation/woodland-bough-Diffuse.ktx2"),
                ),
                alpha_mode: AlphaMode::Mask(0.38),
                cull_mode: None,
                double_sided: true,
                perceptual_roughness: 0.85,
                diffuse_transmission: 0.30,
                thickness: 0.30,
                ..default()
            }),
        };
        let oak = tree_surface(server, materials, "oak", 0.94);
        let birch = tree_surface(server, materials, "birch", 0.84);
        let classic = Catalog::load(meshes, materials, [classic.clone(), classic], model);
        let refined = Catalog::load(
            meshes,
            materials,
            [oak.clone(), birch.clone()],
            refined::model,
        );
        let elm_surface = oak.clone();
        let elm_fade = build_fade_steps(materials, &elm_surface.foliage);
        let grounded = Catalog::load(
            meshes,
            materials,
            [oak.clone(), birch.clone()],
            refined::grounded_model,
        );
        let woodland = Catalog::load(meshes, materials, [oak, birch], refined::woodland_model);
        let mut compact_extents = [Vec2::ZERO; FORMS];
        let compact_birches = [Lod::Near, Lod::Mid, Lod::Far].map(|lod| {
            std::array::from_fn(|variant| {
                let (trunk, crown) = refined::compact_birch(variant, lod);
                compact_extents[variant] = compact_extents[variant]
                    .max(projected_extent(&trunk))
                    .max(projected_extent(&crown));
                TreeModel {
                    trunk: meshes.add(trunk),
                    crown: meshes.add(crown),
                }
            })
        });
        let mut elm_extents = [(Vec2::ZERO, f32::INFINITY); FORMS];
        let street_elms = [Lod::Near, Lod::Mid, Lod::Far].map(|lod| {
            std::array::from_fn(|variant| {
                let (trunk, crown, crown_floor) = refined::street_elm(variant, lod);
                let (extent, lowest_crown) = &mut elm_extents[variant];
                *extent = extent
                    .max(projected_extent(&trunk))
                    .max(projected_extent(&crown));
                *lowest_crown = lowest_crown.min(crown_floor);
                TreeModel {
                    trunk: meshes.add(trunk),
                    crown: meshes.add(crown),
                }
            })
        });
        let mut biome_extents = [[Vec2::ZERO; FORMS]; 5];
        let biome_models: [[[TreeModel; FORMS]; 3]; 5] = std::array::from_fn(|species_idx| {
            [Lod::Near, Lod::Mid, Lod::Far].map(|lod| {
                std::array::from_fn(|variant| {
                    let (trunk, crown) = match species_idx {
                        0 => refined::conifer_model(0, variant, lod),
                        1 => refined::conifer_model(1, variant, lod),
                        2 => refined::conifer_model(2, variant, lod),
                        3 => refined::arid_tree_model(0, variant, lod),
                        _ => refined::arid_tree_model(1, variant, lod),
                    };
                    biome_extents[species_idx][variant] = biome_extents[species_idx][variant]
                        .max(projected_extent(&trunk))
                        .max(projected_extent(&crown));
                    TreeModel {
                        trunk: meshes.add(trunk),
                        crown: meshes.add(crown),
                    }
                })
            })
        });
        // Warm amber-russet autumn maple material variant sharing oak bark/spray PBR maps.
        let mut maple_foliage_mat = materials
            .get(&elm_surface.foliage)
            .expect("elm foliage material")
            .clone();
        maple_foliage_mat.base_color = Color::linear_rgb(0.96, 0.56, 0.24);
        let maple_foliage = materials.add(maple_foliage_mat);
        let maple_fade = build_fade_steps(materials, &maple_foliage);
        let maple_surface = TreeSurface {
            bark: elm_surface.bark.clone(),
            foliage: maple_foliage,
        };
        // `v38` Propagate v37 1024x1024 mip-coverage-preserved botanical conifer needle sprays
        // across all regional MontanePine & SubalpineConifer biomes (replacing broadleaf oak cards!).
        let load_conifer = |suffix: &str, is_srgb: bool| {
            server
                .load_builder()
                .with_settings(move |settings: &mut ImageLoaderSettings| {
                    settings.is_srgb = is_srgb;
                    settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                        address_mode_u: ImageAddressMode::ClampToEdge,
                        address_mode_v: ImageAddressMode::ClampToEdge,
                        anisotropy_clamp: 8,
                        ..ImageSamplerDescriptor::linear()
                    });
                })
                .load(format!(
                    "kits/vegetation/alpine-conifer-spray-{suffix}.ktx2"
                ))
        };
        let conifer_arm = load_conifer("arm", false);
        let conifer_foliage = materials.add(StandardMaterial {
            base_color: Color::linear_rgb(0.92, 0.96, 0.90),
            base_color_texture: Some(load_conifer("Diffuse", true)),
            normal_map_texture: Some(load_conifer("nor_gl", false)),
            metallic_roughness_texture: Some(conifer_arm.clone()),
            occlusion_texture: Some(conifer_arm),
            alpha_mode: AlphaMode::Mask(0.42),
            cull_mode: None,
            double_sided: true,
            metallic: 0.0,
            perceptual_roughness: 1.0,
            reflectance: 0.24,
            diffuse_transmission: 0.44,
            thickness: 0.24,
            ..default()
        });
        let conifer_fade = build_fade_steps(materials, &conifer_foliage);
        let conifer_surface = TreeSurface {
            bark: elm_surface.bark.clone(),
            foliage: conifer_foliage,
        };
        Self {
            classic,
            refined,
            grounded,
            woodland,
            compact_birches,
            compact_extents,
            street_elms,
            elm_extents,
            elm_surface,
            elm_fade,
            biome_models,
            biome_extents,
            maple_surface,
            maple_fade,
            conifer_surface,
            conifer_fade,
        }
    }

    pub fn catalog(&self, generator: u32) -> &Catalog {
        if generator >= GROUNDED_NATURE_REGION_GENERATOR_VERSION {
            &self.grounded
        } else if generator >= REFINED_GARDEN_REGION_GENERATOR_VERSION {
            &self.refined
        } else {
            &self.classic
        }
    }

    pub(super) fn plant_compact_birch(
        &self,
        commands: &mut Commands,
        plant: &ParkPlant,
        coord: ChunkCoord,
        parent: Entity,
        lod: Lod,
    ) {
        let variant = usize::from(plant.variant) % FORMS;
        plant_signed(
            commands,
            plant,
            (coord, parent),
            lod,
            (
                &self.compact_birches[detail_index(lod)][variant],
                &self.grounded.surfaces[1],
                self.compact_extents[variant],
            ),
            0.34,
            Some(&self.grounded.fades[1]),
        );
    }

    pub(super) fn plant_street_elm(
        &self,
        commands: &mut Commands,
        plant: &ParkPlant,
        coord: ChunkCoord,
        parent: Entity,
        lod: Lod,
    ) {
        let variant = usize::from(plant.variant) % FORMS;
        let (bound, crown_floor) = self.elm_extents[variant];
        plant_signed(
            commands,
            plant,
            (coord, parent),
            lod,
            (
                &self.street_elms[detail_index(lod)][variant],
                &self.elm_surface,
                bound,
            ),
            crown_floor / bound.y,
            Some(&self.elm_fade),
        );
    }
}

fn detail_index(lod: Lod) -> usize {
    match lod {
        Lod::Near => 0,
        Lod::Mid => 1,
        Lod::Far => 2,
    }
}

fn plant_signed(
    commands: &mut Commands,
    plant: &ParkPlant,
    (coord, parent): (ChunkCoord, Entity),
    lod: Lod,
    (mesh, surface, bound): (&TreeModel, &TreeSurface, Vec2),
    crown_base_ratio: f32,
    faded: Option<&[Handle<StandardMaterial>; 3]>,
) {
    let radius = f32::from(plant.radius_dm) * 0.1;
    let height = f32::from(plant.height_dm) * 0.1;
    let width_scale = radius / bound.x;
    let pose = Transform::from_translation(ground_rel(plant.at, coord.origin()))
        .with_rotation(Quat::from_rotation_y(f32::from(plant.yaw) * TAU / 256.))
        .with_scale(Vec3::new(width_scale, height / bound.y, width_scale));
    let mut trunk = commands.spawn((
        Mesh3d(mesh.trunk.clone()),
        MeshMaterial3d(surface.bark.clone()),
        pose,
        ChildOf(parent),
    ));
    if lod != Lod::Far {
        trunk.insert(SightlineTrunk {
            source: TrunkSource::World {
                at: plant.at,
                offset: Vec2::ZERO,
            },
            radius: (radius * 0.42).clamp(0.45, 1.15),
            bottom: -0.20,
            top: height,
            solid: surface.bark.clone(),
        });
    }
    let mut crown = commands.spawn((
        Mesh3d(mesh.crown.clone()),
        MeshMaterial3d(surface.foliage.clone()),
        pose,
        ChildOf(parent),
    ));
    if lod != Lod::Far {
        crown.insert(Crown {
            at: plant.at,
            offset: Vec2::ZERO,
            sway: None,
            radius,
            bottom: height * crown_base_ratio,
            top: height,
            fade: faded.map(|steps| CrownFade {
                solid: surface.foliage.clone(),
                steps: steps.clone(),
            }),
        });
    }
}

impl Catalog {
    fn load(
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        surfaces: [TreeSurface; 2],
        geometry: fn(CanopyKind, usize, Lod) -> (Mesh, Mesh),
    ) -> Self {
        let fades = [
            build_fade_steps(materials, &surfaces[0].foliage),
            build_fade_steps(materials, &surfaces[1].foliage),
        ];
        let mut models = Vec::with_capacity(2 * 3 * FORMS);
        let mut extents = [[Vec2::ZERO; FORMS]; 2];
        for (species, kind) in [CanopyKind::Oak, CanopyKind::Birch].into_iter().enumerate() {
            for lod in [Lod::Near, Lod::Mid, Lod::Far] {
                for (variant, extent) in extents[species].iter_mut().enumerate() {
                    let (bark, leaves) = geometry(kind, variant, lod);
                    *extent = extent
                        .max(projected_extent(&bark))
                        .max(projected_extent(&leaves));
                    models.push(TreeModel {
                        trunk: meshes.add(bark),
                        crown: meshes.add(leaves),
                    });
                }
            }
        }
        Self {
            models,
            extents,
            surfaces,
            fades,
        }
    }

    fn model(&self, species: usize, variant: usize, lod: Lod) -> &TreeModel {
        let detail = detail_index(lod);
        &self.models[(species * 3 + detail) * FORMS + variant]
    }

    pub fn plant_managed(
        &self,
        commands: &mut Commands,
        plant: &ParkPlant,
        coord: ChunkCoord,
        parent: Entity,
        lod: Lod,
    ) {
        let species = usize::from(plant.kind == ParkPlantKind::Birch);
        let variant = usize::from(plant.variant) % FORMS;
        plant_signed(
            commands,
            plant,
            (coord, parent),
            lod,
            (
                self.model(species, variant, lod),
                &self.surfaces[species],
                self.extents[species][variant],
            ),
            0.34,
            Some(&self.fades[species]),
        );
    }
}

/// Pre-filtered natural canopy stem ready to spawn on the main thread with zero tile or
/// building-collision lookups (`prepare_natural_stems` runs off-thread on `AsyncComputeTaskPool`).
#[derive(Clone, Copy, Debug)]
pub(super) struct PreparedNaturalStem {
    pub(super) stem: CanopyStem,
    pub(super) pose: Transform,
    pub(super) corner_xz: Vec2,
    pub(super) mature: bool,
    pub(super) woodland_radius: f32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PreparedCanopyConfig {
    pub(super) woodland_radii: [[f32; FORMS]; 2],
}

/// Filter existing canopy stems, generate supplemental woodland/grove stems, exclude Civic Plaza
/// footprints, sample `terrain_height`, and evaluate `forest_supports_crown` off the main thread.
pub(super) fn prepare_natural_stems(
    world: &Sandbox,
    coord: ChunkCoord,
    stems: &[CanopyStem],
    cfg: PreparedCanopyConfig,
    terrain_height: impl Fn(f32, f32) -> f32,
    blocked: impl Fn(Point) -> bool,
) -> Vec<PreparedNaturalStem> {
    let origin = coord.origin();
    let use_mature_canopy =
        world.generation_version() >= DENSE_HABITAT_COVER_REGION_GENERATOR_VERSION;
    let mut forest = [[None; CROWN_TILE_SIDE]; CROWN_TILE_SIDE];
    let filtered_base: Vec<CanopyStem> = stems
        .iter()
        .copied()
        .filter(|stem| {
            let pose = placement(stem, coord);
            let pt = Point::new(
                origin.x + pose.translation.x.round() as i32,
                origin.y + pose.translation.z.round() as i32,
            );
            !blocked(pt)
        })
        .collect();
    let extra = supplemental_canopy_stems(world, coord, &filtered_base, &blocked);
    let plaza_rects: Vec<(Point, Point)> = match world.worldgen() {
        sandbox_world::WorldSource::Region(r) if r.features().urban_planning_v1 => r
            .third_places()
            .iter()
            .filter(|s| s.kind == worldgen::regional::ThirdPlaceKind::CivicPlaza)
            .map(|s| {
                let (w, d) = s.kind.footprint_m();
                (
                    Point::new(s.min.x - 1, s.min.y - 1),
                    Point::new(s.min.x + w + 1, s.min.y + d + 1),
                )
            })
            .collect(),
        _ => Vec::new(),
    };
    let mut out = Vec::with_capacity(filtered_base.len() + extra.len());
    for stem in filtered_base.into_iter().chain(extra) {
        if plaza_rects.iter().any(|(mn, mx)| {
            stem.at.x >= mn.x && stem.at.x <= mx.x && stem.at.y >= mn.y && stem.at.y <= mx.y
        }) {
            continue;
        }
        let v = usize::from(stem.variant);
        let form = usize::from(stem.kind == CanopyKind::Birch);
        let variant = v % FORMS;
        let mut pose = placement(&stem, coord);
        pose.translation.y = terrain_height(pose.translation.x, pose.translation.z);
        let scale = pose.scale.x;
        let corner = pose.translation - ground_rel(stem.at, origin);
        let woodland_radius = cfg.woodland_radii[form][variant] * scale;
        let mature = use_mature_canopy
            && forest_supports_crown(stem.at, corner.xz(), woodland_radius, |point| {
                let x = (point.x - origin.x + CROWN_HALO) as usize;
                let y = (point.y - origin.y + CROWN_HALO) as usize;
                *forest[y][x].get_or_insert_with(|| {
                    let tile = world.tile(point);
                    tile.terrain == Terrain::Forest && tile.feature.is_none()
                })
            });
        out.push(PreparedNaturalStem {
            stem,
            pose,
            corner_xz: corner.xz(),
            mature,
            woodland_radius,
        });
    }
    out
}

impl TreeAssets {
    pub(super) fn prepared_config(&self) -> PreparedCanopyConfig {
        PreparedCanopyConfig {
            woodland_radii: [
                std::array::from_fn(|v| self.woodland.extents[0][v].x),
                std::array::from_fn(|v| self.woodland.extents[1][v].x),
            ],
        }
    }

    pub(super) fn plant_prepared_natural(
        &self,
        commands: &mut Commands,
        world: &Sandbox,
        prepared: &[PreparedNaturalStem],
        parent: Entity,
        lod: Lod,
    ) {
        let normal = self.catalog(world.generation_version());
        let geology_v3 = matches!(
            world.worldgen(),
            sandbox_world::WorldSource::Region(r) if r.features().geology_v3
        );
        for item in prepared {
            let stem = &item.stem;
            let v = usize::from(stem.variant);
            let form = usize::from(stem.kind == CanopyKind::Birch);
            let variant = v % FORMS;
            let pose = item.pose;
            let scale = pose.scale.x;
            let yaw = f32::from(stem.variant) * TAU / 256.;
            let corner_xz = item.corner_xz;

            if geology_v3 {
                use worldgen::region::geology::{WhittakerBiome, sample_geology};
                let g = sample_geology(world.seed(), stem.at);
                if g.elevation_m > 1_540.0 || g.biome == WhittakerBiome::AlpineGlacier {
                    continue;
                }
                let specialty: Option<(usize, &TreeSurface, &[Handle<StandardMaterial>; 3], f32)> =
                    match g.biome {
                        WhittakerBiome::SubalpineConifer => {
                            let idx = if v.is_multiple_of(3) { 2 } else { 1 };
                            Some((idx, &self.conifer_surface, &self.conifer_fade, 1.15))
                        }
                        WhittakerBiome::MontanePine => {
                            let idx = if v.is_multiple_of(3) { 1 } else { 0 };
                            Some((idx, &self.conifer_surface, &self.conifer_fade, 1.22))
                        }
                        WhittakerBiome::RiparianBottomland if v.is_multiple_of(2) => {
                            Some((4, &self.elm_surface, &self.elm_fade, 1.0))
                        }
                        WhittakerBiome::SandDesert
                        | WhittakerBiome::RedrockBadlands
                        | WhittakerBiome::AridSteppe => {
                            if !v.is_multiple_of(4) {
                                continue;
                            }
                            Some((3, &self.elm_surface, &self.elm_fade, 0.90))
                        }
                        WhittakerBiome::TemperateBroadleaf if v.is_multiple_of(5) => {
                            let mesh = self.woodland.model(0, variant, lod);
                            let mut trunk = commands.spawn((
                                Mesh3d(mesh.trunk.clone()),
                                MeshMaterial3d(self.maple_surface.bark.clone()),
                                pose,
                                ChildOf(parent),
                            ));
                            if lod != Lod::Far {
                                trunk.insert(SightlineTrunk {
                                    source: TrunkSource::World {
                                        at: stem.at,
                                        offset: corner_xz,
                                    },
                                    radius: (0.72 * scale).clamp(0.45, 1.15),
                                    bottom: -0.20,
                                    top: 5.1 * scale,
                                    solid: self.maple_surface.bark.clone(),
                                });
                            }
                            let mut crown = commands.spawn((
                                Mesh3d(mesh.crown.clone()),
                                MeshMaterial3d(self.maple_surface.foliage.clone()),
                                pose,
                                ChildOf(parent),
                            ));
                            if lod != Lod::Far {
                                crown.insert(Crown {
                                    at: stem.at,
                                    offset: corner_xz,
                                    sway: (lod == Lod::Near).then_some(yaw),
                                    radius: 2.05 * scale,
                                    bottom: 1.72 * scale,
                                    top: 5.1 * scale,
                                    fade: Some(CrownFade {
                                        solid: self.maple_surface.foliage.clone(),
                                        steps: self.maple_fade.clone(),
                                    }),
                                });
                            }
                            continue;
                        }
                        _ => None,
                    };
                if let Some((species_idx, surface, fade_steps, height_mul)) = specialty {
                    let mesh = &self.biome_models[species_idx][detail_index(lod)][variant];
                    let ext = self.biome_extents[species_idx][variant];
                    let mut bpose = pose;
                    bpose.scale = Vec3::new(scale, scale * height_mul, scale);
                    let mut trunk = commands.spawn((
                        Mesh3d(mesh.trunk.clone()),
                        MeshMaterial3d(surface.bark.clone()),
                        bpose,
                        ChildOf(parent),
                    ));
                    if lod != Lod::Far {
                        trunk.insert(SightlineTrunk {
                            source: TrunkSource::World {
                                at: stem.at,
                                offset: corner_xz,
                            },
                            radius: (ext.x * scale * 0.40).clamp(0.45, 1.15),
                            bottom: -0.20,
                            top: ext.y * scale * height_mul,
                            solid: surface.bark.clone(),
                        });
                    }
                    let mut crown = commands.spawn((
                        Mesh3d(mesh.crown.clone()),
                        MeshMaterial3d(surface.foliage.clone()),
                        bpose,
                        ChildOf(parent),
                    ));
                    if lod != Lod::Far {
                        crown.insert(Crown {
                            at: stem.at,
                            offset: corner_xz,
                            sway: (lod == Lod::Near).then_some(yaw),
                            radius: ext.x * scale,
                            bottom: ext.y * scale * height_mul * 0.22,
                            top: ext.y * scale * height_mul,
                            fade: Some(CrownFade {
                                solid: surface.foliage.clone(),
                                steps: fade_steps.clone(),
                            }),
                        });
                    }
                    continue;
                }
            }

            let catalog = if item.mature { &self.woodland } else { normal };
            let mesh = catalog.model(form, variant, lod);
            let surface = &catalog.surfaces[form];
            let mut trunk = commands.spawn((
                Mesh3d(mesh.trunk.clone()),
                MeshMaterial3d(surface.bark.clone()),
                pose,
                ChildOf(parent),
            ));
            if lod != Lod::Far {
                trunk.insert(SightlineTrunk {
                    source: TrunkSource::World {
                        at: stem.at,
                        offset: corner_xz,
                    },
                    radius: (0.72 * scale).clamp(0.45, 1.15),
                    bottom: -0.20,
                    top: if form == 0 { 5.1 * scale } else { 6.0 * scale },
                    solid: surface.bark.clone(),
                });
            }
            let mut crown = commands.spawn((
                Mesh3d(mesh.crown.clone()),
                MeshMaterial3d(surface.foliage.clone()),
                pose,
                ChildOf(parent),
            ));
            if lod != Lod::Far {
                crown.insert(Crown {
                    at: stem.at,
                    offset: corner_xz,
                    sway: (lod == Lod::Near).then_some(yaw),
                    radius: if item.mature {
                        item.woodland_radius
                    } else if form == 0 {
                        2.05 * scale
                    } else {
                        1.48 * scale
                    },
                    bottom: if form == 0 { 1.72 * scale } else { 2.1 * scale },
                    top: if form == 0 { 5.1 * scale } else { 6.0 * scale },
                    fade: Some(CrownFade {
                        solid: surface.foliage.clone(),
                        steps: catalog.fades[form].clone(),
                    }),
                });
            }
        }
    }

    #[allow(dead_code, clippy::too_many_arguments)]
    pub(super) fn plant_natural(
        &self,
        commands: &mut Commands,
        world: &Sandbox,
        stems: &[CanopyStem],
        (coord, parent): (ChunkCoord, Entity),
        lod: Lod,
        terrain_height: impl Fn(f32, f32) -> f32,
        blocked: impl Fn(Point) -> bool,
    ) {
        let prepared = prepare_natural_stems(
            world,
            coord,
            stems,
            self.prepared_config(),
            terrain_height,
            blocked,
        );
        self.plant_prepared_natural(commands, world, &prepared, parent, lod);
    }
}

fn forest_supports_crown(
    at: Point,
    offset: Vec2,
    radius: f32,
    mut forest: impl FnMut(Point) -> bool,
) -> bool {
    let limit = (radius + offset.abs().max_element() + 0.5).ceil() as i32;
    let radius_squared = radius * radius;
    for y in -limit..=limit {
        for x in -limit..=limit {
            // The crown may reach a tile corner even when its center is clear.
            let nearest = ((Vec2::new(x as f32, y as f32) - offset).abs() - 0.5).max(Vec2::ZERO);
            if nearest.length_squared() <= radius_squared && !forest(Point::new(at.x + x, at.y + y))
            {
                return false;
            }
        }
    }
    true
}

fn projected_extent(mesh: &Mesh) -> Vec2 {
    let Some(VertexAttributeValues::Float32x3(points)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        unreachable!("tree models use three dimensional positions");
    };
    points.iter().fold(Vec2::ZERO, |max, &[x, y, z]| {
        max.max(Vec2::new(x.hypot(z), y))
    })
}

fn supplemental_canopy_stems(
    world: &Sandbox,
    coord: ChunkCoord,
    existing: &[CanopyStem],
    blocked: &impl Fn(Point) -> bool,
) -> Vec<CanopyStem> {
    let origin = coord.origin();
    let seed = world.seed() ^ 0x72EE_CA40;
    let mut added: Vec<CanopyStem> = Vec::new();
    let far_from_trees = |p: Point, min_sq: i32, added: &[CanopyStem]| {
        existing.iter().chain(added.iter()).all(|s| {
            let dx = s.at.x - p.x;
            let dy = s.at.y - p.y;
            dx * dx + dy * dy >= min_sq
        })
    };
    for lz in (1..CHUNK_SIZE - 1).step_by(2) {
        for lx in (1..CHUNK_SIZE - 1).step_by(2) {
            let p = Point::new(origin.x + lx, origin.y + lz);
            if blocked(p) {
                continue;
            }
            let tile = world.tile(p);
            if tile.feature.is_some() {
                continue;
            }
            let h = super::visual_sample(seed, p);
            match tile.terrain {
                Terrain::Forest => {
                    // Fill woodland mid-story gaps with smaller oak/birch saplings while keeping
                    // clear walking paths and zero overlap with existing trunks.
                    if !h.is_multiple_of(5) || !far_from_trees(p, 9, &added) {
                        continue;
                    }
                    let clear_3x3 = (-1..=1).all(|dz| {
                        (-1..=1).all(|dx| {
                            let np = Point::new(p.x + dx, p.y + dz);
                            let n = world.tile(np);
                            !blocked(np)
                                && n.feature.is_none()
                                && matches!(n.terrain, Terrain::Forest | Terrain::Grass)
                        })
                    });
                    if !clear_3x3 {
                        continue;
                    }
                    added.push(CanopyStem {
                        at: p,
                        kind: if (h >> 8).is_multiple_of(3) {
                            CanopyKind::Birch
                        } else {
                            CanopyKind::Oak
                        },
                        variant: ((h >> 16) & 0xff) as u8,
                        maturity: 70 + ((h >> 24) % 120) as u8,
                    });
                }
                Terrain::Grass => {
                    // Organic shade-tree groves on wide open grass / park / rural stretches only
                    // (strict 5x5 clearance from roads, sidewalks, buildings, water, and doors).
                    let grove = (p.x as f32 * 0.085 + p.y as f32 * 0.062).sin()
                        + (p.x as f32 * 0.048 - p.y as f32 * 0.091).cos();
                    if grove < 0.25 || !h.is_multiple_of(11) || !far_from_trees(p, 25, &added) {
                        continue;
                    }
                    let clear_5x5 = (-2..=2).all(|dz| {
                        (-2..=2).all(|dx| {
                            let np = Point::new(p.x + dx, p.y + dz);
                            let n = world.tile(np);
                            !blocked(np)
                                && n.feature.is_none()
                                && matches!(n.terrain, Terrain::Grass | Terrain::Forest)
                        })
                    });
                    if !clear_5x5 {
                        continue;
                    }
                    added.push(CanopyStem {
                        at: p,
                        kind: if (h >> 8) & 1 == 0 {
                            CanopyKind::Oak
                        } else {
                            CanopyKind::Birch
                        },
                        variant: ((h >> 16) & 0xff) as u8,
                        maturity: 110 + ((h >> 24) % 130) as u8,
                    });
                }
                _ => {}
            }
        }
    }
    added
}

pub(super) fn placement(stem: &CanopyStem, coord: ChunkCoord) -> Transform {
    let v = stem.variant;
    let corner = Vec3::new(
        if v & 1 == 0 { 0.29 } else { -0.29 },
        0.,
        if v & 2 == 0 { 0.29 } else { -0.29 },
    );
    Transform::from_translation(ground_rel(stem.at, coord.origin()) + corner)
        .with_rotation(Quat::from_rotation_y(f32::from(v) * TAU / 256.))
        .with_scale(Vec3::splat(0.84 + 0.56 * f32::from(stem.maturity) / 255.))
}

#[derive(Component)]
struct Crown {
    at: Point,
    offset: Vec2,
    sway: Option<f32>,
    radius: f32,
    bottom: f32,
    top: f32,
    fade: Option<CrownFade>,
}

/// Marks an imported `.glb` tree scene root (e.g. `urban_plaza_linden_tree.glb`) whose descendant
/// trunk and canopy meshes should participate in ArchViz/camera sightline Bayer dithering.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct SightlineTreeRoot {
    pub(crate) radius: f32,
    pub(crate) bottom: f32,
    pub(crate) top: f32,
}

#[derive(Component)]
struct SightlineTreeBound;

#[derive(Clone, Copy, Debug)]
enum TrunkSource {
    World { at: Point, offset: Vec2 },
    ImportedRoot(Entity),
}

#[derive(Component, Clone)]
struct SightlineTrunk {
    source: TrunkSource,
    radius: f32,
    bottom: f32,
    top: f32,
    solid: Handle<StandardMaterial>,
}

/// Evaluate `(radial_t, step_idx)` for a tree crown or trunk occluder against the active camera-to-player
/// sightline (`step_idx`: `0 = 84% dither`, `1 = 60%`, `2 = 32%`, `3 = 0% solid`).
#[allow(clippy::too_many_arguments)]
pub fn eval_sightline_fade_step(
    delta_xz: Vec2,
    heading_xz: Vec2,
    ray_len_xz: f32,
    ray_y: f32,
    eye_y: f32,
    base_y: f32,
    radius: f32,
    bottom: f32,
    top: f32,
    is_trunk: bool,
    archviz: bool,
) -> (f32, usize) {
    let along = delta_xz.dot(heading_xz);
    let altitude = eye_y + along * ray_y / ray_len_xz - base_y;
    let perp = delta_xz.perp_dot(heading_xz).abs();
    let (clear_r, feather_band, in_span, in_alt) = if is_trunk {
        if archviz {
            let cone = (along.max(0.0) * 0.06).min(0.65);
            (
                radius.max(0.75) + 0.55 + cone,
                0.95_f32,
                along > 0.20 && along < ray_len_xz + 0.45,
                altitude > bottom - 0.65 && altitude < top + 0.85,
            )
        } else {
            (
                radius.max(0.45) + 0.40,
                0.65_f32,
                along > 0.35 && along < ray_len_xz,
                altitude > bottom - 0.55 && altitude < top + 0.65,
            )
        }
    } else {
        let cone_expand = (along.max(0.0) * 0.045).min(1.25);
        (
            radius + 1.35 + cone_expand,
            2.6_f32,
            along > -1.35 && along < ray_len_xz,
            altitude > bottom - 1.15 && altitude < top + 1.10,
        )
    };
    let radial_t = if in_span && in_alt && perp < clear_r + feather_band {
        ((perp - (clear_r * 0.55)) / (clear_r * 0.45 + feather_band)).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let step_idx = if radial_t < 0.34 {
        0
    } else if radial_t < 0.66 {
        1
    } else if radial_t < 0.96 {
        2
    } else {
        3
    };
    (radial_t, step_idx)
}

/// Uniform payload for `assets/shaders/canopy_dither.wesl` screen-door 4x4 Bayer cutout.
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct CanopyDitherParams {
    /// `.x` = cutaway fade_out `[0..1]` (`0.0` solid canopy, `1.0` fully dithered away).
    pub params: Vec4,
}

/// Screen-door Bayer dither extension replacing transparent blend overdraw on foliage.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct CanopyDitherExt {
    #[uniform(100)]
    pub dither: CanopyDitherParams,
}

impl MaterialExtension for CanopyDitherExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/canopy_dither.wesl".into()
    }

    fn enable_prepass() -> bool {
        false
    }
}

pub type CanopyDitherMaterial = ExtendedMaterial<StandardMaterial, CanopyDitherExt>;

#[derive(Resource, Default)]
struct CanopyDitherCache {
    sets: HashMap<AssetId<StandardMaterial>, [Handle<CanopyDitherMaterial>; 4]>,
}

fn get_or_build_dither_set(
    cache: &mut CanopyDitherCache,
    solid_id: AssetId<StandardMaterial>,
    std_materials: &Assets<StandardMaterial>,
    dither_materials: &mut Assets<CanopyDitherMaterial>,
) -> Option<[Handle<CanopyDitherMaterial>; 4]> {
    if let Some(existing) = cache.sets.get(&solid_id) {
        return Some(existing.clone());
    }
    let mut base = std_materials.get(solid_id)?.clone();
    base.opaque_render_method = OpaqueRendererMethod::Forward;
    if !matches!(base.alpha_mode, AlphaMode::Mask(_) | AlphaMode::Opaque) {
        base.alpha_mode = AlphaMode::Mask(0.36);
    }
    // 4 cached Bayer screen-door cutaway steps: inner core (84% cut), mid veil (60% cut),
    // outer halo (32% cut), and solid canopy (0% cut) — zero transparent blend overdraw!
    let set = [0.84_f32, 0.60, 0.32, 0.0].map(|fade_out| {
        dither_materials.add(ExtendedMaterial {
            base: base.clone(),
            extension: CanopyDitherExt {
                dither: CanopyDitherParams {
                    params: Vec4::new(fade_out, 0.0, 0.0, 0.0),
                },
            },
        })
    });
    cache.sets.insert(solid_id, set.clone());
    Some(set)
}

fn build_fade_steps(
    materials: &mut Assets<StandardMaterial>,
    solid: &Handle<StandardMaterial>,
) -> [Handle<StandardMaterial>; 3] {
    let base = materials
        .get(solid)
        .expect("crown foliage material")
        .clone();
    // Masked cutout fallback steps (zero transparent blend overdraw on foliage when Bayer extension
    // materials are absent in bare headless apps).
    [0.86_f32, 0.72, 0.56].map(|cutoff| {
        let mut mat = base.clone();
        mat.alpha_mode = AlphaMode::Mask(cutoff);
        mat.depth_bias = -0.002;
        materials.add(mat)
    })
}

struct CrownFade {
    solid: Handle<StandardMaterial>,
    steps: [Handle<StandardMaterial>; 3],
}

pub(super) fn install(app: &mut App) {
    if !app.is_plugin_added::<MaterialPlugin<CanopyDitherMaterial>>() {
        if app.is_plugin_added::<AssetPlugin>() {
            app.add_plugins(MaterialPlugin::<CanopyDitherMaterial>::default());
        } else {
            app.init_asset::<CanopyDitherMaterial>();
        }
    }
    app.init_resource::<CanopyDitherCache>()
        .allow_ambiguous_resource::<Assets<CanopyDitherMaterial>>()
        .add_systems(
            PostUpdate,
            (bind_imported_sightline_trees, clear_sight)
                .chain()
                .before(bevy::transform::TransformSystems::Propagate)
                .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility)
                .run_if(resource_exists::<Expedition>),
        );
}

#[allow(clippy::type_complexity)]
fn bind_imported_sightline_trees(
    mut commands: Commands,
    roots: Query<
        (
            Entity,
            &SightlineTreeRoot,
            Has<super::mesh_lod::ImportLodPath>,
            Has<super::mesh_lod::ImportLodDone>,
        ),
        Without<SightlineTreeBound>,
    >,
    children_q: Query<&Children>,
    meshes_q: Query<
        &MeshMaterial3d<StandardMaterial>,
        (With<Mesh3d>, Without<SightlineTrunk>, Without<Crown>),
    >,
) {
    for (root, spec, has_lod_path, lod_done) in &roots {
        // Wait for `mesh_lod::attach_import_lods` when present so LOD0/LOD1/LOD2 siblings bind together.
        if has_lod_path && !lod_done {
            continue;
        }
        let mut bound_any = false;
        for desc in children_q.iter_descendants(root) {
            let Ok(mat) = meshes_q.get(desc) else {
                continue;
            };
            commands.entity(desc).insert(SightlineTrunk {
                source: TrunkSource::ImportedRoot(root),
                radius: spec.radius,
                bottom: spec.bottom,
                top: spec.top,
                solid: mat.0.clone(),
            });
            bound_any = true;
        }
        if bound_any {
            commands.entity(root).insert(SightlineTreeBound);
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn clear_sight(
    mut commands: Commands,
    expedition: Res<Expedition>,
    camera: Query<(&GlobalTransform, &Projection), With<Camera3d>>,
    explorer: Query<
        &Transform,
        (
            With<crate::ExplorerView>,
            Without<Crown>,
            Without<SightlineTrunk>,
        ),
    >,
    tree_roots: Query<&GlobalTransform, With<SightlineTreeRoot>>,
    std_materials: Option<Res<Assets<StandardMaterial>>>,
    mut dither_materials: Option<ResMut<Assets<CanopyDitherMaterial>>>,
    mut dither_cache: Option<ResMut<CanopyDitherCache>>,
    mut std_crowns: Query<
        (
            Entity,
            &Crown,
            &mut Visibility,
            &mut Transform,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        (
            Without<MeshMaterial3d<CanopyDitherMaterial>>,
            Without<SightlineTrunk>,
        ),
    >,
    mut dither_crowns: Query<
        (
            Entity,
            &Crown,
            &mut Visibility,
            &mut Transform,
            &mut MeshMaterial3d<CanopyDitherMaterial>,
        ),
        (
            Without<MeshMaterial3d<StandardMaterial>>,
            Without<SightlineTrunk>,
        ),
    >,
    mut std_trunks: Query<
        (Entity, &SightlineTrunk, &Transform, &mut Visibility),
        (
            With<MeshMaterial3d<StandardMaterial>>,
            Without<MeshMaterial3d<CanopyDitherMaterial>>,
            Without<Crown>,
        ),
    >,
    mut dither_trunks: Query<
        (
            Entity,
            &SightlineTrunk,
            &Transform,
            &mut Visibility,
            &mut MeshMaterial3d<CanopyDitherMaterial>,
        ),
        (Without<MeshMaterial3d<StandardMaterial>>, Without<Crown>),
    >,
) {
    let Ok((camera, projection)) = camera.single() else {
        return;
    };
    let world = &expedition.world;
    let render_origin = expedition.render_origin;
    let player = world.player();
    let archviz = !matches!(projection, Projection::Orthographic(_));
    let eye = if let Ok(tf) = explorer.single() {
        tf.translation + Vec3::Y * 1.15
    } else {
        let mut p =
            ground_rel(player, render_origin) + Vec3::Y * (1.35 + crate::explorer_elevation(world));
        p.y += terrain_y(world, player, 0.0, 0.0);
        p
    };
    // Orthographic cameras project parallel rays along `camera.back()`, not perspective rays to `translation`.
    let ray = if matches!(projection, Projection::Orthographic(_)) {
        camera.back().as_vec3() * 96.0
    } else {
        camera.translation() - eye
    };
    let length = ray.xz().length().max(0.01);
    let heading = ray.xz() / length;
    let time =
        (expedition.world.inhabitant_tick() % 4096) as f32 + expedition.world.tick_fraction();

    let eval_crown = |c: &Crown, pose_y: f32| -> (f32, usize) {
        let crown_local_xz = ground_rel(c.at, render_origin).xz() + c.offset;
        eval_sightline_fade_step(
            crown_local_xz - eye.xz(),
            heading,
            length,
            ray.y,
            eye.y,
            pose_y,
            c.radius,
            c.bottom,
            c.top,
            false,
            archviz,
        )
    };

    let eval_trunk = |t: &SightlineTrunk, pose_y: f32| -> (f32, usize) {
        let (delta_xz, base_y) = match t.source {
            TrunkSource::World { at, offset } => {
                let local_xz = ground_rel(at, render_origin).xz() + offset;
                (local_xz - eye.xz(), pose_y)
            }
            TrunkSource::ImportedRoot(root) => {
                let Ok(gtf) = tree_roots.get(root) else {
                    return (1.0, 3);
                };
                let pos = gtf.translation();
                (pos.xz() - eye.xz(), pos.y)
            }
        };
        eval_sightline_fade_step(
            delta_xz, heading, length, ray.y, eye.y, base_y, t.radius, t.bottom, t.top, true,
            archviz,
        )
    };

    // Keep non-blocking tree crowns on fast Deferred `StandardMaterial`; only swap into Forward
    // `CanopyDitherMaterial` while actually intercepting the camera-to-player sightline.
    for (ent, c, mut visible, mut pose, mut material) in &mut std_crowns {
        let (radial_t, step_idx) = eval_crown(c, pose.translation.y);
        let target = if let Some(fade) = &c.fade {
            if step_idx < 3 {
                if let (Some(std_mats), Some(dither_mats), Some(cache)) = (
                    std_materials.as_deref(),
                    dither_materials.as_deref_mut(),
                    dither_cache.as_deref_mut(),
                ) && let Some(set) =
                    get_or_build_dither_set(cache, fade.solid.id(), std_mats, dither_mats)
                {
                    commands
                        .entity(ent)
                        .remove::<MeshMaterial3d<StandardMaterial>>()
                        .insert(MeshMaterial3d(set[step_idx].clone()));
                } else {
                    let wanted = &fade.steps[step_idx];
                    if material.0 != *wanted {
                        material.0 = wanted.clone();
                    }
                }
            } else if material.0 != fade.solid {
                material.0 = fade.solid.clone();
            }
            Visibility::Inherited
        } else if radial_t < 0.5 {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if *visible != target {
            *visible = target;
        }
        if let Some(yaw) = c.sway {
            let wind = 0.005 * (time * 0.72 + yaw).sin() + 0.002 * (time * 1.19 + yaw * 0.64).sin();
            pose.rotation = Quat::from_rotation_z(wind) * Quat::from_rotation_y(yaw);
        }
    }

    for (ent, c, mut visible, mut pose, mut material) in &mut dither_crowns {
        let (radial_t, step_idx) = eval_crown(c, pose.translation.y);
        let target = if let Some(fade) = &c.fade {
            if step_idx < 3 {
                if let (Some(std_mats), Some(dither_mats), Some(cache)) = (
                    std_materials.as_deref(),
                    dither_materials.as_deref_mut(),
                    dither_cache.as_deref_mut(),
                ) && let Some(set) =
                    get_or_build_dither_set(cache, fade.solid.id(), std_mats, dither_mats)
                {
                    let wanted = &set[step_idx];
                    if material.0 != *wanted {
                        material.0 = wanted.clone();
                    }
                }
            } else {
                commands
                    .entity(ent)
                    .remove::<MeshMaterial3d<CanopyDitherMaterial>>()
                    .insert(MeshMaterial3d(fade.solid.clone()));
            }
            Visibility::Inherited
        } else if radial_t < 0.5 {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if *visible != target {
            *visible = target;
        }
        if let Some(yaw) = c.sway {
            let wind = 0.005 * (time * 0.72 + yaw).sin() + 0.002 * (time * 1.19 + yaw * 0.64).sin();
            pose.rotation = Quat::from_rotation_z(wind) * Quat::from_rotation_y(yaw);
        }
    }

    // ArchViz & camera-ray foreground tree-trunk Bayer dither (covers both procedural bark trunks
    // and imported `urban_plaza_linden_tree.glb` meshes; keeps non-blocking trunks on StandardMaterial).
    for (ent, trunk, pose, mut visible) in &mut std_trunks {
        let (radial_t, step_idx) = eval_trunk(trunk, pose.translation.y);
        if step_idx < 3 {
            if let (Some(std_mats), Some(dither_mats), Some(cache)) = (
                std_materials.as_deref(),
                dither_materials.as_deref_mut(),
                dither_cache.as_deref_mut(),
            ) && let Some(set) =
                get_or_build_dither_set(cache, trunk.solid.id(), std_mats, dither_mats)
            {
                commands
                    .entity(ent)
                    .remove::<MeshMaterial3d<StandardMaterial>>()
                    .insert(MeshMaterial3d(set[step_idx].clone()));
                visible.set_if_neq(Visibility::Inherited);
            } else {
                visible.set_if_neq(if radial_t < 0.5 {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                });
            }
        } else {
            visible.set_if_neq(Visibility::Inherited);
        }
    }

    for (ent, trunk, pose, mut visible, mut material) in &mut dither_trunks {
        let (_, step_idx) = eval_trunk(trunk, pose.translation.y);
        if step_idx < 3 {
            if let (Some(std_mats), Some(dither_mats), Some(cache)) = (
                std_materials.as_deref(),
                dither_materials.as_deref_mut(),
                dither_cache.as_deref_mut(),
            ) && let Some(set) =
                get_or_build_dither_set(cache, trunk.solid.id(), std_mats, dither_mats)
            {
                let wanted = &set[step_idx];
                if material.0 != *wanted {
                    material.0 = wanted.clone();
                }
            }
            visible.set_if_neq(Visibility::Inherited);
        } else {
            commands
                .entity(ent)
                .remove::<MeshMaterial3d<CanopyDitherMaterial>>()
                .insert(MeshMaterial3d(trunk.solid.clone()));
            visible.set_if_neq(Visibility::Inherited);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mature_woodland_adds_crown_area_at_the_existing_tree_budget() {
        for kind in [CanopyKind::Oak, CanopyKind::Birch] {
            for variant in 0..FORMS {
                let mut legacy_radius = 0.0_f32;
                let mut mature_radius = 0.0_f32;
                for lod in [Lod::Near, Lod::Mid, Lod::Far] {
                    let (old_bark, old_crown) = refined::grounded_model(kind, variant, lod);
                    let (new_bark, new_crown) = refined::woodland_model(kind, variant, lod);
                    let extent = |bark, crown| projected_extent(bark).max(projected_extent(crown));
                    let earlier = extent(&old_bark, &old_crown);
                    let grown = extent(&new_bark, &new_crown);
                    legacy_radius = legacy_radius.max(earlier.x);
                    mature_radius = mature_radius.max(grown.x);
                    for (old, new) in [(&old_bark, &new_bark), (&old_crown, &new_crown)] {
                        assert_eq!(old.indices().unwrap().len(), new.indices().unwrap().len());
                        assert_eq!(old.count_vertices(), new.count_vertices());
                    }
                    let positions = |bark: &Mesh| {
                        let Some(VertexAttributeValues::Float32x3(vertices)) =
                            bark.attribute(Mesh::ATTRIBUTE_POSITION)
                        else {
                            panic!("bark has no positions");
                        };
                        vertices
                            .iter()
                            .copied()
                            .filter(|p| p[1] < 0.80)
                            .collect::<Vec<_>>()
                    };
                    assert_eq!(positions(&old_bark), positions(&new_bark));
                }
                assert!(mature_radius >= 1.12 * legacy_radius);
                assert!(mature_radius * 1.23 + 0.29 + 0.5 <= CROWN_HALO as f32);
                println!(
                    "{kind:?} form {variant} crown radius {legacy_radius:.5} -> {mature_radius:.5}"
                );
            }
        }
    }

    #[test]
    fn woodland_crown_checks_intersected_tiles_across_signed_chunk_boundaries() {
        let at = Point::new(-24, -24);
        let forest = |point: Point| point.x >= -24;
        assert!(!forest_supports_crown(at, Vec2::splat(0.29), 2.4, forest));
        let at = Point::new(-20, -24);
        assert!(forest_supports_crown(at, Vec2::splat(-0.29), 2.4, forest));
    }

    #[test]
    fn street_elms_keep_clear_trunks_and_a_shared_vase_crown() {
        for variant in 0..FORMS {
            let mut previous_triangles = usize::MAX;
            let mut reference: Option<Vec2> = None;
            for (lod, budget) in [(Lod::Near, 1550), (Lod::Mid, 850), (Lod::Far, 300)] {
                let (bark, crown, crown_floor) = refined::street_elm(variant, lod);
                let extent = projected_extent(&bark).max(projected_extent(&crown));
                assert!((2.64..=2.681).contains(&extent.x));
                assert!((7.15..=7.201).contains(&extent.y));
                assert!(crown_floor / extent.y > 0.39);
                assert!(6.8 * crown_floor / extent.y >= 2.6);
                if let Some(near) = reference {
                    assert!(near.distance(extent) < 0.05);
                } else {
                    reference = Some(extent);
                }
                let Some(VertexAttributeValues::Float32x3(vertices)) =
                    bark.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    panic!("missing elm bark");
                };
                assert!(vertices.iter().any(|p| p[1] == 0.0));
                assert!(
                    vertices
                        .iter()
                        .filter(|p| p[1] < 0.39 * extent.y)
                        .all(|p| p[0].hypot(p[2]) < 0.29)
                );
                assert!(bark.attribute(Mesh::ATTRIBUTE_TANGENT).is_some());
                let triangles =
                    (bark.indices().unwrap().len() + crown.indices().unwrap().len()) / 3;
                assert!(
                    triangles <= budget && triangles < previous_triangles,
                    "{lod:?}: {triangles}"
                );
                previous_triangles = triangles;
            }
        }
    }

    #[test]
    fn compact_birch_meshes_fit_the_same_planted_envelope_at_every_detail() {
        for variant in 0..FORMS {
            let mut previous = usize::MAX;
            for lod in [Lod::Near, Lod::Mid, Lod::Far] {
                let (trunk, crown) = refined::compact_birch(variant, lod);
                let extent = projected_extent(&trunk).max(projected_extent(&crown));
                assert!((1.16..=1.401).contains(&extent.x));
                assert!((3.96..=4.201).contains(&extent.y));
                assert!(trunk.attribute(Mesh::ATTRIBUTE_TANGENT).is_some());
                let mut mikkt = trunk.clone();
                mikkt.generate_tangents().unwrap();
                let Some(VertexAttributeValues::Float32x4(actual)) =
                    trunk.attribute(Mesh::ATTRIBUTE_TANGENT)
                else {
                    panic!("missing bark tangents");
                };
                let Some(VertexAttributeValues::Float32x4(expected)) =
                    mikkt.attribute(Mesh::ATTRIBUTE_TANGENT)
                else {
                    panic!("missing mikkt bark tangents");
                };
                assert_eq!(actual.len(), expected.len());
                for (a, e) in actual.iter().zip(expected) {
                    // Handedness (w) must match Bevy MikkTSpace (-1 for +uv.y upward) so
                    // OpenGL +G = up normal maps tilt bumps toward -dP/dv consistently.
                    assert_eq!(a[3], e[3]);
                }
                let triangles =
                    (trunk.indices().unwrap().len() + crown.indices().unwrap().len()) / 3;
                assert!(triangles < previous && triangles <= 1100);
                previous = triangles;
            }
        }
    }

    #[test]
    fn refined_canopies_keep_their_species_envelopes_and_lod_budgets() {
        for (kind, radius, height, budget) in [
            (CanopyKind::Oak, 2.05, 5.10, [1200, 500, 270]),
            (CanopyKind::Birch, 1.48, 6.00, [1350, 580, 310]),
        ] {
            for variant in 0..FORMS {
                for (lod, limit) in [Lod::Near, Lod::Mid, Lod::Far].into_iter().zip(budget) {
                    let (bark, crown) = refined::model(kind, variant, lod);
                    let extent = projected_extent(&bark).max(projected_extent(&crown));
                    assert!(extent.x <= radius + 0.001 && extent.x > 0.85 * radius);
                    assert!(extent.y <= height + 0.001 && extent.y > 0.85 * height);
                    assert!(bark.attribute(Mesh::ATTRIBUTE_TANGENT).is_some());
                    let triangles =
                        (bark.indices().unwrap().len() + crown.indices().unwrap().len()) / 3;
                    assert!(
                        triangles <= limit,
                        "{kind:?} {lod:?} uses {triangles} triangles"
                    );
                }
            }
        }
        for variant in 0..FORMS {
            let (bark, crown, fruit) = refined::orchard(variant);
            let extent = projected_extent(&bark).max(projected_extent(&crown));
            assert!(extent.x <= 0.701 && extent.y <= 2.101);
            assert_eq!(fruit.len(), 7);
            for (i, socket) in fruit.iter().enumerate() {
                assert!(socket.xz().length() < 0.55 && (1.1..1.6).contains(&socket.y));
                assert!(
                    fruit[..i]
                        .iter()
                        .all(|other| other.distance(*socket) > 0.20)
                );
            }
        }
    }

    #[test]
    fn mature_trees_have_lit_branch_geometry_and_lighter_distant_foliage() {
        for kind in [CanopyKind::Oak, CanopyKind::Birch] {
            for variant in 0..FORMS {
                let mut totals = Vec::new();
                for lod in [Lod::Near, Lod::Mid, Lod::Far] {
                    let (bark, canopy) = model(kind, variant, lod);
                    let Some(VertexAttributeValues::Float32x3(vertices)) =
                        bark.attribute(Mesh::ATTRIBUTE_POSITION)
                    else {
                        panic!("missing trunk vertices")
                    };
                    let height = vertices.iter().map(|p| p[1]).fold(0., f32::max);
                    assert!(height > 4. && height < 6.);
                    let Some(VertexAttributeValues::Float32x2(uv)) =
                        canopy.attribute(Mesh::ATTRIBUTE_UV_0)
                    else {
                        panic!("missing spray UVs")
                    };
                    assert!(uv.iter().flatten().all(|v| (0.0..=1.0).contains(v)));
                    assert!(canopy.attribute(Mesh::ATTRIBUTE_COLOR).is_some());
                    let branches = bark.indices().unwrap().len() / 3;
                    let leaves = canopy.indices().unwrap().len() / 3;
                    if variant == 0 {
                        eprintln!(
                            "{kind:?} {lod:?} trunk/branch triangles={branches}, bough triangles={leaves}"
                        );
                    }
                    totals.push(branches + leaves);
                }
                assert!(totals[0] < 1200 && totals[1] * 2 < totals[0] && totals[2] < totals[1]);
            }
        }
    }

    #[test]
    fn canopy_cutaway_fade_uses_masked_bayer_dither_never_alpha_blend() {
        let mut std_mats = Assets::<StandardMaterial>::default();
        let solid = std_mats.add(StandardMaterial {
            base_color: Color::linear_rgb(0.86, 0.90, 0.78),
            alpha_mode: AlphaMode::Mask(0.36),
            ..default()
        });
        let steps = build_fade_steps(&mut std_mats, &solid);
        for handle in &steps {
            let mat = std_mats.get(handle).expect("fade step material");
            assert!(
                matches!(mat.alpha_mode, AlphaMode::Mask(_) | AlphaMode::Opaque),
                "canopy cutaway step must not use AlphaMode::Blend, got {:?}",
                mat.alpha_mode
            );
        }

        let mut dither_mats = Assets::<CanopyDitherMaterial>::default();
        let mut cache = CanopyDitherCache::default();
        let set = get_or_build_dither_set(&mut cache, solid.id(), &std_mats, &mut dither_mats)
            .expect("dither set built");
        let fades: Vec<f32> = set
            .iter()
            .map(|h| {
                let m = dither_mats.get(h).expect("dither mat");
                assert!(matches!(
                    m.base.alpha_mode,
                    AlphaMode::Mask(_) | AlphaMode::Opaque
                ));
                m.extension.dither.params.x
            })
            .collect();
        assert!(fades[0] > fades[1] && fades[1] > fades[2] && fades[3] == 0.0);
    }

    #[test]
    fn archviz_foreground_tree_trunk_and_plaza_linden_bayer_dither_on_sightline() {
        let mut app = App::new();
        app.init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<CanopyDitherMaterial>>()
            .init_resource::<CanopyDitherCache>()
            .insert_resource(Expedition::test_instance(Sandbox::new(42)))
            .add_systems(
                PostUpdate,
                (bind_imported_sightline_trees, clear_sight).chain(),
            );

        let player = app.world().resource::<Expedition>().world.player();
        let origin = app.world().resource::<Expedition>().render_origin;
        let player_local = ground_rel(player, origin);
        let bark_mat = app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial::default());

        // Perspective ArchViz camera 4 m south (+Z) looking north toward the player.
        let cam_pos = player_local + Vec3::new(0.0, 2.0, 4.0);
        let camera = app
            .world_mut()
            .spawn((
                Camera3d::default(),
                Projection::Perspective(PerspectiveProjection::default()),
                GlobalTransform::from_translation(cam_pos),
            ))
            .id();
        app.world_mut().spawn((
            crate::ExplorerView,
            Transform::from_translation(player_local),
        ));

        // Procedural bark trunk directly between camera and player (+2 m Z).
        let blocking_pt = Point::new(player.x, player.y + 2);
        let blocking_trunk = app
            .world_mut()
            .spawn((
                Mesh3d(Handle::default()),
                MeshMaterial3d(bark_mat.clone()),
                Transform::from_translation(ground_rel(blocking_pt, origin)),
                Visibility::Inherited,
                SightlineTrunk {
                    source: TrunkSource::World {
                        at: blocking_pt,
                        offset: Vec2::ZERO,
                    },
                    radius: 0.72,
                    bottom: -0.2,
                    top: 5.5,
                    solid: bark_mat.clone(),
                },
            ))
            .id();

        // Imported `urban_plaza_linden_tree.glb` scene hierarchy directly in sightline (+1.8 m Z).
        let linden_root = app
            .world_mut()
            .spawn((
                SightlineTreeRoot {
                    radius: 1.45,
                    bottom: -0.25,
                    top: 6.4,
                },
                GlobalTransform::from_translation(player_local + Vec3::new(0.0, 0.625, 1.8)),
                Visibility::Inherited,
            ))
            .id();
        let linden_mesh = app
            .world_mut()
            .spawn((
                Mesh3d(Handle::default()),
                MeshMaterial3d(bark_mat.clone()),
                Transform::IDENTITY,
                Visibility::Inherited,
                ChildOf(linden_root),
            ))
            .id();

        // Off-axis tree 6 m to the side stays completely solid on StandardMaterial.
        let side_pt = Point::new(player.x + 6, player.y + 2);
        let side_trunk = app
            .world_mut()
            .spawn((
                Mesh3d(Handle::default()),
                MeshMaterial3d(bark_mat.clone()),
                Transform::from_translation(ground_rel(side_pt, origin)),
                Visibility::Inherited,
                SightlineTrunk {
                    source: TrunkSource::World {
                        at: side_pt,
                        offset: Vec2::ZERO,
                    },
                    radius: 0.72,
                    bottom: -0.2,
                    top: 5.5,
                    solid: bark_mat.clone(),
                },
            ))
            .id();

        // Tick twice: tick 1 binds `linden_mesh` and applies Bayer dither to blocking trunk;
        // tick 2 applies Bayer dither to `linden_mesh` as well.
        app.update();
        app.update();

        assert!(
            app.world()
                .get::<MeshMaterial3d<CanopyDitherMaterial>>(blocking_trunk)
                .is_some(),
            "blocking procedural bark trunk must swap to CanopyDitherMaterial"
        );
        assert!(
            app.world()
                .get::<MeshMaterial3d<CanopyDitherMaterial>>(linden_mesh)
                .is_some(),
            "blocking urban_plaza_linden_tree.glb mesh must swap to CanopyDitherMaterial"
        );
        assert!(
            app.world()
                .get::<MeshMaterial3d<StandardMaterial>>(side_trunk)
                .is_some(),
            "off-axis trunk must stay on solid Deferred StandardMaterial"
        );

        // Move camera to the north (-Z) so the south trunks no longer block the sightline -> both restore!
        *app.world_mut().get_mut::<GlobalTransform>(camera).unwrap() =
            GlobalTransform::from_translation(player_local + Vec3::new(0.0, 2.0, -4.0));
        app.update();
        assert!(
            app.world()
                .get::<MeshMaterial3d<StandardMaterial>>(blocking_trunk)
                .is_some(),
            "cleared procedural bark trunk must restore solid StandardMaterial"
        );
        assert!(
            app.world()
                .get::<MeshMaterial3d<StandardMaterial>>(linden_mesh)
                .is_some(),
            "cleared plaza linden mesh must restore solid StandardMaterial"
        );
    }
}

fn direction(angle: f32) -> Vec3 {
    Vec3::new(angle.cos(), 0., angle.sin())
}

fn limb(mesh: &mut Batch, a: Vec3, b: Vec3, r1: f32, r2: f32, shade: [f32; 3], sides: usize) {
    let axis = (b - a).normalize();
    let u = axis
        .cross(if axis.z.abs() < 0.9 { Vec3::Z } else { Vec3::X })
        .normalize();
    let v = axis.cross(u);
    let radial = |i: usize| {
        let angle = i as f32 * TAU / sides as f32;
        u * angle.cos() + v * angle.sin()
    };
    for i in 0..sides {
        let f = radial(i);
        let g = radial(i + 1);
        mesh.face(
            [a + f * r1, a + g * r1, b + g * r2, b + f * r2],
            color(shade, 0.82 + 0.20 * ((i * 3 % 7) as f32 / 6.)),
        );
    }
}

#[derive(Default)]
struct Sprays {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    tints: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Sprays {
    // A cupped blade, with its cutout stem attached to the branch at UV (0.5,1).
    fn spray(&mut self, base: Vec3, yaw: f32, size: Vec2, lift: f32, shade: [f32; 3]) {
        let outward = direction(yaw);
        let across = direction(yaw + FRAC_PI_2);
        let first = self.positions.len() as u32;
        for (row, s) in [0.0, 0.52, 1.0].into_iter().enumerate() {
            let along = base
                + outward * (size.y * (0.54 * s + 0.17 * s * s))
                + Vec3::Y * size.y * (lift * s + 0.23 * (s * std::f32::consts::PI).sin());
            for side in [-1., 1.] {
                let edge =
                    along + across * (0.5 * size.x * side) + Vec3::Y * (size.y * 0.035 * side);
                let n = (Vec3::Y * (0.83 + 0.10 * s) + outward * 0.34 + across * (0.24 * side))
                    .normalize();
                self.positions.push(edge.to_array());
                self.normals.push(n.to_array());
                self.uv.push([(side + 1.) * 0.5, 1. - s]);
                self.tints.push(color(shade, 0.86 + 0.11 * row as f32));
            }
        }
        self.indices
            .extend([0, 3, 2, 0, 1, 3, 2, 5, 4, 2, 3, 5].map(|i| i + first));
    }
    fn mesh(mut self) -> Mesh {
        if !self.positions.is_empty() {
            let (mut min_p, mut max_p) =
                (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
            for &p in &self.positions {
                let v = Vec3::from_array(p);
                min_p = min_p.min(v);
                max_p = max_p.max(v);
            }
            let dome_center = (min_p + max_p) * 0.5 - Vec3::Y * ((max_p.y - min_p.y) * 0.12);
            for (pos, norm) in self.positions.iter().zip(&mut self.normals) {
                let outward = (Vec3::from_array(*pos) - dome_center).normalize_or(Vec3::Y);
                let blended = Vec3::from_array(*norm)
                    .lerp(outward, 0.45)
                    .normalize_or(Vec3::Y);
                *norm = blended.to_array();
            }
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uv);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.tints);
        mesh.insert_indices(Indices::U32(self.indices));
        let _ = mesh.generate_tangents();
        mesh
    }
}

pub(crate) fn orchard_model(variant: usize) -> (Mesh, Mesh) {
    model(CanopyKind::Oak, variant, Lod::Near)
}

fn model(kind: CanopyKind, variant: usize, lod: Lod) -> (Mesh, Mesh) {
    let near = lod == Lod::Near;
    let oak = kind == CanopyKind::Oak;
    let mut bark = Batch::default();
    let mut leaves = Sprays::default();
    let phase = variant as f32 * 1.87;
    let h = if oak { 4.45 } else { 5.36 };
    let spread = if oak { 1.52 } else { 0.96 };
    let radius = if oak { 0.145 } else { 0.106 };
    let wood = if oak {
        [0.34, 0.285, 0.228]
    } else {
        [0.69, 0.695, 0.62]
    };
    let twigs = if oak {
        [0.40, 0.32, 0.235]
    } else {
        [0.40, 0.358, 0.30]
    };
    let green = if oak {
        [0.95, 0.98, 0.82]
    } else {
        [0.97, 1.0, 0.84]
    };
    let spine = |t: f32| Vec3::Y * (h * t) + direction(phase + 0.6 + t * 1.8) * (t * t * 0.32);
    let sides = match lod {
        Lod::Near => 8,
        Lod::Mid => 5,
        Lod::Far => 3,
    };
    let radii = [
        radius * 1.55,
        radius,
        radius * 0.79,
        radius * 0.48,
        radius * 0.14,
    ];
    for (i, t) in [0., 0.10, 0.46, 0.71].into_iter().enumerate() {
        let next = [0.10, 0.46, 0.71, 0.94][i];
        limb(
            &mut bark,
            spine(t),
            spine(next),
            radii[i],
            radii[i + 1],
            wood,
            sides,
        );
    }
    if near {
        let roots = if oak { 5 } else { 3 };
        for i in 0..roots {
            let d = direction(phase + i as f32 * TAU / roots as f32);
            limb(
                &mut bark,
                spine(0.068) + d * radius * 0.42,
                d * radius * 2.75 + Vec3::Y * 0.018,
                radius * 0.55,
                0.023,
                wood,
                5,
            );
        }
        if !oak {
            // Birch lenticels follow short arcs on the actual tapered shaft.
            for i in 0..18 {
                let t = 0.07 + i as f32 * 0.021;
                let r = if t < 0.10 {
                    radius * (1.55 - 5.5 * t)
                } else {
                    radius * (1. - 0.21 * (t - 0.10) / 0.36)
                };
                let a = phase + i as f32 * 2.40;
                let b = a + 0.44 + (i % 3) as f32 * 0.22;
                let p = spine(t);
                bark.face(
                    [
                        p + direction(a) * r,
                        p + direction(b) * r,
                        p + Vec3::Y * 0.014 + direction(b) * r,
                        p + Vec3::Y * 0.023 + direction(a) * r,
                    ],
                    color([0.33, 0.32, 0.28], 0.90),
                );
            }
        }
    }
    let levels = match lod {
        Lod::Near => 11,
        Lod::Mid => 7,
        Lod::Far => 5,
    };
    for i in 0..levels {
        let t = i as f32 / (levels - 1) as f32;
        let yaw = phase + i as f32 * 2.39996;
        let out = direction(yaw);
        let side = direction(yaw + FRAC_PI_2);
        let start = spine(0.34 + 0.49 * t);
        let width = spread * (0.62 + 0.44 * (t * std::f32::consts::PI).sin()) * (1. - 0.32 * t);
        let elbow = start + out * (0.55 * width) + Vec3::Y * (0.27 + 0.23 * t);
        let tip = elbow
            + out * (0.40 * width)
            + side * (width * 0.15 * (yaw + 1.).sin())
            + Vec3::Y * (0.35 + 0.24 * t);
        limb(
            &mut bark,
            start,
            if lod == Lod::Far { tip } else { elbow },
            radius * (0.36 - 0.17 * t),
            radius * (0.23 - 0.1 * t),
            wood,
            sides,
        );
        if lod != Lod::Far {
            limb(&mut bark, elbow, tip, radius * 0.23, 0.019, twigs, 5);
        }
        for (j, sign) in [-1., 1.].into_iter().enumerate() {
            let fork = if lod == Lod::Far {
                tip
            } else {
                tip + side * (sign * width * 0.34) + out * 0.10 + Vec3::Y * 0.18
            };
            if near {
                limb(&mut bark, tip, fork, 0.019, 0.008, twigs, 4);
            }
            let leaf = (if oak { 1.20 } else { 0.96 }) * if lod == Lod::Far { 1.22 } else { 1. };
            let width = leaf * (1. + 0.10 * (yaw + j as f32).cos());
            let size = Vec2::new(width, leaf * 1.10);
            leaves.spray(fork, yaw + sign * 0.94, size, 0.47 + 0.12 * t, green);
            if near {
                leaves.spray(tip, yaw + sign * 0.26, size * 0.89, 0.72, green);
            }
        }
    }
    for i in 0..5 {
        leaves.spray(
            spine(0.88),
            phase + i as f32 * TAU / 5.,
            Vec2::new(1.14, 1.18),
            0.83,
            green,
        );
    }
    (bark.into_mesh(), leaves.mesh())
}
