//! Garment materials, merged single SkinnedMesh, and 48-archetype mesh pooling.
use super::{
    Batch, Clothes, NECK_HEIGHT, ViewAssets, face, forearm, linen_mesh, shin, sleeve, thigh, torso,
    wardrobe::{Fabric, Part, Wardrobe},
};
use bevy::{
    asset::RenderAssetUsages,
    camera::{primitives::Aabb, visibility::NoAutoAabb},
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    mesh::{
        Indices, PrimitiveTopology, VertexAttributeValues,
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    },
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};
use rustc_hash::FxHashMap;
use sandbox_world::{inhabitants::Resident, stock::ItemKind};
use worldgen::furnishing::InteriorUse;

pub(super) const SHOULDER_X: f32 = 0.211;
pub(super) const SHOULDER_Y: f32 = 1.19;
pub(super) const ELBOW_DROP: f32 = 0.244;
pub(super) const HIP_X: f32 = 0.094;
pub(super) const HIP_Y: f32 = 0.72;
pub(super) const KNEE_DROP: f32 = 0.346;
pub const MAX_CHARACTER_ARCHETYPES: usize = 48;

const fn pivots() -> [Vec3; 10] {
    [
        Vec3::ZERO,
        Vec3::new(0., NECK_HEIGHT, 0.),
        Vec3::new(-SHOULDER_X, SHOULDER_Y, 0.),
        Vec3::new(-SHOULDER_X, SHOULDER_Y - ELBOW_DROP, 0.),
        Vec3::new(-HIP_X, HIP_Y, 0.),
        Vec3::new(-HIP_X, HIP_Y - KNEE_DROP, 0.),
        Vec3::new(SHOULDER_X, SHOULDER_Y, 0.),
        Vec3::new(SHOULDER_X, SHOULDER_Y - ELBOW_DROP, 0.),
        Vec3::new(HIP_X, HIP_Y, 0.),
        Vec3::new(HIP_X, HIP_Y - KNEE_DROP, 0.),
    ]
}

pub(in crate::assembly_view::inhabited) fn inverse_binds() -> SkinnedMeshInverseBindposes {
    pivots().map(|p| Mat4::from_translation(-p)).to_vec().into()
}

pub(super) struct Joints {
    pub root: Entity,
    pub head: Entity,
    pub arms: [Entity; 2],
    pub elbows: [Entity; 2],
    pub hips: [Entity; 2],
    pub knees: [Entity; 2],
}

impl Joints {
    fn entities(&self) -> Vec<Entity> {
        vec![
            self.root,
            self.head,
            self.arms[0],
            self.elbows[0],
            self.hips[0],
            self.knees[0],
            self.arms[1],
            self.elbows[1],
            self.hips[1],
            self.knees[1],
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Paint {
    Linen,
    Knit,
    Twill,
    Scrub,
    Denim,
    Leather,
}

impl From<Fabric> for Paint {
    fn from(value: Fabric) -> Self {
        match value {
            Fabric::Knit => Self::Knit,
            Fabric::Twill => Self::Twill,
            Fabric::Scrub => Self::Scrub,
            Fabric::Denim => Self::Denim,
        }
    }
}

impl Paint {
    fn fabric(self) -> Option<(&'static str, f32, f32)> {
        match self {
            Self::Knit => Some(("everyday-knit", 0.28, 0.19)),
            Self::Twill => Some(("work-twill", 0.36, 0.22)),
            Self::Scrub => Some(("clinic-scrub", 0.26, 0.24)),
            Self::Denim => Some(("work-denim", 0.34, 0.20)),
            Self::Leather => Some(("boot-leather", 0.25, 0.27)),
            Self::Linen => None,
        }
    }
}

pub(in crate::assembly_view::inhabited) struct Fabrics {
    cloth: [Handle<StandardMaterial>; 5],
    contact_shadow: Handle<StandardMaterial>,
}

impl Fabrics {
    pub(in crate::assembly_view::inhabited) fn load(
        server: &AssetServer,
        materials: &mut Assets<StandardMaterial>,
    ) -> Self {
        let cloth = [
            Paint::Knit,
            Paint::Twill,
            Paint::Scrub,
            Paint::Denim,
            Paint::Leather,
        ]
        .map(|paint| {
            let (name, _, reflectance) = paint.fabric().expect("resident fabric recipe");
            let load = |suffix, srgb| {
                server
                    .load_builder()
                    .with_settings(move |settings: &mut ImageLoaderSettings| {
                        settings.is_srgb = srgb;
                        settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                            address_mode_u: ImageAddressMode::Repeat,
                            address_mode_v: ImageAddressMode::Repeat,
                            anisotropy_clamp: 16,
                            ..ImageSamplerDescriptor::linear()
                        });
                    })
                    .load(format!("kits/surfaces/person-{name}-{suffix}.ktx2"))
            };
            let arm = load("arm", false);
            materials.add(StandardMaterial {
                // Retain cloth dyes under the same interior lighting as the old linen.
                base_color: Color::linear_rgb(0.94, 0.94, 0.94),
                base_color_texture: Some(load("Diffuse", true)),
                normal_map_texture: Some(load("nor_gl", false)),
                metallic_roughness_texture: Some(arm.clone()),
                occlusion_texture: Some(arm),
                perceptual_roughness: 1.0,
                reflectance,
                ..default()
            })
        });
        let contact_shadow = materials.add(StandardMaterial {
            base_color: Color::WHITE,
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            cull_mode: None,
            ..default()
        });
        Self {
            cloth,
            contact_shadow,
        }
    }

    fn base_material(&self, paint: Paint) -> Option<&Handle<StandardMaterial>> {
        match paint {
            Paint::Knit => Some(&self.cloth[0]),
            Paint::Twill => Some(&self.cloth[1]),
            Paint::Scrub => Some(&self.cloth[2]),
            Paint::Denim => Some(&self.cloth[3]),
            Paint::Leather => Some(&self.cloth[4]),
            Paint::Linen => Some(&self.cloth[1]),
        }
    }

    fn contact_shadow(&self) -> &Handle<StandardMaterial> {
        &self.contact_shadow
    }
}

#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct CharacterPalette {
    pub skin: Vec4,
    pub shirt: Vec4,
    pub trousers: Vec4,
    pub hair: Vec4,
    pub accent: Vec4,
}

impl CharacterPalette {
    fn from_clothes(clothes: &Clothes) -> Self {
        let to_vec4 = |rgb: [u8; 3]| {
            let linear = Color::srgb_u8(rgb[0], rgb[1], rgb[2]).to_linear();
            Vec4::new(linear.red, linear.green, linear.blue, 1.0)
        };
        Self {
            skin: to_vec4(clothes.skin),
            shirt: to_vec4(clothes.shirt),
            trousers: to_vec4(clothes.trousers),
            hair: to_vec4(clothes.hair),
            accent: to_vec4(clothes.accent),
        }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct CharacterPaletteExt {
    #[uniform(100)]
    pub palette: CharacterPalette,
}

impl MaterialExtension for CharacterPaletteExt {
    fn fragment_shader() -> ShaderRef {
        "embedded://bevy_client/assembly_view/inhabited/character_palette.wesl".into()
    }

    fn deferred_fragment_shader() -> ShaderRef {
        "embedded://bevy_client/assembly_view/inhabited/character_palette.wesl".into()
    }
}

pub type CharacterPaletteMaterial = ExtendedMaterial<StandardMaterial, CharacterPaletteExt>;

pub(crate) fn install_palette_material(app: &mut App) {
    bevy::asset::embedded_asset!(app, "character_palette.wesl");
    if !app.is_plugin_added::<MaterialPlugin<CharacterPaletteMaterial>>() {
        app.add_plugins(MaterialPlugin::<CharacterPaletteMaterial>::default());
    }
}

/// Key selecting one of the `<= 48` shared procedural character meshes `(body, outfit, head)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::assembly_view) struct CharacterArchetypeKey {
    pub body: u8,   // 0..3
    pub outfit: u8, // 0..8
    pub head: u8,   // 0..2
    pub detailed_head: bool,
    pub tailored: bool,
}

impl CharacterArchetypeKey {
    pub(in crate::assembly_view) fn from_resident(
        r: &Resident,
        patient: bool,
        detailed_head: bool,
        tailored: bool,
    ) -> Self {
        let raw_body = ((r.appearance >> 17) & 3) as u8;
        // 2 body builds x 8 outfits x 3 head styles = 48 (strictly within MAX_CHARACTER_ARCHETYPES),
        // exposing all 6 hair silhouettes + optional glasses/beards across (body, head).
        let body = if raw_body == 0 || raw_body == 1 { 0 } else { 1 };
        let wardrobe = if tailored {
            Wardrobe::tailored(r.appearance, r.interior_use, patient)
        } else {
            Wardrobe::new(r.appearance, r.interior_use, patient)
        };
        let outfit = wardrobe.outfit_bucket();
        let head = ((r.appearance >> 35) % 3) as u8;
        Self {
            body,
            outfit,
            head,
            detailed_head,
            tailored,
        }
    }

    fn canonical_inputs(self) -> (u64, InteriorUse, bool) {
        let (interior_use, patient, outfit_bits) = match self.outfit {
            0 => (InteriorUse::Domestic, false, 0u64),
            1 => (InteriorUse::Reading, false, 0u64),
            2 => (InteriorUse::Workshop, false, 0u64),
            3 => (InteriorUse::Weaving, false, 0u64),
            4 => (InteriorUse::Catering, false, 0u64),
            5 => (InteriorUse::Clinical, false, 0u64),
            6 => (InteriorUse::Nursing, false, 0u64),
            _ => (InteriorUse::Clinical, true, 0u64),
        };
        let body_bits = u64::from(if self.body == 0 { 1u8 } else { 2u8 }) << 17;
        let style = u64::from((self.body & 1) * 3 + (self.head % 3));
        let head_bits = u64::from(self.head & 1) << 51;
        let hair_style = style << 35;
        let beard_bits = if style == 1 { 1u64 << 45 } else { 0u64 };
        let glasses_bits = if style == 4 { 2u64 << 47 } else { 0u64 };
        let appearance =
            body_bits | head_bits | hair_style | beard_bits | glasses_bits | outfit_bits;
        (appearance, interior_use, patient)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct CharacterMaterialKey {
    paint: Paint,
    skin: [u8; 3],
    shirt: [u8; 3],
    trousers: [u8; 3],
    hair: [u8; 3],
    accent: [u8; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::assembly_view) struct HeldItemMeshKey {
    pub kind: ItemKind,
    pub bank_art: bool,
    pub keeper_board: bool,
}

#[derive(Clone)]
pub(in crate::assembly_view) struct PorterMeshHandles {
    pub torso: Handle<Mesh>,
    pub trim: Handle<Mesh>,
    pub head: Handle<Mesh>,
    pub sleeve: Handle<Mesh>,
    pub forearm: Handle<Mesh>,
    pub thigh: Handle<Mesh>,
    pub shin: Handle<Mesh>,
}

/// Shared character mesh, palette material, held-item, shadow blob, and outdoor porter mesh pools.
#[derive(Resource, Default)]
pub struct CharacterAssetPool {
    archetype_meshes: FxHashMap<CharacterArchetypeKey, Handle<Mesh>>,
    palette_materials: FxHashMap<CharacterMaterialKey, Handle<CharacterPaletteMaterial>>,
    held_items: FxHashMap<HeldItemMeshKey, Handle<Mesh>>,
    porter_parts: FxHashMap<(u8, u8), PorterMeshHandles>,
    apple_meshes: FxHashMap<(u16, u8), Handle<Mesh>>,
    contact_shadow_mesh: Option<Handle<Mesh>>,
}

impl CharacterAssetPool {
    pub fn archetype_mesh_count(&self) -> usize {
        self.archetype_meshes.len()
    }

    pub fn palette_material_count(&self) -> usize {
        self.palette_materials.len()
    }

    pub fn held_item_mesh_count(&self) -> usize {
        self.held_items.len()
    }

    pub fn porter_mesh_group_count(&self) -> usize {
        self.porter_parts.len()
    }

    pub(in crate::assembly_view) fn contact_shadow_mesh(
        &mut self,
        meshes: &mut Assets<Mesh>,
    ) -> Handle<Mesh> {
        self.contact_shadow_mesh
            .get_or_insert_with(|| meshes.add(build_contact_shadow_disc(0.36, 0.30)))
            .clone()
    }

    pub(in crate::assembly_view) fn get_or_build_archetype_mesh(
        &mut self,
        key: CharacterArchetypeKey,
        meshes: &mut Assets<Mesh>,
    ) -> Handle<Mesh> {
        if let Some(handle) = self.archetype_meshes.get(&key) {
            return handle.clone();
        }
        let mesh = build_merged_archetype_mesh(key);
        let handle = meshes.add(mesh);
        self.archetype_meshes.insert(key, handle.clone());
        debug_assert!(self.archetype_meshes.len() <= MAX_CHARACTER_ARCHETYPES);
        handle
    }

    pub(in crate::assembly_view) fn get_or_build_palette_material(
        &mut self,
        r: &Resident,
        patient: bool,
        tailored: bool,
        assets: &ViewAssets,
        standard_materials: &Assets<StandardMaterial>,
        palette_materials: &mut Assets<CharacterPaletteMaterial>,
    ) -> Handle<CharacterPaletteMaterial> {
        let clothes = Clothes::fitted(r.appearance, r.interior_use, patient);
        let wardrobe = if tailored {
            Wardrobe::tailored(r.appearance, r.interior_use, patient)
        } else {
            Wardrobe::new(r.appearance, r.interior_use, patient)
        };
        let paint = if tailored {
            Paint::from(wardrobe.fabric(Part::Garment))
        } else {
            Paint::Linen
        };
        let key = CharacterMaterialKey {
            paint,
            skin: clothes.skin,
            shirt: clothes.shirt,
            trousers: clothes.trousers,
            hair: clothes.hair,
            accent: clothes.accent,
        };
        if let Some(handle) = self.palette_materials.get(&key) {
            return handle.clone();
        }
        let base_handle = assets
            .live
            .as_ref()
            .and_then(|live| live.resident_fabrics.as_ref())
            .and_then(|fabrics| fabrics.base_material(paint))
            .or_else(|| assets.live.as_ref().map(|live| &live.linen))
            .unwrap_or(&assets.material);
        let mut base = standard_materials
            .get(base_handle)
            .cloned()
            .unwrap_or_else(|| StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.92,
                reflectance: 0.18,
                ..default()
            });
        // `CharacterPalette` carries linear dye colors; keep base_color white/neutral.
        base.base_color = Color::WHITE;
        let handle = palette_materials.add(CharacterPaletteMaterial {
            base,
            extension: CharacterPaletteExt {
                palette: CharacterPalette::from_clothes(&clothes),
            },
        });
        self.palette_materials.insert(key, handle.clone());
        handle
    }

    pub(in crate::assembly_view) fn get_or_build_held_item_mesh(
        &mut self,
        key: HeldItemMeshKey,
        meshes: &mut Assets<Mesh>,
        build: impl FnOnce() -> Mesh,
    ) -> Handle<Mesh> {
        if let Some(handle) = self.held_items.get(&key) {
            return handle.clone();
        }
        let mut mesh = build();
        mesh.asset_usage = RenderAssetUsages::RENDER_WORLD;
        let handle = meshes.add(mesh);
        self.held_items.insert(key, handle.clone());
        handle
    }

    pub(in crate::assembly_view) fn get_or_build_porter_parts(
        &mut self,
        appearance: u64,
        use_: InteriorUse,
        meshes: &mut Assets<Mesh>,
    ) -> PorterMeshHandles {
        let appearance_bucket = (appearance & 15) as u8;
        let use_bucket = use_ as u8;
        let key = (appearance_bucket, use_bucket);
        if let Some(handles) = self.porter_parts.get(&key) {
            return handles.clone();
        }
        let mixed = (u64::from(appearance_bucket) + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let parts = super::PorterParts::fitted_for(mixed, use_);
        let mut add_rw = |mut mesh: Mesh| {
            mesh.asset_usage = RenderAssetUsages::RENDER_WORLD;
            meshes.add(mesh)
        };
        let handles = PorterMeshHandles {
            torso: add_rw(parts.torso),
            trim: add_rw(parts.trim),
            head: add_rw(parts.head),
            sleeve: add_rw(parts.sleeve),
            forearm: add_rw(parts.forearm),
            thigh: add_rw(parts.thigh),
            shin: add_rw(parts.shin),
        };
        self.porter_parts.insert(key, handles.clone());
        handles
    }

    pub(in crate::assembly_view) fn get_or_build_apple_mesh(
        &mut self,
        size_mm: u16,
        variant: u8,
        meshes: &mut Assets<Mesh>,
    ) -> Handle<Mesh> {
        let key = (size_mm, variant % 3);
        if let Some(handle) = self.apple_meshes.get(&key) {
            return handle.clone();
        }
        let mut fruit = Batch::default();
        super::super::stock::item(
            &mut fruit,
            ItemKind::Apple,
            Vec3::ZERO,
            f32::from(size_mm) / 1000.0,
            usize::from(key.1),
        );
        let mut mesh = fruit.into_mesh();
        mesh.asset_usage = RenderAssetUsages::RENDER_WORLD;
        let handle = meshes.add(mesh);
        self.apple_meshes.insert(key, handle.clone());
        handle
    }
}

pub(super) struct Figure {
    entity: Option<Entity>,
    root: Entity,
    skin: SkinnedMesh,
    detailed_heads: bool,
}

impl Figure {
    pub(super) fn spawn(
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        pool: &mut CharacterAssetPool,
        standard_materials: &Assets<StandardMaterial>,
        palette_materials: &mut Assets<CharacterPaletteMaterial>,
        resident: &Resident,
        patient: bool,
        joints: Joints,
        binding: super::SkinBinding<'_>,
    ) -> Self {
        let skin = SkinnedMesh {
            inverse_bindposes: binding.transforms.clone(),
            joints: joints.entities(),
        };
        let mut figure = Self {
            entity: None,
            root: joints.root,
            skin,
            detailed_heads: binding.detailed_heads,
        };
        figure.dress(
            commands,
            meshes,
            assets,
            pool,
            standard_materials,
            palette_materials,
            resident,
            patient,
        );
        figure
    }

    pub(super) fn dress(
        &mut self,
        commands: &mut Commands,
        meshes: &mut Assets<Mesh>,
        assets: &ViewAssets,
        pool: &mut CharacterAssetPool,
        standard_materials: &Assets<StandardMaterial>,
        palette_materials: &mut Assets<CharacterPaletteMaterial>,
        resident: &Resident,
        patient: bool,
    ) {
        let tailored = assets
            .live
            .as_ref()
            .is_some_and(|live| live.resident_fabrics.is_some());
        let arch_key =
            CharacterArchetypeKey::from_resident(resident, patient, self.detailed_heads, tailored);
        let mesh_handle = pool.get_or_build_archetype_mesh(arch_key, meshes);
        let mat_handle = pool.get_or_build_palette_material(
            resident,
            patient,
            tailored,
            assets,
            standard_materials,
            palette_materials,
        );
        if let Some(existing) = self.entity {
            commands
                .entity(existing)
                .insert((Mesh3d(mesh_handle), MeshMaterial3d(mat_handle)));
        } else {
            let shadow_mesh = pool.contact_shadow_mesh(meshes);
            let mut root_entity = commands.spawn((
                Mesh3d(mesh_handle),
                MeshMaterial3d(mat_handle),
                self.skin.clone(),
                Aabb::from_min_max(Vec3::new(-0.6, 0.0, -0.6), Vec3::new(0.6, 2.1, 0.6)),
                NoAutoAabb,
                Transform::IDENTITY,
                Visibility::Inherited,
                ChildOf(self.root),
            ));
            let id = root_entity.id();
            let _ = &mut root_entity;
            if let Some(shadow_mat) = assets
                .live
                .as_ref()
                .and_then(|live| live.resident_fabrics.as_ref())
                .map(Fabrics::contact_shadow)
            {
                commands.spawn((
                    Mesh3d(shadow_mesh),
                    MeshMaterial3d(shadow_mat.clone()),
                    bevy::light::NotShadowCaster,
                    Transform::from_xyz(0.0, 0.014, 0.0),
                    Visibility::Inherited,
                    ChildOf(self.root),
                ));
            }
            self.entity = Some(id);
        }
    }
}

fn build_merged_archetype_mesh(key: CharacterArchetypeKey) -> Mesh {
    let (appearance, interior_use, patient) = key.canonical_inputs();
    // Neutral canonical base colors; actual skin/cloth/hair dyes apply per instance in shader.
    let clothes = Clothes {
        patient,
        shirt: [255, 255, 255],
        trousers: [220, 220, 220],
        skin: [255, 255, 255],
        hair: [255, 255, 255],
        accent: [235, 235, 235],
    };
    let wardrobe = if key.tailored {
        Wardrobe::tailored(appearance, interior_use, patient)
    } else {
        Wardrobe::new(appearance, interior_use, patient)
    };
    let styled = |part, mut mesh: Batch| {
        wardrobe.fit(part, &mut mesh, &clothes);
        mesh
    };
    let (garment, trim) = torso(&clothes, interior_use, appearance);
    let garment = styled(Part::Garment, garment);
    let trim = styled(Part::Trim, trim);
    let (face_batch, face_zones) = if key.detailed_head {
        // Spread representative maturity across the 6 pooled (body, head) slots so authored beards,
        // facial folds, and hair greying in `face::mesh_with_zones` are active (age 34 forced 0.0).
        const POOLED_AGES: [u8; 6] = [26, 42, 60, 31, 48, 66];
        let age = POOLED_AGES[usize::from((key.body & 1) * 3 + (key.head % 3))];
        face::mesh_with_zones(appearance, age, &clothes, wardrobe.head_cover())
    } else {
        let head = styled(Part::Head, Batch::default());
        let len = head.positions.len();
        (head, vec![0.2; len])
    };
    let upper_arm = styled(Part::Sleeve, sleeve(&clothes));
    let lower_arm = styled(Part::Forearm, forearm(&clothes));
    let upper_leg = styled(Part::Thigh, thigh(&clothes));
    let lower_leg = styled(Part::Shin, shin(&clothes));
    let cuffs = styled(Part::ForearmFabric, Batch::default());
    let calves = styled(Part::ShinFabric, Batch::default());

    let mut merged = Surface::default();
    // Garment includes collar/lapel accent (0.95), upper shirt (0.4), and lower trouser band (0.6).
    let garment_zones: Vec<f32> = garment
        .positions
        .iter()
        .map(|p| {
            if !patient && p[1] < 0.88 {
                0.6
            } else if !patient && p[1] > 1.245 {
                0.95
            } else {
                0.4
            }
        })
        .collect();
    merged.add_with_zones(&garment, 0, None, &garment_zones);
    // Neck (y >= 1.24) is skin (0.2); belts, satchels, straps, pouches, and trim are leather/accent (0.95).
    let trim_zones: Vec<f32> = trim
        .positions
        .iter()
        .map(|p| if p[1] >= 1.235 { 0.2 } else { 0.95 })
        .collect();
    merged.add_with_zones(&trim, 0, None, &trim_zones);
    merged.add_with_zones(&face_batch, 1, None, &face_zones);
    for shoulder in [2, 6] {
        let elbow = shoulder + 1;
        let hip = shoulder + 2;
        let knee = shoulder + 3;
        let rest = pivots();
        let arm = Some(Bend::new(shoulder, elbow, rest[elbow as usize].y, 0.055));
        let leg = Some(Bend::new(hip, knee, rest[knee as usize].y, 0.062));
        merged.add_uniform(&upper_arm, shoulder, arm, 0.4);
        merged.add_uniform(&lower_arm, elbow, arm, 0.2);
        merged.add_uniform(&cuffs, elbow, arm, 0.95);
        merged.add_uniform(&upper_leg, hip, leg, 0.6);
        merged.add_uniform(&calves, knee, leg, 0.6);
        // Upper shin keeps trouser tint (0.6); ankle & boot below y = -0.21 use authored leather/sole (0.0).
        let shin_zones: Vec<f32> = lower_leg
            .positions
            .iter()
            .map(|p| if p[1] < -0.20 { 0.0 } else { 0.6 })
            .collect();
        merged.add_with_zones(&lower_leg, knee, leg, &shin_zones);
    }
    let repeat = if key.tailored {
        Paint::from(wardrobe.fabric(Part::Garment))
            .fabric()
            .map_or(0.32, |(_, repeat, _)| repeat)
    } else {
        0.32
    };
    merged.finish_merged(repeat)
}

#[derive(Clone, Copy)]
struct Bend {
    high: u16,
    low: u16,
    y: f32,
    half_band: f32,
}

impl Bend {
    fn new(high: u16, low: u16, y: f32, half_band: f32) -> Self {
        Self {
            high,
            low,
            y,
            half_band,
        }
    }

    fn at(self, y: f32) -> ([u16; 4], [f32; 4]) {
        let t = (0.5 + (y - self.y) / (2.0 * self.half_band)).clamp(0., 1.);
        let high = t * t * (3. - 2. * t);
        ([self.high, self.low, 0, 0], [high, 1. - high, 0., 0.])
    }
}

#[derive(Default)]
struct Surface {
    mesh: Batch,
    indices: Vec<[u16; 4]>,
    weights: Vec<[f32; 4]>,
    zones: Vec<[f32; 2]>,
}

impl Surface {
    fn add_uniform(&mut self, part: &Batch, joint: u16, bend: Option<Bend>, zone: f32) {
        let offset = self.mesh.positions.len() as u32;
        let pivot = pivots()[joint as usize];
        for &local in &part.positions {
            let p = Vec3::from_array(local) + pivot;
            self.mesh.positions.push(p.to_array());
            let (joints, weights) =
                bend.map_or(([joint, 0, 0, 0], [1., 0., 0., 0.]), |b| b.at(p.y));
            self.indices.push(joints);
            self.weights.push(weights);
            let shade_h = (p.y / 1.45).clamp(0.0, 1.0);
            self.zones.push([zone, shade_h]);
        }
        self.mesh.normals.extend_from_slice(&part.normals);
        self.mesh.colors.extend_from_slice(&part.colors);
        self.mesh
            .indices
            .extend(part.indices.iter().map(|&i| i + offset));
    }

    fn add_with_zones(&mut self, part: &Batch, joint: u16, bend: Option<Bend>, zones: &[f32]) {
        let offset = self.mesh.positions.len() as u32;
        let pivot = pivots()[joint as usize];
        for (&local, &zone) in part.positions.iter().zip(zones) {
            let p = Vec3::from_array(local) + pivot;
            self.mesh.positions.push(p.to_array());
            let (joints, weights) =
                bend.map_or(([joint, 0, 0, 0], [1., 0., 0., 0.]), |b| b.at(p.y));
            self.indices.push(joints);
            self.weights.push(weights);
            let shade_h = (p.y / 1.45).clamp(0.0, 1.0);
            self.zones.push([zone, shade_h]);
        }
        self.mesh.normals.extend_from_slice(&part.normals);
        self.mesh.colors.extend_from_slice(&part.colors);
        self.mesh
            .indices
            .extend(part.indices.iter().map(|&i| i + offset));
    }

    fn finish_merged(self, repeat: f32) -> Mesh {
        let mut mesh = fabric_mesh_with_usage(self.mesh, repeat, RenderAssetUsages::RENDER_WORLD);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, self.zones);
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(self.indices),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, self.weights);
        mesh
    }
}

pub(crate) fn build_contact_shadow_disc(radius: f32, alpha: f32) -> Mesh {
    const SEGMENTS: u32 = 16;
    let mut positions = Vec::with_capacity(SEGMENTS as usize + 1);
    let mut normals = Vec::with_capacity(SEGMENTS as usize + 1);
    let mut colors = Vec::with_capacity(SEGMENTS as usize + 1);
    let mut indices = Vec::with_capacity(SEGMENTS as usize * 3);
    // Subtle dark-slate grounding disc; center darker than rim.
    let c = 1.0 - alpha.clamp(0.0, 0.65);
    positions.push([0.0, 0.0, 0.0]);
    normals.push([0.0, 1.0, 0.0]);
    colors.push([0.03 * c, 0.035 * c, 0.045 * c, alpha]);
    for i in 0..SEGMENTS {
        let a = std::f32::consts::TAU * i as f32 / SEGMENTS as f32;
        positions.push([radius * a.cos(), 0.0, radius * a.sin() * 0.90]);
        normals.push([0.0, 1.0, 0.0]);
        colors.push([0.04, 0.045, 0.055, 0.0]);
        let next = 1 + (i + 1) % SEGMENTS;
        indices.extend([0, next, 1 + i]);
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices))
}

#[allow(dead_code)]
fn finish_linen(batch: Batch) -> Mesh {
    let mut mesh = linen_mesh(batch);
    mesh.asset_usage = RenderAssetUsages::RENDER_WORLD;
    mesh
}

fn fabric_mesh_with_usage(batch: Batch, repeat: f32, usage: RenderAssetUsages) -> Mesh {
    let attributes = batch.positions.iter().zip(&batch.normals).map(|(&p, &n)| {
        let point = Vec3::from(p);
        let normal = Vec3::from(n).normalize_or_zero();
        let absolute = normal.abs();
        let (u, v) = if absolute.y > absolute.x.max(absolute.z) {
            (Vec3::X, Vec3::Z)
        } else if absolute.x > absolute.z {
            (Vec3::Z, Vec3::Y)
        } else {
            (Vec3::X, Vec3::Y)
        };
        let tangent = (u - normal * normal.dot(u)).normalize_or_zero();
        let tangent = if tangent.length_squared() < 1e-6 {
            Vec3::X
        } else {
            tangent
        };
        let uv = [point.dot(u) / repeat, point.dot(v) / repeat];
        let handedness = if normal.cross(tangent).dot(-v) < 0.0 {
            -1.0
        } else {
            1.0
        };
        (uv, tangent.extend(handedness).to_array())
    });
    let (uv, tangent): (Vec<[f32; 2]>, Vec<[f32; 4]>) = attributes.unzip();
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, usage);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, batch.positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, batch.normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, batch.colors);
    mesh.insert_indices(Indices::U32(batch.indices));
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tangent);
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustc_hash::FxHashSet;

    #[test]
    fn seam_weights_are_shared_and_remote_contacts_stay_rigid() {
        let elbow = pivots()[3].y;
        let bend = Bend::new(2, 3, elbow, 0.055);
        assert_eq!(bend.at(elbow).1, [0.5, 0.5, 0., 0.]);
        assert_eq!(bend.at(elbow + 0.12).1, [1., 0., 0., 0.]);
        assert_eq!(bend.at(elbow - 0.19).1, [0., 1., 0., 0.]);
        for y in [-1., elbow - 0.02, elbow, elbow + 0.02, 2.] {
            let (indices, weights) = bend.at(y);
            assert_eq!(indices, [2, 3, 0, 0]);
            assert!((weights.iter().sum::<f32>() - 1.).abs() < 0.0001);
        }
        assert_eq!(inverse_binds().len(), pivots().len());
    }

    #[test]
    fn fabric_maps_keep_metric_scale_and_orthogonal_tangents() {
        let normals = [
            Vec3::Z,
            Vec3::X,
            Vec3::Y,
            Vec3::new(-1., 0.25, 0.7).normalize(),
        ];
        let batch = Batch {
            positions: vec![[-0.18, 0.36, 0.54]; normals.len()],
            normals: normals.map(|normal| normal.to_array()).to_vec(),
            colors: vec![[1.; 4]; normals.len()],
            ..default()
        };
        let mesh = fabric_mesh_with_usage(batch, 0.36, RenderAssetUsages::default());
        let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("missing cloth UVs");
        };
        let Some(VertexAttributeValues::Float32x4(tangents)) =
            mesh.attribute(Mesh::ATTRIBUTE_TANGENT)
        else {
            panic!("missing cloth tangents");
        };
        assert_eq!(uv[0], [-0.5, 1.]);
        assert_eq!(uv[1], [1.5, 1.]);
        assert_eq!(uv[2], [-0.5, 1.5]);
        for (normal, &tangent) in normals.iter().zip(tangents) {
            let tangent = Vec4::from_array(tangent);
            assert!(tangent.truncate().is_normalized());
            assert!(normal.dot(tangent.truncate()).abs() < 0.0001);
            assert_eq!(tangent.w.abs(), 1.);
        }
        // Verify Bevy TBN bitangent points along -v (-dP/dv) for OpenGL +G = up normal maps.
        let n0 = normals[0]; // +Z
        let t0 = Vec4::from_array(tangents[0]);
        let b0 = t0.w * n0.cross(t0.truncate());
        assert!(b0.abs_diff_eq(Vec3::NEG_Y, 1e-5));
    }

    #[test]
    fn merged_archetype_pool_caps_at_48_meshes_with_render_world_usage() {
        let mut pool = CharacterAssetPool::default();
        let mut meshes = Assets::<Mesh>::default();
        let uses = [
            InteriorUse::Domestic,
            InteriorUse::Reading,
            InteriorUse::Workshop,
            InteriorUse::Weaving,
            InteriorUse::Catering,
            InteriorUse::Clinical,
            InteriorUse::Nursing,
            InteriorUse::Retail,
        ];
        let mut unique_keys = FxHashSet::default();
        for i in 0..500u64 {
            let appearance = i.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let interior_use = uses[(i as usize) % uses.len()];
            let patient = i.is_multiple_of(13);
            let dummy_resident = Resident {
                id: i,
                name: String::new(),
                occupation: "",
                interior_use,
                temperament: sandbox_world::inhabitants::Temperament::Steady,
                appearance,
                age_years: 30,
                dna: None,
                social: None,
                at: worldgen::storeys::StoreyPosition {
                    point: worldgen::Point::new(0, 0),
                    level: 0,
                },
                seated_at: None,
                home_activity: None,
                home_activity_fixture: None,
                watching: None,
                assigned_seat: None,
                assigned_projector: None,
                patient_bed: None,
                guest_bed: None,
                resting_at: None,
                linen_for: None,
                linen_bed: None,
                clinical_counter: None,
                clinical_source: None,
                bank_counter: None,
                warehouse_work: None,
                facing: 0,
                activity: sandbox_world::inhabitants::Activity::Waiting,
                hunger: 0,
                meals: 0,
                jobs: 0,
                deliveries: 0,
                carrying: None,
            };
            let key = CharacterArchetypeKey::from_resident(&dummy_resident, patient, true, true);
            unique_keys.insert(key);
            let handle = pool.get_or_build_archetype_mesh(key, &mut meshes);
            let mesh = meshes.get(&handle).expect("archetype mesh exists");
            assert_eq!(mesh.asset_usage, RenderAssetUsages::RENDER_WORLD);
            assert!(mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX).is_some());
            assert!(mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT).is_some());
            assert!(mesh.attribute(Mesh::ATTRIBUTE_UV_1).is_some());
            assert!(mesh.indices().is_some());
        }
        assert!(unique_keys.len() <= MAX_CHARACTER_ARCHETYPES);
        assert!(pool.archetype_mesh_count() <= MAX_CHARACTER_ARCHETYPES);
    }
}
