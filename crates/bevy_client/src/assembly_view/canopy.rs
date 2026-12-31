//! Meter-scale deciduous trees for ordinary streamed habitat. Branches and
//! generated leaf sprays share the same attachment points at each level of detail.
use super::{Batch, Lod, color, ground_rel, grove, terrain_y, weathering};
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

mod foliage;
#[path = "canopy/refined.rs"]
mod refined;
use foliage::{LeafKind, Leaves};

const FORMS: usize = 3;
const TREE_ANISOTROPY: u16 = 8;
const CROWN_HALO: i32 = 6;
const CROWN_TILE_SIDE: usize = (CHUNK_SIZE + 2 * CROWN_HALO) as usize;

struct TreeModel {
    trunk: Handle<Mesh>,
    crown: Handle<Mesh>,
    foliage_floor: f32,
    extent: Vec2,
}

impl TreeModel {
    fn new(meshes: &mut Assets<Mesh>, trunk: Mesh, crown: Mesh) -> Self {
        let Some(VertexAttributeValues::Float32x3(points)) =
            crown.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            unreachable!("generated crowns have positions");
        };
        let foliage_floor = points.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        let extent = projected_extent(&trunk).max(projected_extent(&crown));
        Self {
            extent,
            foliage_floor,
            trunk: meshes.add(trunk),
            crown: meshes.add(crown),
        }
    }
}

/// All fitted, natural and specialist trees share these transforms and bounds.
struct TreeInstance<'a> {
    mesh: &'a TreeModel,
    surface: &'a TreeSurface,
    fade: Option<&'a [Handle<StandardMaterial>; 3]>,
    pose: Transform,
    at: Point,
    offset: Vec2,
    sway: Option<f32>,
}

impl TreeInstance<'_> {
    fn plant(self, commands: &mut Commands, parent: Entity, lod: Lod) {
        let Self {
            mesh,
            surface,
            fade,
            pose,
            at,
            offset,
            sway,
        } = self;
        let radius = mesh.extent.x * pose.scale.x;
        let height = mesh.extent.y * pose.scale.y;
        let mut trunk = commands.spawn((
            Mesh3d(mesh.trunk.clone()),
            MeshMaterial3d(surface.bark.clone()),
            pose,
            ChildOf(parent),
        ));
        if lod != Lod::Far {
            trunk.insert(SightlineTrunk {
                source: TrunkSource::World { at, offset },
                radius: (radius * 0.4).clamp(0.45, 1.15),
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
                at,
                offset,
                sway,
                radius,
                bottom: mesh.foliage_floor * pose.scale.y,
                top: height,
                fade: fade.map(|steps| CrownFade {
                    solid: surface.foliage.clone(),
                    steps: steps.clone(),
                }),
            });
        }
    }
}

#[derive(Resource)]
pub(super) struct TreeAssets {
    classic: Catalog,
    refined: Catalog,
    grounded: Catalog,
    woodland: Catalog,
    compact_birches: [[TreeModel; FORMS]; 3],
    compact_extents: [Vec2; FORMS],
    street_elms: [[TreeModel; FORMS]; 3],
    elm_extents: [Vec2; FORMS],
    /// v18 Whittaker biome specialty species: [MontanePine, Spruce, AlpineFir, DesertJuniper, RiparianWillow].
    biome_models: [[[TreeModel; FORMS]; 3]; 5],
    maple: Leaves,
    /// `v38` Region-wide botanical conifer needle spray (`alpine-conifer-spray-{Diffuse,nor_gl,arm}.ktx2`).
    needles: Leaves,
}

pub(super) struct Catalog {
    models: Vec<TreeModel>,
    extents: [[Vec2; FORMS]; 2],
    leaves: [Leaves; 2],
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

// Both site meshes and streamed trees request these paths. Bevy caches
// images by path, so the first request must use the same sampler as the last.
fn tree_image(
    server: &AssetServer,
    stem: &str,
    name: &str,
    is_srgb: bool,
    address_mode: ImageAddressMode,
) -> Handle<Image> {
    server
        .load_builder()
        .with_settings(move |settings: &mut ImageLoaderSettings| {
            settings.is_srgb = is_srgb;
            settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: address_mode,
                address_mode_v: address_mode,
                anisotropy_clamp: TREE_ANISOTROPY,
                ..ImageSamplerDescriptor::linear()
            });
        })
        .load(format!("kits/vegetation/{stem}-{name}.ktx2"))
}

pub(super) fn bark_material(
    server: &AssetServer,
    species: &str,
    roughness: f32,
) -> StandardMaterial {
    let image =
        |name: &str, srgb| tree_image(server, species, name, srgb, ImageAddressMode::Repeat);
    let has_arm = weathering::asset_file_exists(
        std::path::Path::new("assets"),
        &format!("kits/vegetation/{species}-arm.ktx2"),
    );
    let arm = has_arm.then(|| image("arm", false));
    StandardMaterial {
        base_color_texture: Some(image("bark", true)),
        normal_map_texture: Some(image("normal", false)),
        metallic_roughness_texture: arm.clone(),
        occlusion_texture: arm,
        metallic: 0.0,
        perceptual_roughness: if has_arm { 1.0 } else { roughness },
        reflectance: 0.28,
        ..default()
    }
}

pub(super) fn needle_material(server: &AssetServer, snowy: bool) -> StandardMaterial {
    let stem = if snowy {
        "alpine-conifer-snow-spray"
    } else {
        "alpine-conifer-spray"
    };
    let image =
        |name: &str, srgb| tree_image(server, stem, name, srgb, ImageAddressMode::ClampToEdge);
    let arm = image("arm", false);
    StandardMaterial {
        base_color_texture: Some(image("Diffuse", true)),
        normal_map_texture: Some(image("nor_gl", false)),
        metallic_roughness_texture: Some(arm.clone()),
        occlusion_texture: Some(arm),
        // This threshold is used for bilinear coverage in the conifer baker.
        alpha_mode: AlphaMode::Mask(0.42),
        cull_mode: None,
        double_sided: true,
        metallic: 0.0,
        perceptual_roughness: 1.0,
        reflectance: if snowy { 0.24 } else { 0.14 },
        diffuse_transmission: if snowy { 0.32 } else { 0.44 },
        thickness: 0.24,
        ..default()
    }
}

fn tree_surface(
    server: &AssetServer,
    materials: &mut Assets<StandardMaterial>,
    species: &str,
    roughness: f32,
) -> TreeSurface {
    let bark = materials.add(bark_material(server, species, roughness));
    let image =
        |name: &str, srgb| tree_image(server, species, name, srgb, ImageAddressMode::ClampToEdge);
    let asset_root = std::path::Path::new("assets");
    let has_spray_norm = weathering::asset_file_exists(
        asset_root,
        &format!("kits/vegetation/{species}-spray-nor_gl.ktx2"),
    );
    let has_spray_arm = weathering::asset_file_exists(
        asset_root,
        &format!("kits/vegetation/{species}-spray-arm.ktx2"),
    );
    let spray_arm = has_spray_arm.then(|| image("spray-arm", false));
    let foliage = materials.add(StandardMaterial {
        base_color: match species {
            "birch" => LeafKind::Birch,
            _ => LeafKind::Oak,
        }
        .tint(sandbox_world::Season::Summer),
        base_color_texture: Some(image("spray", true)),
        normal_map_texture: has_spray_norm.then(|| image("spray-nor_gl", false)),
        metallic_roughness_texture: spray_arm.clone(),
        occlusion_texture: spray_arm,
        alpha_mode: AlphaMode::Mask(0.36),
        cull_mode: None,
        double_sided: true,
        metallic: 0.0,
        perceptual_roughness: if has_spray_arm { 1.0 } else { 0.72 },
        reflectance: 0.26,
        diffuse_transmission: 0.36,
        thickness: 0.28,
        ..default()
    });
    TreeSurface { bark, foliage }
}

impl TreeAssets {
    /// Record the shared generated models before their CPU buffers are released.
    pub(super) fn catalogue_costs(
        &self,
        index: &mut super::vegetation_cost::Catalogue,
        meshes: &Assets<Mesh>,
    ) {
        use super::vegetation_cost::Layer;
        let regular = [&self.classic, &self.refined, &self.grounded, &self.woodland]
            .into_iter()
            .flat_map(|catalog| catalog.models.iter());
        for model in regular
            .chain(self.compact_birches.iter().flatten())
            .chain(self.street_elms.iter().flatten())
            .chain(self.biome_models.iter().flatten().flatten())
        {
            index.remember(Layer::Bark, meshes, &model.trunk);
            index.remember(Layer::Leaves, meshes, &model.crown);
        }
    }

    pub fn load(
        server: &AssetServer,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Self {
        let classic = TreeSurface {
            bark: materials.add(StandardMaterial {
                base_color_texture: Some(tree_image(
                    server,
                    "oak",
                    "bark",
                    true,
                    ImageAddressMode::Repeat,
                )),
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
        let bark = oak.bark.clone();
        let maple = Leaves::maple(materials, &oak);
        // All sizes of one species share pigment and the same cutaway variants.
        let classic = Leaves::new(materials, classic);
        let broadleaf = [oak, birch].map(|pair| Leaves::new(materials, pair));
        let classic = Catalog::load(meshes, [classic.clone(), classic], model);
        let refined = Catalog::load(meshes, broadleaf.clone(), refined::model);
        let grounded = Catalog::load(meshes, broadleaf.clone(), refined::grounded_model);
        let woodland = Catalog::load(meshes, broadleaf, refined::woodland_model);
        let mut compact_extents = [Vec2::ZERO; FORMS];
        let compact_birches = [Lod::Near, Lod::Mid, Lod::Far].map(|lod| {
            std::array::from_fn(|variant| {
                let (trunk, crown) = refined::compact_birch(variant, lod);
                let model = TreeModel::new(meshes, trunk, crown);
                compact_extents[variant] = compact_extents[variant].max(model.extent);
                model
            })
        });
        let mut elm_extents = [Vec2::ZERO; FORMS];
        let street_elms = [Lod::Near, Lod::Mid, Lod::Far].map(|lod| {
            std::array::from_fn(|variant| {
                let (trunk, crown, _) = refined::street_elm(variant, lod);
                let model = TreeModel::new(meshes, trunk, crown);
                elm_extents[variant] = elm_extents[variant].max(model.extent);
                model
            })
        });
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
                    TreeModel::new(meshes, trunk, crown)
                })
            })
        });
        let conifer_foliage = materials.add(StandardMaterial {
            base_color: Color::linear_rgb(0.92, 0.96, 0.90),
            ..needle_material(server, false)
        });
        let needles = Leaves::new(
            materials,
            TreeSurface {
                bark,
                foliage: conifer_foliage,
            },
        );
        Self {
            classic,
            refined,
            grounded,
            woodland,
            compact_birches,
            compact_extents,
            street_elms,
            elm_extents,
            biome_models,
            maple,
            needles,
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
                &self.grounded.leaves[1].surface,
                self.compact_extents[variant],
            ),
            Some(&self.grounded.leaves[1].fade),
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
        plant_signed(
            commands,
            plant,
            (coord, parent),
            lod,
            (
                &self.street_elms[detail_index(lod)][variant],
                &self.grounded.leaves[0].surface,
                self.elm_extents[variant],
            ),
            Some(&self.grounded.leaves[0].fade),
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
    faded: Option<&[Handle<StandardMaterial>; 3]>,
) {
    let radius = f32::from(plant.radius_dm) * 0.1;
    let height = f32::from(plant.height_dm) * 0.1;
    let width_scale = radius / bound.x;
    let pose = Transform::from_translation(ground_rel(plant.at, coord.origin()))
        .with_rotation(Quat::from_rotation_y(f32::from(plant.yaw) * TAU / 256.))
        .with_scale(Vec3::new(width_scale, height / bound.y, width_scale));
    TreeInstance {
        mesh,
        surface,
        fade: faded,
        pose,
        at: plant.at,
        offset: Vec2::ZERO,
        sway: None,
    }
    .plant(commands, parent, lod);
}

impl Catalog {
    fn load(
        meshes: &mut Assets<Mesh>,
        leaves: [Leaves; 2],
        geometry: fn(CanopyKind, usize, Lod) -> (Mesh, Mesh),
    ) -> Self {
        let mut models = Vec::with_capacity(2 * 3 * FORMS);
        let mut extents = [[Vec2::ZERO; FORMS]; 2];
        for (species, kind) in [CanopyKind::Oak, CanopyKind::Birch].into_iter().enumerate() {
            for lod in [Lod::Near, Lod::Mid, Lod::Far] {
                for (variant, extent) in extents[species].iter_mut().enumerate() {
                    let (bark, leaves) = geometry(kind, variant, lod);
                    let model = TreeModel::new(meshes, bark, leaves);
                    *extent = extent.max(model.extent);
                    models.push(model);
                }
            }
        }
        Self {
            models,
            extents,
            leaves,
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
                &self.leaves[species].surface,
                self.extents[species][variant],
            ),
            Some(&self.leaves[species].fade),
        );
    }
}

/// Pre-filtered natural canopy stem ready to spawn on the main thread with zero tile or
/// building-collision lookups (`prepare_natural_stems` runs off-thread on `AsyncComputeTaskPool`).
#[derive(Clone, Copy, Debug)]
pub(super) struct PreparedNaturalStem {
    pub(super) stem: CanopyStem,
    species: grove::Species,
    pub(super) pose: Transform,
    pub(super) corner_xz: Vec2,
    pub(super) mature: bool,
    pub(super) crown_radius: f32,
}

// The same key selects a crown on the worker and its mesh on the main thread.
// Keep the form stable when changing detail or crossing a streaming boundary.
#[derive(Clone, Copy, Debug)]
enum CrownFamily {
    Broadleaf(usize),
    Biome(usize),
}

impl grove::Species {
    fn family(self) -> CrownFamily {
        match self {
            Self::Oak | Self::Maple => CrownFamily::Broadleaf(0),
            Self::Birch => CrownFamily::Broadleaf(1),
            Self::Pine => CrownFamily::Biome(0),
            Self::Spruce => CrownFamily::Biome(1),
            Self::Fir => CrownFamily::Biome(2),
            Self::Dryland => CrownFamily::Biome(3),
            Self::Willow => CrownFamily::Biome(4),
        }
    }

    fn form(self, variant: u8) -> usize {
        // Conifer species already use the remainder modulo three. Reusing
        // it for the form would give every fir the exact same whorls.
        let draw = if self.conifer() { variant / 3 } else { variant };
        usize::from(draw) % FORMS
    }
}

type BroadleafRadii = [[f32; FORMS]; 2];

#[derive(Clone, Copy, Debug)]
pub(super) struct PreparedCanopyConfig {
    regular: BroadleafRadii,
    woodland: BroadleafRadii,
    biome: [[f32; FORMS]; 5],
}

impl PreparedCanopyConfig {
    #[cfg(test)]
    pub(super) fn uniform(radius: f32) -> Self {
        Self {
            regular: [[radius; FORMS]; 2],
            woodland: [[radius; FORMS]; 2],
            biome: [[radius; FORMS]; 5],
        }
    }

    // A woodland oak can grow into a different model. A fir keeps
    // the same geometry on both sides of the forest edge.
    fn radii(&self, species: grove::Species, variant: u8) -> (f32, f32) {
        let form = species.form(variant);
        match species.family() {
            CrownFamily::Broadleaf(k) => (self.regular[k][form], self.woodland[k][form]),
            CrownFamily::Biome(k) => (self.biome[k][form], self.biome[k][form]),
        }
    }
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
    let geology = matches!(world.worldgen(), sandbox_world::WorldSource::Region(r) if r.features().geology_v3);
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
        let Some(species) = grove::Species::select(world.seed(), geology, &stem) else {
            continue;
        };
        let (regular, woodland) = cfg.radii(species, stem.variant);
        let mut pose = placement(&stem, coord);
        pose.translation.y = terrain_height(pose.translation.x, pose.translation.z);
        let scale = pose.scale.x;
        let corner = pose.translation - ground_rel(stem.at, origin);
        let woodland_radius = woodland * scale;
        let mature = use_mature_canopy
            && forest_supports_crown(stem.at, corner.xz(), woodland_radius, |point| {
                let x = (point.x - origin.x + CROWN_HALO) as usize;
                let y = (point.y - origin.y + CROWN_HALO) as usize;
                *forest[y][x].get_or_insert_with(|| {
                    let tile = world.tile(point);
                    tile.terrain == Terrain::Forest && tile.feature.is_none()
                })
            });
        pose.scale.y *= species.growth(&stem, mature);
        out.push(PreparedNaturalStem {
            species,
            stem,
            pose,
            corner_xz: corner.xz(),
            mature,
            crown_radius: if mature {
                woodland_radius
            } else {
                regular * scale
            },
        });
    }
    out
}

impl TreeAssets {
    pub(super) fn prepared_config(&self, generator: u32) -> PreparedCanopyConfig {
        // Use the largest radius over all detail levels. A camera crossing
        // a threshold must not move the shade line or regrow underbrush.
        let radii = |catalog: &Catalog| catalog.extents.map(|row| row.map(|extent| extent.x));
        PreparedCanopyConfig {
            regular: radii(self.catalog(generator)),
            woodland: radii(&self.woodland),
            biome: self.biome_models.each_ref().map(|lods| {
                std::array::from_fn(|form| {
                    lods.iter().map(|row| row[form].extent.x).fold(0., f32::max)
                })
            }),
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
        use grove::Species;
        let regular = self.catalog(world.generation_version());
        for item in prepared {
            let stem = &item.stem;
            let variant = item.species.form(stem.variant);
            let (mesh, leaves) = match item.species.family() {
                CrownFamily::Broadleaf(form) => {
                    let catalog = if item.mature { &self.woodland } else { regular };
                    let leaves = if item.species == Species::Maple {
                        &self.maple
                    } else {
                        &catalog.leaves[form]
                    };
                    (catalog.model(form, variant, lod), leaves)
                }
                CrownFamily::Biome(index) => {
                    let leaves = if item.species.conifer() {
                        &self.needles
                    } else {
                        &self.grounded.leaves[0]
                    };
                    (
                        &self.biome_models[index][detail_index(lod)][variant],
                        leaves,
                    )
                }
            };
            TreeInstance {
                mesh,
                surface: &leaves.surface,
                fade: Some(&leaves.fade),
                pose: item.pose,
                at: stem.at,
                offset: item.corner_xz,
                sway: (lod == Lod::Near).then_some(f32::from(stem.variant) * TAU / 256.),
            }
            .plant(commands, parent, lod);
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
            self.prepared_config(world.generation_version()),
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
            if tile.terrain != Terrain::Forest || tile.feature.is_some() {
                continue;
            }
            let h = super::visual_sample(seed, p);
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
    }
    // Pasture trees join the woodland fringe, leaving a clear radius around
    // existing stems, doors, roads and fittings. Check the finished surface.
    for z in (grove::PITCH / 2..CHUNK_SIZE).step_by(grove::PITCH as usize) {
        for x in (grove::PITCH / 2..CHUNK_SIZE).step_by(grove::PITCH as usize) {
            let center = Point::new(origin.x + x, origin.y + z);
            let Some(stem) = grove::candidate(world.seed(), center) else {
                continue;
            };
            let p = stem.at;
            if let sandbox_world::WorldSource::Region(region) = world.worldgen()
                && (!grove::pasture(region, center) || !grove::pasture(region, p))
            {
                continue;
            }
            if world.tile(p).terrain != Terrain::Grass
                || !far_from_trees(p, grove::MIN_SPACING_SQ, &added)
            {
                continue;
            }
            let clear = (-2..=2).all(|dz| {
                (-2..=2).all(|dx| {
                    let at = Point::new(p.x + dx, p.y + dz);
                    let tile = world.tile(at);
                    tile.feature.is_none()
                        && !blocked(at)
                        && matches!(tile.terrain, Terrain::Grass | Terrain::Forest)
                })
            });
            if clear {
                added.push(stem);
            }
        }
    }
    added
}

pub(super) fn placement(stem: &CanopyStem, coord: ChunkCoord) -> Transform {
    let v = stem.variant;
    let offset = grove::root_offset(stem);
    let corner = Vec3::new(offset.x, 0., offset.y);
    Transform::from_translation(ground_rel(stem.at, coord.origin()) + corner)
        .with_rotation(Quat::from_rotation_y(f32::from(v) * TAU / 256.))
        .with_scale(Vec3::splat(grove::stem_scale(stem.maturity)))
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
    // Test the finite camera segment. A canopy can enclose the lens even
    // when its trunk lies beyond it. Clamp the height on steep views too.
    let length = ray_len_xz.max(0.);
    let closest = along.clamp(0., length);
    // In first person and straight-down views the horizontal ray can
    // vanish. The nearest point is then the player, and the vertical
    // interval spans the eye and the lens.
    let eye = eye_y - base_y;
    let (low, high) = if length <= f32::EPSILON {
        (eye + ray_y.min(0.), eye + ray_y.max(0.))
    } else {
        let altitude = eye + closest * ray_y / length;
        (altitude, altitude)
    };
    let perp = if is_trunk {
        delta_xz.perp_dot(heading_xz).abs()
    } else {
        (delta_xz - heading_xz * closest).length()
    };
    let (clear_r, feather_band, in_span, in_alt) = if is_trunk {
        if archviz {
            let cone = (along.max(0.0) * 0.06).min(0.65);
            (
                radius.max(0.75) + 0.55 + cone,
                0.95_f32,
                along > 0.20 && along < ray_len_xz + 0.45,
                high > bottom - 0.65 && low < top + 0.85,
            )
        } else {
            (
                radius.max(0.45) + 0.40,
                0.65_f32,
                along > 0.35 && along < ray_len_xz,
                high > bottom - 0.55 && low < top + 0.65,
            )
        }
    } else {
        let cone_expand = (along.max(0.0) * 0.045).min(1.25);
        (
            radius + 1.35 + cone_expand,
            2.6_f32,
            along > -radius && along < length + radius,
            high > bottom - 1.15 && low < top + 1.10,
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
    sets: HashMap<AssetId<StandardMaterial>, [Handle<CanopyDitherMaterial>; 3]>,
}

fn get_or_build_dither_set<'a>(
    cache: &'a mut CanopyDitherCache,
    solid_id: AssetId<StandardMaterial>,
    std_materials: &Assets<StandardMaterial>,
    dither_materials: &mut Assets<CanopyDitherMaterial>,
) -> Option<&'a [Handle<CanopyDitherMaterial>; 3]> {
    use std::collections::hash_map::Entry;
    let slot = match cache.sets.entry(solid_id) {
        Entry::Occupied(set) => return Some(set.into_mut()),
        Entry::Vacant(slot) => slot,
    };
    let mut base = std_materials.get(solid_id)?.clone();
    base.opaque_render_method = OpaqueRendererMethod::Forward;
    if !matches!(base.alpha_mode, AlphaMode::Mask(_) | AlphaMode::Opaque) {
        base.alpha_mode = AlphaMode::Mask(0.36);
    }
    // The fourth step uses the existing solid material.
    Some(slot.insert([0.84_f32, 0.60, 0.32].map(|fade_out| {
        dither_materials.add(ExtendedMaterial {
            base: base.clone(),
            extension: CanopyDitherExt {
                dither: CanopyDitherParams {
                    params: Vec4::new(fade_out, 0.0, 0.0, 0.0),
                },
            },
        })
    })))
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
            (
                foliage::sync.run_if(resource_exists::<TreeAssets>),
                bind_imported_sightline_trees,
                clear_sight,
            )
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

type SightlineMesh = (
    Entity,
    &'static mut Visibility,
    Option<&'static mut MeshMaterial3d<StandardMaterial>>,
    Option<&'static mut MeshMaterial3d<CanopyDitherMaterial>>,
);

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn clear_sight(
    mut commands: Commands,
    expedition: Res<Expedition>,
    camera: Query<(&GlobalTransform, &Projection), With<Camera3d>>,
    explorer: Query<
        (&Transform, &Visibility),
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
    mut crowns: Query<(SightlineMesh, &Crown, &mut Transform), Without<SightlineTrunk>>,
    mut trunks: Query<(SightlineMesh, &SightlineTrunk, &Transform), Without<Crown>>,
) {
    let Ok((camera, projection)) = camera.single() else {
        return;
    };
    let world = &expedition.world;
    let render_origin = expedition.render_origin;
    let player = world.player();
    let archviz = !matches!(projection, Projection::Orthographic(_));
    // Follow the camera's decision to hide the explorer. In first person
    // there is no avatar behind the branches to reveal. A chase view
    // still has a vehicle in its sightline, even with the driver hidden.
    let avatar = explorer.single().ok();
    let cutaway = !archviz
        || !matches!(avatar, Some((_, Visibility::Hidden)))
        || world.driven_vehicle().is_some();
    let eye = if let Some((tf, _)) = avatar {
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
    let length = ray.xz().length();
    let heading = ray.xz().normalize_or_zero();
    let time =
        (expedition.world.inhabitant_tick() % 4096) as f32 + expedition.world.tick_fraction();

    let eval_crown = |c: &Crown, pose_y: f32| -> (f32, usize) {
        if !cutaway {
            return (1., 3);
        }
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
        if !cutaway {
            return (1., 3);
        }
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

    // Share one transition for imported trees, bark and leaves. Always
    // process the solid step as the camera can move into a hidden avatar
    // while trees are still wearing a cutaway material.
    let mut apply = |(entity, mut visibility, standard, dither): bevy::ecs::query::QueryItem<
        '_,
        '_,
        SightlineMesh,
    >,
                     (radial, step): (f32, usize),
                     solid: Option<&Handle<StandardMaterial>>,
                     masks: Option<&[Handle<StandardMaterial>; 3]>| {
        if step < 3
            && let (Some(solid), Some(materials), Some(fades), Some(cache)) = (
                solid,
                std_materials.as_deref(),
                dither_materials.as_deref_mut(),
                dither_cache.as_deref_mut(),
            )
            && let Some(set) = get_or_build_dither_set(cache, solid.id(), materials, fades)
        {
            if let Some(mut current) = dither {
                if current.0 != set[step] {
                    current.0 = set[step].clone();
                }
            } else {
                commands
                    .entity(entity)
                    .remove::<MeshMaterial3d<StandardMaterial>>()
                    .insert(MeshMaterial3d(set[step].clone()));
            }
            visibility.set_if_neq(Visibility::Inherited);
            return;
        }

        // Headless scenes can run without the extension. Use a masked
        // crown when available, or hide a close obstruction.
        if let Some(target) = masks.and_then(|levels| levels.get(step)).or(solid) {
            if dither.is_some() {
                commands
                    .entity(entity)
                    .remove::<MeshMaterial3d<CanopyDitherMaterial>>()
                    .insert(MeshMaterial3d(target.clone()));
            } else if masks.is_some()
                && let Some(mut current) = standard
                && current.0 != *target
            {
                current.0 = target.clone();
            }
        }
        visibility.set_if_neq(if masks.is_none() && radial < 0.5 {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    };
    for (mesh, c, mut pose) in &mut crowns {
        let fade = c.fade.as_ref();
        apply(
            mesh,
            eval_crown(c, pose.translation.y),
            fade.map(|f| &f.solid),
            fade.map(|f| &f.steps),
        );
        if let Some(yaw) = c.sway {
            let wind = 0.005 * (time * 0.72 + yaw).sin() + 0.002 * (time * 1.19 + yaw * 0.64).sin();
            pose.rotation = Quat::from_rotation_z(wind) * Quat::from_rotation_y(yaw);
        }
    }
    for (mesh, trunk, pose) in &mut trunks {
        apply(
            mesh,
            eval_trunk(trunk, pose.translation.y),
            Some(&trunk.solid),
            None,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertical_views_only_fade_overlapping_foliage() {
        for (height, archviz) in [(1.0, true), (96., false)] {
            let step = |p, floor| {
                eval_sightline_fade_step(
                    p,
                    Vec2::ZERO,
                    0.,
                    height,
                    1.5,
                    0.,
                    2.4,
                    floor,
                    12.,
                    false,
                    archviz,
                )
                .1
            };
            assert_eq!(step(Vec2::ZERO, 2.9), 0);
            for p in [Vec2::X * 9., Vec2::NEG_Y * 16., Vec2::new(-8., 12.)] {
                assert_eq!(step(p, 0.), 3);
            }
            assert_eq!(step(Vec2::ZERO, 6.), if archviz { 3 } else { 0 });
        }
    }

    #[test]
    fn a_crown_over_the_lens_fades_but_trees_behind_it_stay_solid() {
        let step = |x, z, bottom| {
            eval_sightline_fade_step(
                Vec2::new(x, z),
                Vec2::X,
                4.,
                2.,
                1.5,
                0.,
                2.4,
                bottom,
                11.,
                false,
                true,
            )
            .1
        };
        assert_eq!(step(5.5, 0., 1.), 0);
        assert_eq!(step(7., 0., 1.), 3);
        assert_eq!(step(5.5, 0., 6.), 3);
        assert_eq!(step(5.5, 8., 1.), 3);
    }

    fn check_spray_mapping(mesh: &Mesh) {
        let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("missing leaf coordinates")
        };
        let indices = mesh.indices().unwrap().iter().collect::<Vec<_>>();
        for (tri, ids) in mesh.triangles().unwrap().zip(indices.chunks_exact(3)) {
            let [a, b, c] = tri.vertices;
            let normal = (b - a).cross(c - a);
            assert!(normal.y > 1e-6, "inverted leaf triangle");
            let [s, t, u] = [0, 1, 2].map(|i| Vec2::from_array(uv[ids[i]]));
            let (x, y) = (t - s, u - s);
            let area = x.perp_dot(y).abs();
            assert!(area > 0.);
            // For the UV-to-mesh map, squared axis lengths divided by
            // area give the longest-to-shortest stretch ratio plus its
            // reciprocal. Keep that distortion inside the sampler's range.
            let du = (b - a) * y.y - (c - a) * x.y;
            let dv = (c - a) * x.x - (b - a) * y.x;
            let stretch = (du.length_squared() + dv.length_squared()) / (area * normal.length());
            let limit = f32::from(TREE_ANISOTROPY);
            assert!(
                stretch <= limit + limit.recip(),
                "stretched leaf at {a:?} ({stretch})"
            );
        }
    }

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
                    check_spray_mapping(&old_crown);
                    check_spray_mapping(&new_crown);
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
                assert!(
                    mature_radius * grove::stem_scale(u8::MAX) + grove::ROOT_MARGIN + 0.5
                        <= CROWN_HALO as f32
                );
                println!(
                    "{kind:?} form {variant} crown radius {legacy_radius:.5} -> {mature_radius:.5}"
                );
            }
        }
    }

    #[test]
    fn a_species_can_use_every_branch_form_and_stamps_its_own_radius() {
        use grove::Species::*;
        let mut cfg = PreparedCanopyConfig::uniform(0.);
        cfg.regular[0].fill(1.);
        cfg.woodland[0].fill(2.);
        cfg.regular[1].fill(3.);
        cfg.woodland[1].fill(4.);
        for (i, row) in cfg.biome.iter_mut().enumerate() {
            *row = std::array::from_fn(|form| (10 * (i + 1) + form) as f32);
        }
        assert_eq!(cfg.radii(Maple, 0), (1., 2.));
        assert_eq!(cfg.radii(Birch, 0), (3., 4.));
        for (index, species) in [Pine, Spruce, Fir].into_iter().enumerate() {
            // The species split in the mountain biomes already chose
            // one residue. Every group must retain the full catalogue.
            for residue in 0..3 {
                let mut forms = [false; FORMS];
                for variant in (residue..=u8::MAX).step_by(3) {
                    let form = species.form(variant);
                    forms[form] = true;
                    let expected = (10 * (index + 1) + form) as f32;
                    assert_eq!(cfg.radii(species, variant), (expected, expected));
                }
                assert!(forms.into_iter().all(|seen| seen));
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
    fn evergreen_boughs_present_a_profile_between_ground_and_sky_at_every_lod() {
        for style in 0..=2 {
            for variant in 0..FORMS {
                for (lod, budget) in [(Lod::Near, 250), (Lod::Mid, 120), (Lod::Far, 80)] {
                    let (trunk, leaves) = refined::conifer_model(style, variant, lod);
                    let idx = leaves.indices().expect("needles");
                    assert!(idx.len() + trunk.indices().expect("bark").len() <= 3 * budget);
                    let p = leaves
                        .attribute(Mesh::ATTRIBUTE_POSITION)
                        .and_then(|v| v.as_float3())
                        .expect("positions");
                    let bottom = p.iter().map(|v| v[1]).fold(f32::INFINITY, f32::min);
                    let size = projected_extent(&leaves);
                    let area = 2. * size.x * (size.y - bottom);
                    assert!(area > 1. && bottom > 0.1);
                    // Sum projected triangle area before alpha and occlusion.
                    // Flat horizontal rings lose most of their area side-on.
                    let projected: Vec<_> = idx
                        .iter()
                        .collect::<Vec<_>>()
                        .chunks_exact(3)
                        .map(|t| {
                            let v = |i: usize| Vec3::from_array(p[t[i]]);
                            let normal = (v(1) - v(0)).cross(v(2) - v(0)) * 0.5;
                            assert!(normal.length() > 1.0e-4);
                            let height = (v(0).y + v(1).y + v(2).y) / (3. * size.y);
                            (normal, height)
                        })
                        .collect();
                    for turn in 0..8 {
                        let view = direction(turn as f32 * TAU / 16.);
                        let mut total = 0.;
                        let mut shoulder = 0.;
                        for &(normal, height) in &projected {
                            let area = normal.dot(view).abs();
                            total += area;
                            // A full skirt can conceal a threadbare gap below the leader.
                            if (0.65..=0.9).contains(&height) {
                                shoulder += area;
                            }
                        }
                        assert!(
                            (0.5..=1.6).contains(&(total / area)) && shoulder >= 0.05 * area,
                            "profile {style}/{variant}/{lod:?}/{turn}: {total} ({shoulder}) vs {area}"
                        );
                    }
                }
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
                    check_spray_mapping(&crown);
                    let extent = projected_extent(&bark).max(projected_extent(&crown));
                    assert!(extent.x <= radius + 0.001 && extent.x > 0.85 * radius);
                    assert!(extent.y <= height + 0.001 && extent.y > 0.85 * height);
                    let Some(VertexAttributeValues::Float32x3(normals)) =
                        bark.attribute(Mesh::ATTRIBUTE_NORMAL)
                    else {
                        panic!("missing bark normals");
                    };
                    let Some(VertexAttributeValues::Float32x4(tangents)) =
                        bark.attribute(Mesh::ATTRIBUTE_TANGENT)
                    else {
                        panic!("missing bark tangents");
                    };
                    assert_eq!(normals.len(), tangents.len());
                    for (&n, &t) in normals.iter().zip(tangents) {
                        let normal = Vec3::from_array(n);
                        let tangent = Vec4::from_array(t);
                        assert!(normal.is_normalized() && tangent.truncate().is_normalized());
                        assert!(normal.dot(tangent.truncate()).abs() < 1e-5);
                        assert_eq!(tangent.w, -1.);
                    }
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
        assert!(fades[0] > fades[1] && fades[1] > fades[2] && fades[2] > 0.0);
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
        let explorer = app
            .world_mut()
            .spawn((
                crate::ExplorerView,
                Transform::from_translation(player_local),
                Visibility::Inherited,
            ))
            .id();
        let crown = app
            .world_mut()
            .spawn((
                Mesh3d(Handle::default()),
                MeshMaterial3d(bark_mat.clone()),
                Transform::from_translation(player_local),
                Visibility::Inherited,
                Crown {
                    at: player,
                    offset: Vec2::new(0.9, 0.),
                    sway: Some(1.),
                    radius: 2.4,
                    bottom: 1.8,
                    top: 6.,
                    fade: Some(CrownFade {
                        solid: bark_mat.clone(),
                        steps: std::array::from_fn(|_| bark_mat.clone()),
                    }),
                },
            ))
            .id();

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

        // Keep the same trees and material cache through an eye-level
        // view and back. At this height the crown overlaps both rays.
        let cut = |app: &App, entity| {
            app.world()
                .get::<MeshMaterial3d<CanopyDitherMaterial>>(entity)
                .is_some()
        };
        assert!(cut(&app, crown));
        let lens = player_local + Vec3::Y * 2.35;
        *app.world_mut().get_mut::<GlobalTransform>(camera).unwrap() =
            GlobalTransform::from_translation(lens);
        app.world_mut()
            .entity_mut(explorer)
            .insert(Visibility::Hidden);
        app.update();
        assert!(!cut(&app, crown));
        assert_eq!(
            app.world()
                .get::<MeshMaterial3d<StandardMaterial>>(crown)
                .unwrap()
                .0,
            bark_mat
        );
        assert_eq!(
            *app.world().get::<Visibility>(crown).unwrap(),
            Visibility::Inherited
        );
        app.world_mut()
            .entity_mut(explorer)
            .insert(Visibility::Inherited);
        *app.world_mut().get_mut::<GlobalTransform>(camera).unwrap() =
            GlobalTransform::from_translation(cam_pos);
        app.update();
        for e in [crown, blocking_trunk, linden_mesh] {
            assert!(cut(&app, e));
        }
        assert_eq!(
            app.world().resource::<Assets<CanopyDitherMaterial>>().len(),
            3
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
        let mut mesh = self.into_mesh();
        let _ = mesh.generate_tangents();
        mesh
    }

    // Tube meshes supply an orthonormal frame along the grain. Only leaves
    // should inherit the dome normals and generated tangents above.
    fn into_mesh(self) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uv);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.tints);
        mesh.insert_indices(Indices::U32(self.indices));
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
