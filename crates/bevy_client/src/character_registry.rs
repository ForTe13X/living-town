//! Character bodies, wardrobe, hair, crowd and held prop assets.
//! Runtime loading and the packaged fallback use the same manifest schema.
#![warn(clippy::unwrap_used)]

use std::f32::consts::TAU;

use bevy::{
    asset::RenderAssetUsages,
    gltf::GltfAssetLabel,
    image::{
        ImageAddressMode, ImageFilterMode, ImageLoaderSettings, ImageSampler,
        ImageSamplerDescriptor,
    },
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use serde::Deserialize;

pub use crate::character_cast::{
    AssembledWardrobeSpec, Cc0ActorSpawnSpec, Cc0PoseHint, clinical_patient_wardrobe_spec,
    rebind_canonical_cc0_wardrobe, spawn_canonical_cc0_actor, update_canonical_cc0_actor,
};
mod coils;
mod panels;
pub(crate) use coils::Coils;
pub(crate) use panels::{Panel, Panels};

/// Canonical repo-relative manifest path.
pub const CHARACTER_MANIFEST_REPO_PATH: &str = "assets/kits/characters/character_manifest.json";
/// Canonical Bevy asset paths matching `assets/kits/characters/character_manifest.json`.
pub const CC0_LOD0_ASSET_PATH: &str = "kits/characters/cc0_human_v3_sculpt_lod0.glb";
pub const CC0_LOD1_ASSET_PATH: &str = "kits/characters/cc0_human_v3_sculpt_lod1.glb";
pub const CC0_LOD2_ASSET_PATH: &str = "kits/characters/cc0_human_v3_sculpt_lod2.glb";
pub const MODULAR_WARDROBE_LOD0_ASSET_PATH: &str = "kits/characters/modular_wardrobe_v3_sculpt.glb";
pub const MODULAR_WARDROBE_LOD1_ASSET_PATH: &str = "kits/characters/modular_wardrobe_v3_lod1.glb";
pub const CC0_VAT_MESH_ASSET_PATH: &str = "kits/characters/cc0_human_v3_vat.glb";
pub const CC0_VAT_POS_ASSET_PATH: &str = "kits/characters/vat_pos.ktx2";
pub const CC0_VAT_NRM_ASSET_PATH: &str = "kits/characters/vat_nrm.ktx2";
pub const CC0_BILLBOARD_IMPOSTOR_ASSET_PATH: &str = "kits/characters/billboard_impostor.ktx2";
pub const CC0_VAT_MANIFEST_ASSET_PATH: &str = "kits/characters/vat_manifest.json";
pub const PROP_WOVEN_MARKET_TOTE_ASSET_PATH: &str = "kits/models/prop_woven_market_tote.glb";
pub const CANONICAL_WARDROBE_SLOT_COUNT: usize = 100;
pub const CANONICAL_COLOR0_CONVENTION: &str = "pin_weight_r1_pinned";
pub const CANONICAL_OGC_CLOTH_SLOTS: [usize; 8] = [13, 16, 22, 24, 25, 30, 32, 34];
pub const CANONICAL_CHAR_VRAM_BUDGET_MIB: f32 = 58.0;

/// Legacy character asset path markers strictly forbidden from active registry paths.
pub const FORBIDDEN_LEGACY_CHARACTER_PATTERNS: [&str; 10] = [
    "char_claire",
    "char_elena",
    "char_julien",
    "char_marcus",
    "hero_vivid",
    "explorer-skinned",
    "cc0_human_v2",
    "modular_wardrobe_v2",
    "humanoid_lod1",
    "person-",
];

/// Skeletal body & wardrobe detail tier for sculpted CC0 v3 characters.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum Cc0BodyLod {
    #[default]
    Lod0,
    Lod1,
    Lod2,
}

/// `Startup` ordering set for `CharacterRegistryPlugin` so `CharacterCastPlugin` and downstream
/// consumers initialize after `CharacterAssetRegistry` is inserted.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CharacterRegistryStartupSet;

/// `PostUpdate` ordering set for all character cast transform/pose/prop updates so camera followers
/// (`F8` resident follow-cam) read freshly stepped poses before transform propagation.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CharacterCastPostSet;

// ============================================================================
// Canonical `character_manifest.json` Schema (`schema_version == 1`)
// ============================================================================

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ManifestBodyEntry {
    pub asset_path: String,
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub skeleton: String,
    #[serde(default)]
    pub joint_count: usize,
    #[serde(default)]
    pub mesh_count: usize,
    #[serde(default)]
    pub morph_count: usize,
    #[serde(default)]
    pub animation_count: usize,
    #[serde(default)]
    pub vertex_count: usize,
    #[serde(default)]
    pub triangle_count: usize,
    #[serde(default)]
    pub max_triangles: usize,
    #[serde(default)]
    pub height_m: f32,
    #[serde(default)]
    pub sha256: String,
    /// Optional in older kits. Bind-local metres, keyed by the joint name.
    #[serde(default)]
    pub eye_pivots_m: std::collections::BTreeMap<String, [f32; 3]>,
    /// One translation in head axes for each identity morph, in LOD0 order.
    #[serde(default)]
    pub eye_socket_deltas_m: std::collections::BTreeMap<String, [[f32; 3]; 12]>,
}

impl ManifestBodyEntry {
    pub(crate) fn eye_pivot(&self, name: &str) -> Vec3 {
        self.eye_pivots_m
            .get(name)
            .copied()
            .map(Vec3::from)
            .unwrap_or_default()
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ManifestBodies {
    pub lod0: ManifestBodyEntry,
    pub lod1: ManifestBodyEntry,
    pub lod2: ManifestBodyEntry,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ManifestWardrobeEntry {
    pub asset_path: String,
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub skeleton: String,
    #[serde(default)]
    pub joint_count: usize,
    #[serde(default)]
    pub mesh_count: usize,
    #[serde(default)]
    pub vertex_count: usize,
    #[serde(default)]
    pub triangle_count: usize,
    #[serde(default)]
    pub max_triangles: usize,
    #[serde(default)]
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ManifestWardrobeSlot {
    pub index: usize,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub ogc_cloth: bool,
    #[serde(default)]
    pub coiled: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ManifestWardrobe {
    pub slot_count: usize,
    #[serde(default)]
    pub color0_convention: String,
    #[serde(default)]
    pub ogc_cloth_slots: Vec<usize>,
    pub lod0: ManifestWardrobeEntry,
    pub lod1: ManifestWardrobeEntry,
    #[serde(default)]
    pub slots: Vec<ManifestWardrobeSlot>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ManifestTextureChannel {
    pub asset_path: String,
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ManifestTextureTriplet {
    #[serde(default)]
    pub resolution: u32,
    #[serde(default)]
    pub alpha_cutout: bool,
    pub diffuse: ManifestTextureChannel,
    pub arm: ManifestTextureChannel,
    pub normal: ManifestTextureChannel,
    /// Iris centres and limbus radii on a dual-globe chart. Absent on older painted kits.
    #[serde(default)]
    pub iris_regions_uv: Option<[[f32; 3]; 2]>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ManifestTextures {
    pub char_skin: ManifestTextureTriplet,
    pub char_eye: ManifestTextureTriplet,
    pub hair_strands: ManifestTextureTriplet,
    pub wardrobe_fabrics: ManifestTextureTriplet,
    pub footwear_leather: ManifestTextureTriplet,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ManifestVat {
    pub manifest_asset_path: String,
    #[serde(default)]
    pub manifest_file: String,
    #[serde(default)]
    pub manifest_sha256: String,
    pub mesh_asset_path: String,
    #[serde(default)]
    pub mesh_file: String,
    #[serde(default)]
    pub mesh_sha256: String,
    #[serde(default)]
    pub joint_count: usize,
    #[serde(default)]
    pub clip_count: usize,
    pub pos_asset_path: String,
    #[serde(default)]
    pub pos_file: String,
    #[serde(default)]
    pub pos_sha256: String,
    pub nrm_asset_path: String,
    #[serde(default)]
    pub nrm_file: String,
    #[serde(default)]
    pub nrm_sha256: String,
    pub billboard_asset_path: String,
    #[serde(default)]
    pub billboard_file: String,
    #[serde(default)]
    pub billboard_sha256: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ManifestPropEntry {
    pub asset_path: String,
    #[serde(default)]
    pub repo_path: String,
    #[serde(default)]
    pub socket_joint: String,
    #[serde(default)]
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ManifestProps {
    pub woven_market_tote: ManifestPropEntry,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct CharacterManifest {
    pub schema_version: u32,
    pub vram_budget_mib: f32,
    #[serde(default)]
    pub asset_root: String,
    pub bodies: ManifestBodies,
    pub wardrobe: ManifestWardrobe,
    pub textures: ManifestTextures,
    pub vat: ManifestVat,
    pub props: ManifestProps,
    #[serde(default)]
    pub retired_dead_glbs: Vec<String>,
}

impl CharacterManifest {
    /// Package the validated asset listing with the client. Headless runs
    /// retain slot metadata even when no loose assets are available.
    pub fn canonical_fallback() -> Self {
        Self::from_json_str(include_str!(
            "../../../assets/kits/characters/character_manifest.json"
        ))
        .expect("bundled character manifest must pass registry validation")
    }

    /// Parse and validate a `character_manifest.json` payload.
    pub fn from_json_str(raw: &str) -> Result<Self, String> {
        let manifest: Self = serde_json::from_str(raw)
            .map_err(|err| format!("failed to parse character_manifest.json: {err}"))?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Always read slot metadata beside the meshes. A launcher, QA run
    /// or another worktree can have a different manifest in its cwd.
    pub fn load_or_fallback() -> Self {
        let path = crate::project_asset_root().join(CHARACTER_MANIFEST_REPO_PATH);
        if let Ok(raw) = std::fs::read_to_string(&path) {
            match Self::from_json_str(&raw) {
                Ok(manifest) => return manifest,
                Err(err) => bevy::log::warn!(
                    "Invalid character manifest {} ({err}), using packaged version",
                    path.display()
                ),
            }
        }
        Self::canonical_fallback()
    }

    /// Enumerate every active asset path managed by the canonical registry.
    pub fn all_active_asset_paths(&self) -> Vec<&str> {
        vec![
            self.bodies.lod0.asset_path.as_str(),
            self.bodies.lod1.asset_path.as_str(),
            self.bodies.lod2.asset_path.as_str(),
            self.wardrobe.lod0.asset_path.as_str(),
            self.wardrobe.lod1.asset_path.as_str(),
            self.textures.char_skin.diffuse.asset_path.as_str(),
            self.textures.char_skin.arm.asset_path.as_str(),
            self.textures.char_skin.normal.asset_path.as_str(),
            self.textures.char_eye.diffuse.asset_path.as_str(),
            self.textures.char_eye.arm.asset_path.as_str(),
            self.textures.char_eye.normal.asset_path.as_str(),
            self.textures.hair_strands.diffuse.asset_path.as_str(),
            self.textures.hair_strands.arm.asset_path.as_str(),
            self.textures.hair_strands.normal.asset_path.as_str(),
            self.textures.wardrobe_fabrics.diffuse.asset_path.as_str(),
            self.textures.wardrobe_fabrics.arm.asset_path.as_str(),
            self.textures.wardrobe_fabrics.normal.asset_path.as_str(),
            self.textures.footwear_leather.diffuse.asset_path.as_str(),
            self.textures.footwear_leather.arm.asset_path.as_str(),
            self.textures.footwear_leather.normal.asset_path.as_str(),
            self.vat.manifest_asset_path.as_str(),
            self.vat.mesh_asset_path.as_str(),
            self.vat.pos_asset_path.as_str(),
            self.vat.nrm_asset_path.as_str(),
            self.vat.billboard_asset_path.as_str(),
            self.props.woven_market_tote.asset_path.as_str(),
        ]
    }

    /// Validate structural invariants, wardrobe LOD separation, `COLOR_0` convention, and zero
    /// forbidden legacy character paths.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err(format!(
                "unsupported character_manifest schema_version {}",
                self.schema_version
            ));
        }
        if !self.vram_budget_mib.is_finite()
            || self.vram_budget_mib <= 0.0
            || self.vram_budget_mib > CANONICAL_CHAR_VRAM_BUDGET_MIB + 0.01
        {
            return Err(format!(
                "invalid vram_budget_mib {} (must be in (0, 58.0])",
                self.vram_budget_mib
            ));
        }
        if let Some(regions) = self.textures.char_eye.iris_regions_uv {
            let [[u, v, a], [x, y, b]] = regions;
            if !regions
                .iter()
                .all(|&[x, y, r]| r > 0. && (r..=1. - r).contains(&x) && (r..=1. - r).contains(&y))
                || (u - x).hypot(v - y) <= (a + b) * 1.68
            {
                return Err("overlapping or invalid eye atlas".into());
            }
        }
        let pivots = &self.bodies.lod0.eye_pivots_m;
        if !pivots.is_empty()
            && (pivots.len() != 2
                || !["L_Eye", "R_Eye"].iter().all(|name| {
                    pivots
                        .get(*name)
                        .is_some_and(|v| Vec3::from(*v).length() <= 0.035)
                }))
        {
            return Err("invalid LOD0 eye pivot pair".into());
        }
        let sockets = &self.bodies.lod0.eye_socket_deltas_m;
        if !sockets.is_empty()
            && (sockets.len() != 2
                || !pivots.keys().eq(sockets.keys())
                || !sockets.values().all(|deltas| {
                    deltas.iter().map(|&v| Vec3::from(v).length()).sum::<f32>() <= 0.006
                }))
        {
            return Err("invalid LOD0 eye socket deformation".into());
        }
        if self.wardrobe.slot_count != CANONICAL_WARDROBE_SLOT_COUNT {
            return Err(format!(
                "expected {} wardrobe slots, got {}",
                CANONICAL_WARDROBE_SLOT_COUNT, self.wardrobe.slot_count
            ));
        }
        let mut seen = [false; CANONICAL_WARDROBE_SLOT_COUNT];
        for slot in &self.wardrobe.slots {
            if slot.index >= seen.len() || seen[slot.index] {
                return Err(format!("invalid or repeated wardrobe slot {}", slot.index));
            }
            seen[slot.index] = true;
            if slot.coiled && slot.category != "hair" {
                return Err(format!(
                    "curl texture requested on non-hair slot {}",
                    slot.index
                ));
            }
        }
        if self.wardrobe.lod0.asset_path == self.wardrobe.lod1.asset_path {
            return Err(
                "wardrobe.lod0 and wardrobe.lod1 must reference distinct 72j/38j GLBs".to_string(),
            );
        }
        if !self.wardrobe.color0_convention.is_empty()
            && self.wardrobe.color0_convention != CANONICAL_COLOR0_CONVENTION
        {
            return Err(format!(
                "unexpected color0_convention '{}', expected '{CANONICAL_COLOR0_CONVENTION}'",
                self.wardrobe.color0_convention
            ));
        }
        for path in self.all_active_asset_paths() {
            if path.trim().is_empty() {
                return Err("character_manifest contains an empty active asset_path".to_string());
            }
            for forbidden in FORBIDDEN_LEGACY_CHARACTER_PATTERNS {
                if path.contains(forbidden) {
                    return Err(format!(
                        "character_manifest active path '{path}' references retired legacy pattern '{forbidden}'"
                    ));
                }
            }
        }
        Ok(())
    }
}

// ============================================================================
// Preloaded Handle Bundles & `CharacterAssetRegistry` Resource
// ============================================================================

/// Shared KTX2 PBR texture triplet (`Diffuse` sRGB, `nor_gl` linear, `arm` linear).
#[derive(Clone, Debug)]
pub struct CharacterPbrTextures {
    pub diffuse: Handle<Image>,
    pub normal: Handle<Image>,
    pub arm: Handle<Image>,
}

/// Canonical VAT & billboard impostor crowd assets sourced from `character_manifest.json`.
#[derive(Clone, Debug)]
pub struct CharacterVatAssets {
    pub mesh_path: String,
    pub vat_pos_path: String,
    pub vat_nrm_path: String,
    pub billboard_path: String,
    pub vat_manifest_path: String,
    pub mesh: Handle<Mesh>,
    pub vat_pos: Handle<Image>,
    pub vat_nrm: Handle<Image>,
    pub billboard_impostor: Handle<Image>,
}

/// Bone-socketed physical PBR hand props shared across all canonical CC0 actors.
/// Uses canonical `footwear_leather` KTX2 PBR textures (zero `person-boot-leather` refs!).
#[derive(Clone, Debug)]
pub struct HeldPropAssets {
    pub woven_market_tote_scene: Handle<WorldAsset>,
    pub mat_leather: Handle<StandardMaterial>,
    pub mat_brass: Handle<StandardMaterial>,
    pub mat_aluminum: Handle<StandardMaterial>,
    pub mat_book_cover: Handle<StandardMaterial>,
    pub mat_pages: Handle<StandardMaterial>,
    pub mat_espresso: Handle<StandardMaterial>,
    pub mat_cast_iron: Handle<StandardMaterial>,
    pub mat_sear_jus: Handle<StandardMaterial>,
    pub mat_olivewood: Handle<StandardMaterial>,
    pub mat_wicker_tote: Handle<StandardMaterial>,
    pub mat_produce_red: Handle<StandardMaterial>,
    pub mat_produce_herb: Handle<StandardMaterial>,
    pub mat_baguette: Handle<StandardMaterial>,
    pub mat_lantern_glow: Handle<StandardMaterial>,
    pub mat_violin_amber: Handle<StandardMaterial>,
    pub case_body: Handle<Mesh>,
    pub case_flap: Handle<Mesh>,
    pub case_strap: Handle<Mesh>,
    pub case_clasp: Handle<Mesh>,
    pub case_handle_bar: Handle<Mesh>,
    pub case_handle_post: Handle<Mesh>,
    pub pole_grip: Handle<Mesh>,
    pub pole_collar: Handle<Mesh>,
    pub pole_shaft: Handle<Mesh>,
    pub pole_basket: Handle<Mesh>,
    pub pole_tip: Handle<Mesh>,
    pub book_spine: Handle<Mesh>,
    pub book_cover: Handle<Mesh>,
    pub book_pages: Handle<Mesh>,
    pub cup_body: Handle<Mesh>,
    pub cup_crema: Handle<Mesh>,
    pub cup_handle: Handle<Mesh>,
    pub skillet_pan: Handle<Mesh>,
    pub skillet_sear: Handle<Mesh>,
    pub skillet_handle: Handle<Mesh>,
    pub spoon_shaft: Handle<Mesh>,
    pub spoon_bowl: Handle<Mesh>,
    pub tote_body: Handle<Mesh>,
    pub tote_strap: Handle<Mesh>,
    pub tote_tomato: Handle<Mesh>,
    pub tote_herb: Handle<Mesh>,
    pub tote_baguette: Handle<Mesh>,
    pub lantern_cap: Handle<Mesh>,
    pub lantern_glass: Handle<Mesh>,
    pub lantern_post: Handle<Mesh>,
    pub cleaver_blade: Handle<Mesh>,
    pub cleaver_handle: Handle<Mesh>,
    pub violin_lower_bout: Handle<Mesh>,
    pub violin_upper_bout: Handle<Mesh>,
    pub violin_neck: Handle<Mesh>,
    pub violin_tailpiece: Handle<Mesh>,
}

fn build_char_pbr_prop_material(
    materials: &mut Assets<StandardMaterial>,
    tex: &CharacterPbrTextures,
    base_color: Color,
    perceptual_roughness: f32,
    metallic: f32,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color,
        base_color_texture: Some(tex.diffuse.clone()),
        normal_map_texture: Some(tex.normal.clone()),
        metallic_roughness_texture: Some(tex.arm.clone()),
        occlusion_texture: Some(tex.arm.clone()),
        perceptual_roughness,
        metallic,
        ..default()
    })
}

impl HeldPropAssets {
    pub fn load(
        server: &AssetServer,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        footwear_tex: &CharacterPbrTextures,
        tote_glb_asset_path: &str,
    ) -> Self {
        use crate::assembly_view::alpine_sanctuary::load_tiled_pbr_material;
        let woven_market_tote_scene =
            server.load(GltfAssetLabel::Scene(0).from_asset(tote_glb_asset_path.to_string()));
        let mat_leather = build_char_pbr_prop_material(
            materials,
            footwear_tex,
            Color::srgb(0.68, 0.40, 0.22),
            0.55,
            0.02,
        );
        let mat_brass = load_tiled_pbr_material(
            server,
            materials,
            "cinema-industrial-steel",
            Color::srgb(0.95, 0.80, 0.42),
            false,
        );
        let mat_aluminum = load_tiled_pbr_material(
            server,
            materials,
            "cinema-industrial-steel",
            Color::srgb(0.84, 0.88, 0.92),
            false,
        );
        let mat_book_cover = load_tiled_pbr_material(
            server,
            materials,
            "bank-tobacco-twill",
            Color::srgb(0.76, 0.32, 0.24),
            false,
        );
        let mat_pages = load_tiled_pbr_material(
            server,
            materials,
            "clinical-sheet",
            Color::srgb(0.96, 0.93, 0.86),
            false,
        );
        let mat_espresso = build_char_pbr_prop_material(
            materials,
            footwear_tex,
            Color::srgb(0.24, 0.14, 0.08),
            0.22,
            0.0,
        );
        let mat_cast_iron = load_tiled_pbr_material(
            server,
            materials,
            "cinema-industrial-steel",
            Color::srgb(0.22, 0.24, 0.27),
            false,
        );
        let mat_sear_jus = build_char_pbr_prop_material(
            materials,
            footwear_tex,
            Color::srgb(0.68, 0.34, 0.14),
            0.35,
            0.0,
        );
        let mat_olivewood = build_char_pbr_prop_material(
            materials,
            footwear_tex,
            Color::srgb(0.86, 0.66, 0.38),
            0.62,
            0.0,
        );
        let mat_wicker_tote = load_tiled_pbr_material(
            server,
            materials,
            "bank-tobacco-twill",
            Color::srgb(0.82, 0.70, 0.50),
            false,
        );
        let mat_produce_red = build_char_pbr_prop_material(
            materials,
            footwear_tex,
            Color::srgb(0.84, 0.22, 0.16),
            0.38,
            0.0,
        );
        let mat_produce_herb = load_tiled_pbr_material(
            server,
            materials,
            "bank-tobacco-twill",
            Color::srgb(0.24, 0.58, 0.26),
            false,
        );
        let mat_baguette = load_tiled_pbr_material(
            server,
            materials,
            "clinical-sheet",
            Color::srgb(0.88, 0.68, 0.36),
            false,
        );
        let mat_lantern_glow = {
            let h = load_tiled_pbr_material(
                server,
                materials,
                "clinical-sheet",
                Color::srgb(1.0, 0.86, 0.44),
                false,
            );
            if let Some(mut m) = materials.get_mut(&h) {
                m.emissive = LinearRgba::new(4.4, 2.7, 0.72, 1.0);
            }
            h
        };
        let mat_violin_amber = load_tiled_pbr_material(
            server,
            materials,
            "wood_floor",
            Color::srgb(0.86, 0.44, 0.14),
            false,
        );

        Self {
            woven_market_tote_scene,
            mat_leather,
            mat_brass,
            mat_aluminum,
            mat_book_cover,
            mat_pages,
            mat_espresso,
            mat_cast_iron,
            mat_sear_jus,
            mat_olivewood,
            mat_wicker_tote,
            mat_produce_red,
            mat_produce_herb,
            mat_baguette,
            mat_lantern_glow,
            mat_violin_amber,
            case_body: meshes.add(Cuboid::new(0.088, 0.275, 0.395)),
            case_flap: meshes.add(Cuboid::new(0.094, 0.088, 0.398)),
            case_strap: meshes.add(Cuboid::new(0.096, 0.278, 0.022)),
            case_clasp: meshes.add(Cuboid::new(0.100, 0.028, 0.030)),
            case_handle_bar: meshes.add(Cuboid::new(0.020, 0.018, 0.118)),
            case_handle_post: meshes.add(Cuboid::new(0.018, 0.044, 0.018)),
            pole_grip: meshes.add(Cylinder::new(0.017, 0.145)),
            pole_collar: meshes.add(Cylinder::new(0.021, 0.022)),
            pole_shaft: meshes.add(Cylinder::new(0.0085, 0.96)),
            pole_basket: meshes.add(Cylinder::new(0.044, 0.010)),
            pole_tip: meshes.add(Cone::new(0.0085, 0.046)),
            book_spine: meshes.add(Cuboid::new(0.022, 0.016, 0.205)),
            book_cover: meshes.add(Cuboid::new(0.142, 0.007, 0.206)),
            book_pages: meshes.add(Cuboid::new(0.132, 0.014, 0.194)),
            cup_body: meshes.add(Cylinder::new(0.036, 0.068)),
            cup_crema: meshes.add(Cylinder::new(0.031, 0.006)),
            cup_handle: meshes.add(Cuboid::new(0.024, 0.032, 0.010)),
            skillet_pan: meshes.add(Cylinder::new(0.125, 0.044)),
            skillet_sear: meshes.add(Cylinder::new(0.108, 0.009)),
            skillet_handle: meshes.add(Cuboid::new(0.024, 0.012, 0.165)),
            spoon_shaft: meshes.add(Cuboid::new(0.014, 0.010, 0.275)),
            spoon_bowl: meshes.add(Cylinder::new(0.028, 0.012)),
            tote_body: meshes.add(Cuboid::new(0.148, 0.235, 0.320)),
            tote_strap: meshes.add(Cuboid::new(0.018, 0.088, 0.018)),
            tote_tomato: meshes.add(Sphere::new(0.036)),
            tote_herb: meshes.add(Cuboid::new(0.068, 0.072, 0.068)),
            tote_baguette: meshes.add(Cylinder::new(0.026, 0.28)),
            lantern_cap: meshes.add(Cylinder::new(0.068, 0.024)),
            lantern_glass: meshes.add(Cylinder::new(0.052, 0.145)),
            lantern_post: meshes.add(Cylinder::new(0.008, 0.155)),
            cleaver_blade: meshes.add(Cuboid::new(0.008, 0.105, 0.215)),
            cleaver_handle: meshes.add(Cuboid::new(0.024, 0.032, 0.132)),
            violin_lower_bout: meshes.add(Cylinder::new(0.098, 0.038)),
            violin_upper_bout: meshes.add(Cylinder::new(0.076, 0.036)),
            violin_neck: meshes.add(Cuboid::new(0.024, 0.020, 0.265)),
            violin_tailpiece: meshes.add(Cuboid::new(0.036, 0.012, 0.112)),
        }
    }
}

fn load_pbr_triplet(server: &AssetServer, entry: &ManifestTextureTriplet) -> CharacterPbrTextures {
    // Keep the tapered ends off the dense roots in the fallback
    // atlas too. Fabric and leather repeat in both directions.
    let vertical = if entry.alpha_cutout {
        ImageAddressMode::ClampToEdge
    } else {
        ImageAddressMode::Repeat
    };
    let load_one = |path: &str, srgb: bool| {
        server
            .load_builder()
            .with_settings(move |settings: &mut ImageLoaderSettings| {
                settings.is_srgb = srgb;
                settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: vertical,
                    anisotropy_clamp: 8,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load(path.to_string())
    };
    CharacterPbrTextures {
        diffuse: load_one(&entry.diffuse.asset_path, true),
        normal: load_one(&entry.normal.asset_path, false),
        arm: load_one(&entry.arm.asset_path, false),
    }
}

fn load_vat_assets(server: &AssetServer, entry: &ManifestVat) -> CharacterVatAssets {
    let mesh = server.load(
        GltfAssetLabel::Primitive {
            mesh: 0,
            primitive: 0,
        }
        .from_asset(entry.mesh_asset_path.clone()),
    );
    let vat_sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Nearest,
        mipmap_filter: ImageFilterMode::Nearest,
        ..default()
    });
    let load_vat_tex = |path: &str, sampler: ImageSampler| {
        server
            .load_builder()
            .with_settings(move |settings: &mut ImageLoaderSettings| {
                settings.is_srgb = false;
                settings.sampler = sampler.clone();
            })
            .load(path.to_string())
    };
    let vat_pos = load_vat_tex(&entry.pos_asset_path, vat_sampler.clone());
    let vat_nrm = load_vat_tex(&entry.nrm_asset_path, vat_sampler);
    let billboard_impostor = server
        .load_builder()
        .with_settings(|settings: &mut ImageLoaderSettings| {
            settings.is_srgb = true;
            settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::ClampToEdge,
                address_mode_v: ImageAddressMode::ClampToEdge,
                ..ImageSamplerDescriptor::linear()
            });
        })
        .load(entry.billboard_asset_path.clone());

    CharacterVatAssets {
        mesh_path: entry.mesh_asset_path.clone(),
        vat_pos_path: entry.pos_asset_path.clone(),
        vat_nrm_path: entry.nrm_asset_path.clone(),
        billboard_path: entry.billboard_asset_path.clone(),
        vat_manifest_path: entry.manifest_asset_path.clone(),
        mesh,
        vat_pos,
        vat_nrm,
        billboard_impostor,
    }
}

/// Playable-distance OpenPBR textile weave family assigned deterministically per modular garment slot.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum FabricWeaveKind {
    /// Diagonal 2/2 twill ribs (denim jeans, chinos, work trousers, Parisian trench, trucker jacket).
    #[default]
    Twill = 0,
    /// Chevron-alternating tailored wool herringbone (blazer, tweed sportcoat, tailored trousers/slacks).
    Herringbone = 1,
    /// Pronounced vertical rib-knit wales & cross-loop stitches (cardigan, turtleneck, henley, tees, joggers).
    RibKnit = 2,
    /// Soft brushed wool felt & heather melange slub (overcoat, flannel, skirts, tunic, lab coat, apron).
    WoolFelt = 3,
    /// Matte micro-ripstop weatherproof shell (rain slicker, alpine parka, workshop PPE jacket).
    CoatedTech = 4,
}

impl FabricWeaveKind {
    pub const ALL: [Self; 5] = [
        Self::Twill,
        Self::Herringbone,
        Self::RibKnit,
        Self::WoolFelt,
        Self::CoatedTech,
    ];

    #[inline]
    /// The modular patterns cover about 225 mm per UV unit. A ripstop
    /// tile contains twelve squares, twill has fourteen diagonal ribs.
    /// Keep the weave in fabric space across static and simulated cloth.
    pub(crate) const fn repetitions(self) -> f32 {
        match self {
            Self::Twill => 6.,
            Self::Herringbone => 2.25,
            Self::RibKnit => 3.,
            Self::WoolFelt => 2.25,
            Self::CoatedTech => 3.75,
        }
    }
    #[inline]
    pub const fn as_index(self) -> usize {
        self as usize
    }
}

/// Map a canonical modular wardrobe garment slot (`0..36`) onto its tailored [`FabricWeaveKind`].
#[inline]
pub const fn fabric_weave_for_garment_slot(mesh_idx: usize) -> FabricWeaveKind {
    match mesh_idx {
        // Knit tees, turtleneck, jersey, polo, thermal henley, athletic joggers, chunky cardigan.
        0 | 1 | 4 | 6 | 7 | 9 | 10 | 21 | 29 => FabricWeaveKind::RibKnit,
        // Tailored herringbone suiting, trousers, dress slacks, blazer, tweed sportcoat, waistcoat.
        12 | 19 | 26 | 28 | 35 => FabricWeaveKind::Herringbone,
        // Twill workwear, oxford/poplin shirting, denim, chinos, cargo, shorts, overalls, trench, trucker.
        2 | 3 | 8 | 14 | 15 | 17 | 18 | 20 | 23 | 24 | 27 => FabricWeaveKind::Twill,
        // Coated weatherproof technical outer shells (rain slicker, alpine parka, workshop PPE).
        30 | 31 | 33 => FabricWeaveKind::CoatedTech,
        // Soft wool felt / brushed flannel / draping skirts / linen tunic / wool overcoat / lab coat / apron.
        _ => FabricWeaveKind::WoolFelt,
    }
}

/// Resolution (`px`) of startup-synthesized procedural OpenPBR character texture maps (full mipmaps).
pub const CHARACTER_PROCEDURAL_PBR_RES: u32 = 256;

#[inline]
fn tex_hash_u32(mut v: u32) -> u32 {
    v = v.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    let shift = ((v >> 28) + 4) & 31;
    let word = ((v >> shift) ^ v).wrapping_mul(277_803_737);
    (word >> 22) ^ word
}

#[inline]
fn tex_hash_2d(ix: i32, iy: i32, period_x: i32, period_y: i32, seed: u32) -> f32 {
    let wx = ix.rem_euclid(period_x.max(1)) as u32;
    let wy = iy.rem_euclid(period_y.max(1)) as u32;
    let h = tex_hash_u32(wx ^ tex_hash_u32(wy ^ seed.wrapping_mul(0x9E37_79B9)));
    (h & 0x00ff_ffff) as f32 * (1.0 / 16_777_216.0)
}

fn periodic_value_noise(u: f32, v: f32, freq_x: i32, freq_y: i32, seed: u32) -> f32 {
    let fx = u * freq_x as f32;
    let fy = v * freq_y as f32;
    let x0 = fx.floor() as i32;
    let y0 = fy.floor() as i32;
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;
    let sx = tx * tx * (3.0 - 2.0 * tx);
    let sy = ty * ty * (3.0 - 2.0 * ty);
    let n00 = tex_hash_2d(x0, y0, freq_x, freq_y, seed);
    let n10 = tex_hash_2d(x0 + 1, y0, freq_x, freq_y, seed);
    let n01 = tex_hash_2d(x0, y0 + 1, freq_x, freq_y, seed);
    let n11 = tex_hash_2d(x0 + 1, y0 + 1, freq_x, freq_y, seed);
    let a = n00 + (n10 - n00) * sx;
    let b = n01 + (n11 - n01) * sx;
    a + (b - a) * sy
}

#[derive(Clone, Copy)]
enum MipFilterKind {
    Color,
    ColorPreserveAlpha { cutoff: f32 },
    Normal,
}

fn build_mipmapped_rgba8_image(
    size: u32,
    mip0: Vec<u8>,
    format: TextureFormat,
    v_mode: ImageAddressMode,
    filter: MipFilterKind,
) -> Image {
    let mip_levels = size.ilog2() + 1;
    let mut all_data = Vec::with_capacity((size as usize * size as usize * 4 * 4) / 3 + 16);
    let ref_cov = match filter {
        MipFilterKind::ColorPreserveAlpha { cutoff } => {
            let thr = cutoff * 255.0;
            let count = mip0
                .chunks_exact(4)
                .filter(|px| f32::from(px[3]) >= thr)
                .count();
            count as f32 / (size as f32 * size as f32).max(1.0)
        }
        _ => 1.0,
    };

    all_data.extend_from_slice(&mip0);
    let mut cur_w = size as usize;
    let mut cur_h = size as usize;
    let mut cur_f: Vec<[f32; 4]> = mip0
        .chunks_exact(4)
        .map(|px| {
            [
                f32::from(px[0]),
                f32::from(px[1]),
                f32::from(px[2]),
                f32::from(px[3]),
            ]
        })
        .collect();

    while cur_w > 1 || cur_h > 1 {
        let next_w = (cur_w / 2).max(1);
        let next_h = (cur_h / 2).max(1);
        let mut next_f = vec![[0.0_f32; 4]; next_w * next_h];
        for y in 0..next_h {
            let y0 = (y * 2).min(cur_h - 1);
            let y1 = (y * 2 + 1).min(cur_h - 1);
            for x in 0..next_w {
                let x0 = (x * 2).min(cur_w - 1);
                let x1 = (x * 2 + 1).min(cur_w - 1);
                let p00 = cur_f[y0 * cur_w + x0];
                let p10 = cur_f[y0 * cur_w + x1];
                let p01 = cur_f[y1 * cur_w + x0];
                let p11 = cur_f[y1 * cur_w + x1];
                let mut avg = [
                    0.25 * (p00[0] + p10[0] + p01[0] + p11[0]),
                    0.25 * (p00[1] + p10[1] + p01[1] + p11[1]),
                    0.25 * (p00[2] + p10[2] + p01[2] + p11[2]),
                    0.25 * (p00[3] + p10[3] + p01[3] + p11[3]),
                ];
                if matches!(filter, MipFilterKind::Normal) {
                    let nx = avg[0] / 127.5 - 1.0;
                    let ny = avg[1] / 127.5 - 1.0;
                    let nz = avg[2] / 127.5 - 1.0;
                    let inv = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt().max(1e-5);
                    avg[0] = (nx * inv * 0.5 + 0.5) * 255.0;
                    avg[1] = (ny * inv * 0.5 + 0.5) * 255.0;
                    avg[2] = (nz * inv * 0.5 + 0.5) * 255.0;
                    avg[3] = 255.0;
                }
                next_f[y * next_w + x] = avg;
            }
        }
        if let MipFilterKind::ColorPreserveAlpha { cutoff } = filter
            && next_h >= 4
        {
            let thr = cutoff * 255.0;
            let mut lo = 0.72_f32;
            let mut hi = 2.05_f32;
            for _ in 0..8 {
                let mid = 0.5 * (lo + hi);
                let cov = next_f
                    .iter()
                    .filter(|px| (px[3] * mid).min(255.0) >= thr)
                    .count() as f32
                    / next_f.len().max(1) as f32;
                if cov < ref_cov {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let scale = 0.5 * (lo + hi);
            for px in &mut next_f {
                px[3] = (px[3] * scale).clamp(0.0, 255.0);
            }
        }
        for px in &next_f {
            all_data.push(px[0].clamp(0.0, 255.0).round() as u8);
            all_data.push(px[1].clamp(0.0, 255.0).round() as u8);
            all_data.push(px[2].clamp(0.0, 255.0).round() as u8);
            all_data.push(px[3].clamp(0.0, 255.0).round() as u8);
        }
        cur_w = next_w;
        cur_h = next_h;
        cur_f = next_f;
    }

    let mut img = Image::new_uninit(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        format,
        RenderAssetUsages::default(),
    );
    img.texture_descriptor.mip_level_count = mip_levels;
    img.data = Some(all_data);
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: v_mode,
        anisotropy_clamp: 8,
        ..ImageSamplerDescriptor::linear()
    });
    img
}

fn height_to_opengl_normal_rgba8(
    height: &[f32],
    size: usize,
    strength: f32,
    wrap_y: bool,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(size * size * 4);
    let sample = |x: isize, y: isize| -> f32 {
        let sx = x.rem_euclid(size as isize) as usize;
        let sy = if wrap_y {
            y.rem_euclid(size as isize) as usize
        } else {
            y.clamp(0, (size as isize) - 1) as usize
        };
        height[sy * size + sx]
    };
    for y in 0..size {
        let yi = y as isize;
        for x in 0..size {
            let xi = x as isize;
            // 3x3 Sobel kernel gives crisp, aliasing-resistant OpenGL (+G = up) normals.
            let dx = ((sample(xi + 1, yi - 1) + 2.0 * sample(xi + 1, yi) + sample(xi + 1, yi + 1))
                - (sample(xi - 1, yi - 1) + 2.0 * sample(xi - 1, yi) + sample(xi - 1, yi + 1)))
                * (0.125 * strength);
            let dy = ((sample(xi - 1, yi + 1) + 2.0 * sample(xi, yi + 1) + sample(xi + 1, yi + 1))
                - (sample(xi - 1, yi - 1) + 2.0 * sample(xi, yi - 1) + sample(xi + 1, yi - 1)))
                * (0.125 * strength);
            let nx = -dx;
            let ny = dy;
            let nz = 1.0_f32;
            let inv = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
            out.push(((nx * inv * 0.5 + 0.5) * 255.0).clamp(0.0, 255.0).round() as u8);
            out.push(((ny * inv * 0.5 + 0.5) * 255.0).clamp(0.0, 255.0).round() as u8);
            out.push(((nz * inv * 0.5 + 0.5) * 255.0).clamp(0.0, 255.0).round() as u8);
            out.push(255);
        }
    }
    out
}

/// Synthesize a playable-distance multi-scale OpenPBR woven textile triplet
/// `(diffuse_srgb, normal_opengl, arm_linear)` with full mipmap chains so garments carry
/// readable diagonal twill, chevron herringbone, rib-knit wales, wool melange, or micro-ripstop
/// relief & tonal weave variance at 3–12 m camera distance.
pub fn generate_woven_fabric_pbr_images(
    weave: FabricWeaveKind,
    size: u32,
) -> (Image, Image, Image) {
    let size = size.max(16);
    let n = size as usize;
    let inv_n = 1.0 / n as f32;
    let mut height = vec![0.5_f32; n * n];
    let mut diff0 = Vec::with_capacity(n * n * 4);
    let mut arm0 = Vec::with_capacity(n * n * 4);
    let seed = 0x517C_C1B7_u32.wrapping_add((weave.as_index() as u32) * 7919);

    for y in 0..n {
        let v = y as f32 * inv_n;
        for x in 0..n {
            let u = x as f32 * inv_n;
            // Macro slub & organic dye/yarn mottling (readable even at 8–12 m playable distance).
            let macro_var = periodic_value_noise(u, v, 4, 4, seed ^ 0x11);
            let slub_x = periodic_value_noise(u, v, 8, 28, seed ^ 0x22);
            let slub_y = periodic_value_noise(u, v, 28, 8, seed ^ 0x33);
            let fine = periodic_value_noise(u, v, 32, 32, seed ^ 0x44);

            let (h, ao, rough, warmth, bump_tonal) = match weave {
                FabricWeaveKind::Twill => {
                    // Crisp 2/2 diagonal twill wales at playable meso scale + fine yarn crossover.
                    let diag_meso = ((u * 14.0 + v * 14.0) * TAU).sin();
                    let diag_fine = ((u * 42.0 + v * 42.0) * TAU).sin();
                    let cross = ((u * 42.0 - v * 42.0) * TAU).cos();
                    let warp_weft = 0.5 + 0.5 * (0.58 * diag_meso + 0.28 * diag_fine * cross);
                    let h_val =
                        (0.64 * warp_weft + 0.20 * slub_x + 0.16 * macro_var).clamp(0.0, 1.0);
                    let ao_val = (0.68 + 0.30 * h_val).clamp(0.62, 0.99);
                    let rough_val =
                        (0.88 - 0.14 * warp_weft + 0.04 * (fine - 0.5)).clamp(0.70, 0.94);
                    let warm = 0.022 * diag_meso; // Subtle warp/weft two-tone yarn contrast
                    let tonal = 0.78 + 0.20 * h_val + 0.05 * (macro_var - 0.5);
                    (h_val, ao_val, rough_val, warm, tonal)
                }
                FabricWeaveKind::Herringbone => {
                    // Alternating chevron columns (6 paired columns across tile -> crisp at 4–10 m).
                    let col_phase = (u * 6.0).fract();
                    let dir = if col_phase < 0.5 { 1.0_f32 } else { -1.0 };
                    let seam_notch = ((col_phase - 0.5).abs() * 2.0)
                        .min((col_phase * 2.0).min((1.0 - col_phase) * 2.0));
                    let chevron_rib = ((u * 24.0 * dir + v * 18.0) * TAU).sin();
                    let fine_yarn = ((u * 48.0 - v * 48.0 * dir) * TAU).cos();
                    let pat = 0.5 + 0.5 * (0.68 * chevron_rib + 0.20 * fine_yarn);
                    let seam_dip = (seam_notch * 6.0).clamp(0.0, 1.0);
                    let h_val =
                        (0.68 * pat * (0.78 + 0.22 * seam_dip) + 0.18 * slub_y + 0.14 * macro_var)
                            .clamp(0.0, 1.0);
                    let ao_val = (0.64 + 0.34 * h_val).clamp(0.58, 0.99);
                    let rough_val = (0.91 - 0.13 * pat + 0.04 * (fine - 0.5)).clamp(0.74, 0.96);
                    let warm = 0.026 * dir * chevron_rib;
                    let tonal = 0.76 + 0.22 * h_val + 0.04 * dir * 0.5 + 0.04 * (macro_var - 0.5);
                    (h_val, ao_val, rough_val, warm, tonal)
                }
                FabricWeaveKind::RibKnit => {
                    // Pronounced vertical knit wales + interlocking horizontal stitch loops.
                    let wale = (u * 16.0 * TAU).cos();
                    let wale_peak = (0.5 + 0.5 * wale).powf(0.85);
                    let loop_v = ((v * 28.0 + 0.35 * (u * 16.0 * TAU).sin()) * TAU).sin();
                    let stitch = 0.5 + 0.5 * loop_v;
                    let h_val = (0.62 * wale_peak + 0.22 * stitch * wale_peak + 0.16 * macro_var)
                        .clamp(0.0, 1.0);
                    let ao_val =
                        (0.58 + 0.40 * wale_peak * (0.78 + 0.22 * stitch)).clamp(0.52, 0.99);
                    let rough_val =
                        (0.95 - 0.12 * wale_peak + 0.03 * (fine - 0.5)).clamp(0.78, 0.98);
                    let warm = 0.015 * (macro_var - 0.5);
                    let tonal = 0.74 + 0.24 * h_val + 0.05 * (slub_y - 0.5);
                    (h_val, ao_val, rough_val, warm, tonal)
                }
                FabricWeaveKind::WoolFelt => {
                    // Brushed melange wool nap with subtle woven under-grid & organic heather flecks.
                    let heather = periodic_value_noise(u, v, 14, 14, seed ^ 0x55);
                    let nap = 0.55 * slub_y + 0.45 * slub_x;
                    let under = 0.5 + 0.25 * (u * 24.0 * TAU).sin() + 0.25 * (v * 24.0 * TAU).cos();
                    let h_val = (0.38 * nap + 0.32 * heather + 0.16 * under + 0.14 * macro_var)
                        .clamp(0.0, 1.0);
                    let ao_val = (0.68 + 0.30 * h_val).clamp(0.64, 0.99);
                    let rough_val = (0.94 - 0.10 * h_val + 0.04 * (fine - 0.5)).clamp(0.80, 0.98);
                    let warm = 0.024 * (heather - 0.5);
                    let tonal = 0.76 + 0.22 * h_val + 0.06 * (heather - 0.5);
                    (h_val, ao_val, rough_val, warm, tonal)
                }
                FabricWeaveKind::CoatedTech => {
                    // Matte weatherproof micro-ripstop grid with subtle tension sheen variation.
                    let gx = (u * 12.0).fract();
                    let gy = (v * 12.0).fract();
                    let rib_x = if !(0.14..=0.86).contains(&gx) {
                        1.0_f32
                    } else {
                        0.0
                    };
                    let rib_y = if !(0.14..=0.86).contains(&gy) {
                        1.0_f32
                    } else {
                        0.0
                    };
                    let grid = (rib_x + rib_y).min(1.0);
                    let micro_w = 0.5 + 0.5 * (u * 48.0 * TAU).sin() * (v * 48.0 * TAU).cos();
                    let h_val = (0.48 * grid + 0.26 * micro_w + 0.26 * macro_var).clamp(0.0, 1.0);
                    let ao_val = (0.78 + 0.20 * (1.0 - 0.35 * grid) * (0.85 + 0.15 * macro_var))
                        .clamp(0.72, 0.99);
                    let rough_val =
                        (0.78 - 0.08 * grid + 0.05 * (macro_var - 0.5)).clamp(0.68, 0.86);
                    let warm = 0.008 * (macro_var - 0.5);
                    let tonal = 0.82 + 0.14 * h_val;
                    (h_val, ao_val, rough_val, warm, tonal)
                }
            };

            height[y * n + x] = h;
            let r = (bump_tonal + warmth).clamp(0.62, 0.99);
            let g = bump_tonal.clamp(0.62, 0.99);
            let b = (bump_tonal - warmth * 0.85).clamp(0.62, 0.99);
            diff0.push((r * 255.0).round() as u8);
            diff0.push((g * 255.0).round() as u8);
            diff0.push((b * 255.0).round() as u8);
            diff0.push(255);

            arm0.push((ao * 255.0).round() as u8);
            arm0.push((rough * 255.0).round() as u8);
            arm0.push(0); // strictly dielectric textile
            arm0.push(255);
        }
    }

    let bump_strength = match weave {
        FabricWeaveKind::RibKnit => 3.2,
        FabricWeaveKind::Herringbone => 2.9,
        FabricWeaveKind::Twill => 2.6,
        FabricWeaveKind::WoolFelt => 2.4,
        FabricWeaveKind::CoatedTech => 2.1,
    };
    let nrm0 = height_to_opengl_normal_rgba8(&height, n, bump_strength, true);

    (
        build_mipmapped_rgba8_image(
            size,
            diff0,
            TextureFormat::Rgba8UnormSrgb,
            ImageAddressMode::Repeat,
            MipFilterKind::Color,
        ),
        build_mipmapped_rgba8_image(
            size,
            nrm0,
            TextureFormat::Rgba8Unorm,
            ImageAddressMode::Repeat,
            MipFilterKind::Normal,
        ),
        build_mipmapped_rgba8_image(
            size,
            arm0,
            TextureFormat::Rgba8Unorm,
            ImageAddressMode::Repeat,
            MipFilterKind::Color,
        ),
    )
}

/// Synthesize a layered anisotropic hair-strand PBR texture set
/// `(diffuse_rgba_cutout, normal_opengl, arm_linear, khr_anisotropy_linear)`:
/// - `v = 0`: dense root scalp darkening (solid alpha `>= 0.92` so crowns/partings never leak)
/// - `v = 0.2..0.75`: layered cylindrical locks with tonal strand breakup & specular highlight band
/// - `v = 0.72..1.0`: organic multi-lock wispy tips cleanly cut by `HAIR_ALPHA_MASK_CUTOFF = 0.52`
/// - KHR anisotropy map encoding lock-wobbled horizontal tangent vector (`perpendicular to strands`)
///   so specular highlights stretch naturally across the crown and break up into individual locks!
pub fn generate_anisotropic_hair_pbr_images(size: u32) -> (Image, Image, Image, Image) {
    let size = size.max(16);
    let n = size as usize;
    let inv_n = 1.0 / n as f32;
    let mut height = vec![0.5_f32; n * n];
    let mut diff0 = Vec::with_capacity(n * n * 4);
    let mut arm0 = Vec::with_capacity(n * n * 4);
    let mut aniso0 = Vec::with_capacity(n * n * 4);

    for y in 0..n {
        let v = y as f32 * inv_n;
        for x in 0..n {
            // One continuous grain around the head. On this narrow strip
            // of the atlas a texel spans much more skin than on a loose lock.
            // Give it its own frequencies and a shallower relief, otherwise
            // the crown picks up a regular comb of bright and dark flutes.
            let scalp = v < 0.10;
            let u = x as f32 * inv_n;
            let sweep = periodic_value_noise(u, v, 5, 2, 0xA11C_0004) - 0.5;
            let sway = if scalp {
                (v - 0.041) * (0.18 + 0.32 * sweep)
            } else {
                0.024 * (v * TAU * 1.25 + sweep * 2.).sin()
            };
            let uw = (u + sway).rem_euclid(1.);
            let (clumps, fibres, hairs) = if scalp { (31, 93, 157) } else { (9, 35, 92) };
            let macro_lock = periodic_value_noise(uw, v, clumps, 3, 0xA11C_0000);
            let meso_strand = periodic_value_noise(uw, v, fibres, 4, 0xA11C_0001);
            let fine_strand = periodic_value_noise(uw, v, hairs, 7, 0xA11C_0002);
            let lock_tone = periodic_value_noise(uw, v, 14, 2, 0xA11C_0003);
            let h_val = 0.24 * macro_lock + 0.43 * meso_strand + 0.33 * fine_strand;
            let relief = if scalp { 0.43 } else { 1. };
            height[y * n + x] = 0.5 + (h_val - 0.5) * relief;

            // Close the colour gap where locks emerge from the cropped base.
            let root_depth = 0.83 + 0.17 * (v / 0.40).clamp(0., 1.);
            let tip_lift = 1.0 + 0.03 * ((v - 0.68) / 0.32).clamp(0., 1.);
            let strand_shade = (0.63 + 0.37 * h_val) * (0.89 + 0.22 * lock_tone);
            let lum = (strand_shade * root_depth * tip_lift).clamp(0.36, 0.99);
            let warm_shift = (lock_tone - 0.5) * 0.045;

            // Taper fine fibres separately within each lock. Keep the
            // root opaque and make the last texel transparent.
            let tip_cut = (0.635
                + 0.082 * (uw * 7.0 * TAU + 0.5).sin()
                + 0.15 * meso_strand
                + 0.18 * fine_strand)
                .min(0.979);
            let root_solid = ((0.165 - v) / 0.065).clamp(0., 1.);
            let mid_strand_alpha = ((h_val - 0.11) / 0.22).clamp(0., 1.);
            let tip_fade = ((tip_cut - v) / 0.095).clamp(0., 1.);
            // A strand can be opaque at its own centre without drawing
            // a hard rectangular edge along the sides of a card.
            let margin = (0.032 + 0.17 * v * v) + (lock_tone - 0.5) * 0.055;
            let edge = 0.5 - (u + sway * 0.62 - 0.5).abs();
            let taper = ((edge - margin) / 0.045 + 0.5).clamp(0., 1.);
            let alpha = root_solid.max(mid_strand_alpha * tip_fade * taper);

            diff0.push(((lum + warm_shift).clamp(0.30, 0.99) * 255.0).round() as u8);
            diff0.push((lum.clamp(0.30, 0.99) * 255.0).round() as u8);
            diff0.push(((lum - warm_shift * 0.8).clamp(0.28, 0.99) * 255.0).round() as u8);
            diff0.push((alpha * 255.0).round() as u8);

            let ao = ((0.64 + 0.35 * h_val) * (0.83 + 0.17 * (v / 0.22).clamp(0., 1.)))
                .clamp(0.50, 0.99);
            let rough = 0.63 - 0.10 * (0.6 * fine_strand + 0.4 * macro_lock) + 0.07 * root_solid;
            arm0.push((ao * 255.0).round() as u8);
            arm0.push((rough * 255.0).round() as u8);
            arm0.push(0); // dielectric keratin
            arm0.push(255);

            // KHR_materials_anisotropy texture: R/G = tangent dir in [-1, 1] perpendicular to
            // strands (+X with subtle lock-wave deflection), B = strength modulated on lock crests.
            let angle = 0.20 * (v * TAU * 1.25 + sweep * 2.).cos() + (lock_tone - 0.5) * 0.16;
            let ax = angle.cos();
            let ay = angle.sin();
            let astr = (0.58 + 0.42 * h_val).clamp(0.45, 1.0);
            aniso0.push(((ax * 0.5 + 0.5) * 255.0).clamp(0.0, 255.0).round() as u8);
            aniso0.push(((ay * 0.5 + 0.5) * 255.0).clamp(0.0, 255.0).round() as u8);
            aniso0.push((astr * 255.0).clamp(0.0, 255.0).round() as u8);
            aniso0.push(255);
        }
    }

    let nrm0 = height_to_opengl_normal_rgba8(&height, n, 2.85, false);

    (
        build_mipmapped_rgba8_image(
            size,
            diff0,
            TextureFormat::Rgba8UnormSrgb,
            ImageAddressMode::ClampToEdge,
            MipFilterKind::ColorPreserveAlpha {
                cutoff: crate::character_cast::HAIR_ALPHA_MASK_CUTOFF,
            },
        ),
        build_mipmapped_rgba8_image(
            size,
            nrm0,
            TextureFormat::Rgba8Unorm,
            ImageAddressMode::ClampToEdge,
            MipFilterKind::Normal,
        ),
        build_mipmapped_rgba8_image(
            size,
            arm0,
            TextureFormat::Rgba8Unorm,
            ImageAddressMode::ClampToEdge,
            MipFilterKind::Color,
        ),
        build_mipmapped_rgba8_image(
            size,
            aniso0,
            TextureFormat::Rgba8Unorm,
            ImageAddressMode::ClampToEdge,
            MipFilterKind::Color,
        ),
    )
}

/// Synthesize a fine pebbled semi-gloss footwear/belt leather PBR triplet (`diffuse`, `normal`, `arm`)
/// retaining crisp specular contrast (`roughness 0.30..0.48`) against matte woven garments.
pub fn generate_leather_pbr_images(size: u32) -> (Image, Image, Image) {
    let size = size.max(16);
    let n = size as usize;
    let inv_n = 1.0 / n as f32;
    let mut height = vec![0.5_f32; n * n];
    let mut diff0 = Vec::with_capacity(n * n * 4);
    let mut arm0 = Vec::with_capacity(n * n * 4);

    for y in 0..n {
        let v = y as f32 * inv_n;
        for x in 0..n {
            let u = x as f32 * inv_n;
            let pebble = periodic_value_noise(u, v, 36, 36, 0xB007_0001);
            let grain = periodic_value_noise(u, v, 16, 16, 0xB007_0002);
            let crease = periodic_value_noise(u, v, 4, 14, 0xB007_0003);
            let h_val = (0.54 * pebble + 0.28 * grain + 0.18 * crease).clamp(0.0, 1.0);
            height[y * n + x] = h_val;

            let tone = (0.80 + 0.18 * h_val).clamp(0.74, 0.99);
            diff0.push((tone * 255.0).round() as u8);
            diff0.push(((tone * 0.992) * 255.0).round() as u8);
            diff0.push(((tone * 0.982) * 255.0).round() as u8);
            diff0.push(255);

            let ao = (0.74 + 0.24 * h_val).clamp(0.68, 0.99);
            let rough = (0.46 - 0.15 * pebble + 0.05 * (1.0 - crease)).clamp(0.28, 0.52);
            arm0.push((ao * 255.0).round() as u8);
            arm0.push((rough * 255.0).round() as u8);
            arm0.push(0);
            arm0.push(255);
        }
    }

    let nrm0 = height_to_opengl_normal_rgba8(&height, n, 4.6, true);
    (
        build_mipmapped_rgba8_image(
            size,
            diff0,
            TextureFormat::Rgba8UnormSrgb,
            ImageAddressMode::Repeat,
            MipFilterKind::Color,
        ),
        build_mipmapped_rgba8_image(
            size,
            nrm0,
            TextureFormat::Rgba8Unorm,
            ImageAddressMode::Repeat,
            MipFilterKind::Normal,
        ),
        build_mipmapped_rgba8_image(
            size,
            arm0,
            TextureFormat::Rgba8Unorm,
            ImageAddressMode::Repeat,
            MipFilterKind::Color,
        ),
    )
}

/// Measure tangent-space normal-map `(std_x, std_y)` across mip-0 of an `Rgba8Unorm` normal image
/// (in `[-1, 1]` normal component units) for unit-testing non-flat micro-relief.
pub fn measure_normal_map_xy_std(image: &Image) -> (f32, f32) {
    let w = image.texture_descriptor.size.width as usize;
    let h = image.texture_descriptor.size.height as usize;
    let Some(data) = image.data.as_deref() else {
        return (0.0, 0.0);
    };
    let count = (w * h).min(data.len() / 4);
    if count == 0 {
        return (0.0, 0.0);
    }
    let mut sum_x = 0.0_f64;
    let mut sum_y = 0.0_f64;
    let mut sq_x = 0.0_f64;
    let mut sq_y = 0.0_f64;
    for px in data[..count * 4].chunks_exact(4) {
        let nx = f64::from(px[0]) / 127.5 - 1.0;
        let ny = f64::from(px[1]) / 127.5 - 1.0;
        sum_x += nx;
        sum_y += ny;
        sq_x += nx * nx;
        sq_y += ny * ny;
    }
    let inv = 1.0 / count as f64;
    let var_x = (sq_x * inv - (sum_x * inv).powi(2)).max(0.0);
    let var_y = (sq_y * inv - (sum_y * inv).powi(2)).max(0.0);
    (var_x.sqrt() as f32, var_y.sqrt() as f32)
}

fn add_pbr_triplet(
    images: &mut Assets<Image>,
    (diffuse, normal, arm): (Image, Image, Image),
) -> CharacterPbrTextures {
    CharacterPbrTextures {
        diffuse: images.add(diffuse),
        normal: images.add(normal),
        arm: images.add(arm),
    }
}

/// Single canonical character asset registry preloading all sculpted CC0 v3 body LODs,
/// `LOD0` (`72j`) & `LOD1`/`LOD2` (`38j`) modular wardrobes, 5 KTX2 PBR texture triplets,
/// playable-distance OpenPBR weave & anisotropic hair maps, VAT/impostor crowd handles, and
/// held-prop assets from `character_manifest.json`.
#[derive(Resource)]
pub struct CharacterAssetRegistry {
    pub manifest: CharacterManifest,
    pub lod0_scene: Handle<WorldAsset>,
    pub lod0_graph: Handle<AnimationGraph>,
    pub lod0_idle_node: AnimationNodeIndex,
    pub lod1_scene: Handle<WorldAsset>,
    pub lod1_graph: Handle<AnimationGraph>,
    pub lod1_idle_node: AnimationNodeIndex,
    pub lod2_scene: Handle<WorldAsset>,
    pub lod2_graph: Handle<AnimationGraph>,
    pub lod2_idle_node: AnimationNodeIndex,
    pub wardrobe_lod0_meshes: Vec<Handle<Mesh>>,
    pub wardrobe_lod1_meshes: Vec<Handle<Mesh>>,
    pub skin_tex: CharacterPbrTextures,
    pub eye_tex: CharacterPbrTextures,
    pub hair_tex: CharacterPbrTextures,
    pub(crate) coils: Option<Coils>,
    pub(crate) panels: Option<Panels>,
    pub hair_anisotropy_tex: Option<Handle<Image>>,
    pub fabric_tex: CharacterPbrTextures,
    pub fabric_weaves: [CharacterPbrTextures; 5],
    pub footwear_tex: CharacterPbrTextures,
    pub vat: CharacterVatAssets,
    pub props: HeldPropAssets,
}

impl CharacterAssetRegistry {
    /// Load all canonical CC0 v3 assets strictly from [`CharacterManifest::load_or_fallback`].
    pub fn load(
        server: &AssetServer,
        graphs: &mut Assets<AnimationGraph>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Self {
        let manifest = CharacterManifest::load_or_fallback();
        Self::load_with_manifest_and_images(manifest, server, graphs, meshes, materials, None)
    }

    /// Load all canonical CC0 v3 assets and synthesize playable-distance OpenPBR weave,
    /// anisotropic hair, and pebbled leather maps directly into `images`.
    pub fn load_with_images(
        server: &AssetServer,
        graphs: &mut Assets<AnimationGraph>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        images: Option<&mut Assets<Image>>,
    ) -> Self {
        let manifest = CharacterManifest::load_or_fallback();
        Self::load_with_manifest_and_images(manifest, server, graphs, meshes, materials, images)
    }

    /// Load all canonical CC0 v3 assets from an explicit parsed [`CharacterManifest`].
    pub fn load_with_manifest(
        manifest: CharacterManifest,
        server: &AssetServer,
        graphs: &mut Assets<AnimationGraph>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Self {
        Self::load_with_manifest_and_images(manifest, server, graphs, meshes, materials, None)
    }

    /// Load all canonical CC0 v3 assets from `manifest`, synthesizing multi-weave OpenPBR garment
    /// maps and layered anisotropic hair-strand maps when `images` is available.
    pub fn load_with_manifest_and_images(
        manifest: CharacterManifest,
        server: &AssetServer,
        graphs: &mut Assets<AnimationGraph>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        mut images: Option<&mut Assets<Image>>,
    ) -> Self {
        let load_body = |asset_path: &str, graphs: &mut Assets<AnimationGraph>| {
            let scene = server.load(GltfAssetLabel::Scene(0).from_asset(asset_path.to_string()));
            let clip: Handle<AnimationClip> =
                server.load(GltfAssetLabel::Animation(0).from_asset(asset_path.to_string()));
            let (graph, idle_node) = AnimationGraph::from_clip(clip);
            (scene, graphs.add(graph), idle_node)
        };
        let (lod0_scene, lod0_graph, lod0_idle_node) =
            load_body(&manifest.bodies.lod0.asset_path, graphs);
        let (lod1_scene, lod1_graph, lod1_idle_node) =
            load_body(&manifest.bodies.lod1.asset_path, graphs);
        let (lod2_scene, lod2_graph, lod2_idle_node) =
            load_body(&manifest.bodies.lod2.asset_path, graphs);

        let slot_count = manifest.wardrobe.slot_count;
        let load_wardrobe = |asset_path: &str| {
            let mut out = Vec::with_capacity(slot_count);
            for mesh_idx in 0..slot_count {
                out.push(
                    server.load(
                        GltfAssetLabel::Primitive {
                            mesh: mesh_idx,
                            primitive: 0,
                        }
                        .from_asset(asset_path.to_string()),
                    ),
                );
            }
            out
        };
        let wardrobe_lod0_meshes = load_wardrobe(&manifest.wardrobe.lod0.asset_path);
        let wardrobe_lod1_meshes = load_wardrobe(&manifest.wardrobe.lod1.asset_path);

        // Preserve UV-unwrapped curated painted facial skin & corneal iris KTX2 triplets verbatim.
        let skin_tex = load_pbr_triplet(server, &manifest.textures.char_skin);
        let eye_tex = load_pbr_triplet(server, &manifest.textures.char_eye);
        let coils = images
            .as_deref_mut()
            .and_then(|imgs| Coils::load(&manifest, imgs));
        let panels = images.as_deref_mut().map(Panels::load);
        let (hair_tex, hair_anisotropy_tex, fabric_weaves, fabric_tex, footwear_tex) =
            if let Some(imgs) = images {
                let (h_diff, h_nrm, h_arm, h_aniso) =
                    generate_anisotropic_hair_pbr_images(CHARACTER_PROCEDURAL_PBR_RES);
                let hair_tex = add_pbr_triplet(imgs, (h_diff, h_nrm, h_arm));
                let hair_anisotropy_tex = Some(imgs.add(h_aniso));
                let weaves = FabricWeaveKind::ALL.map(|kind| {
                    add_pbr_triplet(
                        imgs,
                        generate_woven_fabric_pbr_images(kind, CHARACTER_PROCEDURAL_PBR_RES),
                    )
                });
                let default_fabric = weaves[FabricWeaveKind::Twill.as_index()].clone();
                let footwear_tex = add_pbr_triplet(
                    imgs,
                    generate_leather_pbr_images(CHARACTER_PROCEDURAL_PBR_RES),
                );
                (
                    hair_tex,
                    hair_anisotropy_tex,
                    weaves,
                    default_fabric,
                    footwear_tex,
                )
            } else {
                let hair_tex = load_pbr_triplet(server, &manifest.textures.hair_strands);
                let fabric_tex = load_pbr_triplet(server, &manifest.textures.wardrobe_fabrics);
                let weaves = std::array::from_fn(|_| fabric_tex.clone());
                let footwear_tex = load_pbr_triplet(server, &manifest.textures.footwear_leather);
                (hair_tex, None, weaves, fabric_tex, footwear_tex)
            };
        let vat = load_vat_assets(server, &manifest.vat);
        let props = HeldPropAssets::load(
            server,
            meshes,
            materials,
            &footwear_tex,
            &manifest.props.woven_market_tote.asset_path,
        );

        Self {
            manifest,
            lod0_scene,
            lod0_graph,
            lod0_idle_node,
            lod1_scene,
            lod1_graph,
            lod1_idle_node,
            lod2_scene,
            lod2_graph,
            lod2_idle_node,
            wardrobe_lod0_meshes,
            wardrobe_lod1_meshes,
            skin_tex,
            eye_tex,
            hair_tex,
            coils,
            panels,
            hair_anisotropy_tex,
            fabric_tex,
            fabric_weaves,
            footwear_tex,
            vat,
            props,
        }
    }

    /// Resolve the woven OpenPBR texture triplet matching `weave`.
    pub fn fabric_tex_for_weave(&self, weave: FabricWeaveKind) -> &CharacterPbrTextures {
        &self.fabric_weaves[weave.as_index()]
    }

    /// Resolve the canonical body scene handle (`lod0`/`lod1`/`lod2`).
    pub fn body_scene(&self, lod: Cc0BodyLod) -> Handle<WorldAsset> {
        match lod {
            Cc0BodyLod::Lod0 => self.lod0_scene.clone(),
            Cc0BodyLod::Lod1 => self.lod1_scene.clone(),
            Cc0BodyLod::Lod2 => self.lod2_scene.clone(),
        }
    }

    /// Resolve the canonical body idle `AnimationGraph` handle and node index.
    pub fn body_idle_graph(
        &self,
        lod: Cc0BodyLod,
    ) -> (&Handle<AnimationGraph>, AnimationNodeIndex) {
        match lod {
            Cc0BodyLod::Lod0 => (&self.lod0_graph, self.lod0_idle_node),
            Cc0BodyLod::Lod1 => (&self.lod1_graph, self.lod1_idle_node),
            Cc0BodyLod::Lod2 => (&self.lod2_graph, self.lod2_idle_node),
        }
    }

    /// Resolve the modular wardrobe primitive handles matching `lod`:
    /// - `Cc0BodyLod::Lod0` -> `modular_wardrobe_v3_sculpt.glb` (`72j`)
    /// - `Cc0BodyLod::Lod1 | Cc0BodyLod::Lod2` -> `modular_wardrobe_v3_lod1.glb` (`38j`, ~65% fewer tris)
    pub fn resolve_wardrobe_lod_handles(&self, lod: Cc0BodyLod) -> &[Handle<Mesh>] {
        match lod {
            Cc0BodyLod::Lod0 => &self.wardrobe_lod0_meshes,
            Cc0BodyLod::Lod1 | Cc0BodyLod::Lod2 => &self.wardrobe_lod1_meshes,
        }
    }

    /// Returns every active asset path registered in the active manifest.
    pub fn all_active_asset_paths(&self) -> Vec<&str> {
        self.manifest.all_active_asset_paths()
    }
}

/// Free-function helper resolving `LOD0` (`72j`) vs `LOD1`/`LOD2` (`38j`) modular wardrobe handles
/// directly from [`CharacterAssetRegistry`].
pub fn resolve_wardrobe_lod_handles(
    registry: &CharacterAssetRegistry,
    lod: Cc0BodyLod,
) -> &[Handle<Mesh>] {
    registry.resolve_wardrobe_lod_handles(lod)
}

fn init_character_asset_registry(
    mut commands: Commands,
    existing: Option<Res<CharacterAssetRegistry>>,
    server: Option<Res<AssetServer>>,
    graphs: Option<ResMut<Assets<AnimationGraph>>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut images: Option<ResMut<Assets<Image>>>,
) {
    if existing.is_some() {
        return;
    }
    let (Some(server), Some(mut graphs), Some(mut meshes), Some(mut materials)) =
        (server, graphs, meshes, materials)
    else {
        return;
    };
    let registry = CharacterAssetRegistry::load_with_images(
        &server,
        &mut graphs,
        &mut meshes,
        &mut materials,
        images.as_deref_mut(),
    );
    commands.insert_resource(registry);
}

/// Canonical registry plugin initializing [`CharacterAssetRegistry`] in `Startup` with ZERO
/// `Update` systems (`0` schedule ambiguities in `headless_plugins`).
#[derive(Default, Clone, Copy, Debug)]
pub struct CharacterRegistryPlugin;

impl Plugin for CharacterRegistryPlugin {
    fn build(&self, app: &mut App) {
        app.allow_ambiguous_component::<crate::character_cast::SimCastActor>()
            .add_systems(
                Startup,
                init_character_asset_registry.in_set(CharacterRegistryStartupSet),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::AssetPlugin;

    #[test]
    fn canonical_fallback_manifest_validates_with_zero_legacy_hm08_paths() {
        let manifest = CharacterManifest::canonical_fallback();
        assert!(manifest.validate().is_ok());
        assert_eq!(manifest.schema_version, 1);
        assert!((manifest.vram_budget_mib - 58.0).abs() < 1e-4);
        assert_eq!(manifest.bodies.lod0.asset_path, CC0_LOD0_ASSET_PATH);
        assert_eq!(manifest.bodies.lod1.asset_path, CC0_LOD1_ASSET_PATH);
        assert_eq!(manifest.bodies.lod2.asset_path, CC0_LOD2_ASSET_PATH);
        assert_eq!(
            manifest.wardrobe.lod0.asset_path,
            MODULAR_WARDROBE_LOD0_ASSET_PATH
        );
        assert_eq!(
            manifest.wardrobe.lod1.asset_path,
            MODULAR_WARDROBE_LOD1_ASSET_PATH
        );
        assert_eq!(manifest.wardrobe.slot_count, 100);
        assert_eq!(manifest.wardrobe.slots.len(), manifest.wardrobe.slot_count);
        assert!(manifest.wardrobe.slots.iter().any(|s| s.coiled));
        assert_eq!(
            manifest.vat.manifest_asset_path,
            CC0_VAT_MANIFEST_ASSET_PATH
        );
        let mut overlap = manifest.clone();
        overlap.textures.char_eye.iris_regions_uv = Some([[0.5, 0.5, 0.1]; 2]);
        assert!(overlap.validate().is_err());
        let mut malformed = manifest.clone();
        malformed.wardrobe.slots[0].coiled = true;
        assert!(malformed.validate().is_err());
        malformed.wardrobe.slots[0].coiled = false;
        malformed.wardrobe.slots[0].index = 1;
        assert!(malformed.validate().is_err());
        assert_eq!(
            manifest.wardrobe.color0_convention,
            CANONICAL_COLOR0_CONVENTION
        );
        assert_eq!(manifest.vat.mesh_asset_path, CC0_VAT_MESH_ASSET_PATH);
        assert_eq!(manifest.vat.pos_asset_path, CC0_VAT_POS_ASSET_PATH);
        assert_eq!(manifest.vat.nrm_asset_path, CC0_VAT_NRM_ASSET_PATH);
        assert_eq!(
            manifest.vat.billboard_asset_path,
            CC0_BILLBOARD_IMPOSTOR_ASSET_PATH
        );
        assert_eq!(
            manifest.props.woven_market_tote.asset_path,
            PROP_WOVEN_MARKET_TOTE_ASSET_PATH
        );

        let paths = manifest.all_active_asset_paths();
        assert_eq!(paths.len(), 26);
        for path in paths {
            for forbidden in FORBIDDEN_LEGACY_CHARACTER_PATTERNS {
                assert!(
                    !path.contains(forbidden),
                    "active path '{path}' must not reference legacy '{forbidden}'"
                );
            }
        }
    }

    #[test]
    fn manifest_json_parser_accepts_canonical_schema_and_rejects_legacy_paths() {
        let sample = r#"{
            "schema_version": 1,
            "vram_budget_mib": 58.0,
            "asset_root": "kits/characters",
            "bodies": {
                "lod0": { "asset_path": "kits/characters/cc0_human_v3_sculpt_lod0.glb", "joint_count": 72, "mesh_count": 2, "morph_count": 42 },
                "lod1": { "asset_path": "kits/characters/cc0_human_v3_sculpt_lod1.glb", "joint_count": 38, "mesh_count": 2, "morph_count": 6 },
                "lod2": { "asset_path": "kits/characters/cc0_human_v3_sculpt_lod2.glb", "joint_count": 38, "mesh_count": 2, "morph_count": 0 }
            },
            "wardrobe": {
                "slot_count": 100,
                "color0_convention": "pin_weight_r1_pinned",
                "ogc_cloth_slots": [13, 16, 22, 24, 25, 30, 32, 34],
                "lod0": { "asset_path": "kits/characters/modular_wardrobe_v3_sculpt.glb", "joint_count": 72, "mesh_count": 100 },
                "lod1": { "asset_path": "kits/characters/modular_wardrobe_v3_lod1.glb", "joint_count": 38, "mesh_count": 100 }
            },
            "textures": {
                "char_skin": {
                    "resolution": 1024, "alpha_cutout": false,
                    "diffuse": { "asset_path": "kits/characters/textures/char_skin-Diffuse.ktx2" },
                    "arm": { "asset_path": "kits/characters/textures/char_skin-arm.ktx2" },
                    "normal": { "asset_path": "kits/characters/textures/char_skin-nor_gl.ktx2" }
                },
                "char_eye": {
                    "resolution": 512, "alpha_cutout": false,
                    "diffuse": { "asset_path": "kits/characters/textures/char_eye-Diffuse.ktx2" },
                    "arm": { "asset_path": "kits/characters/textures/char_eye-arm.ktx2" },
                    "normal": { "asset_path": "kits/characters/textures/char_eye-nor_gl.ktx2" }
                },
                "hair_strands": {
                    "resolution": 512, "alpha_cutout": true,
                    "diffuse": { "asset_path": "kits/characters/textures/hair_strands-Diffuse.ktx2" },
                    "arm": { "asset_path": "kits/characters/textures/hair_strands-arm.ktx2" },
                    "normal": { "asset_path": "kits/characters/textures/hair_strands-nor_gl.ktx2" }
                },
                "wardrobe_fabrics": {
                    "resolution": 512, "alpha_cutout": false,
                    "diffuse": { "asset_path": "kits/characters/textures/wardrobe_fabrics-Diffuse.ktx2" },
                    "arm": { "asset_path": "kits/characters/textures/wardrobe_fabrics-arm.ktx2" },
                    "normal": { "asset_path": "kits/characters/textures/wardrobe_fabrics-nor_gl.ktx2" }
                },
                "footwear_leather": {
                    "resolution": 512, "alpha_cutout": false,
                    "diffuse": { "asset_path": "kits/characters/textures/footwear_leather-Diffuse.ktx2" },
                    "arm": { "asset_path": "kits/characters/textures/footwear_leather-arm.ktx2" },
                    "normal": { "asset_path": "kits/characters/textures/footwear_leather-nor_gl.ktx2" }
                }
            },
            "vat": {
                "manifest_asset_path": "kits/characters/vat_manifest.json",
                "mesh_asset_path": "kits/characters/cc0_human_v3_vat.glb",
                "joint_count": 19,
                "clip_count": 16,
                "pos_asset_path": "kits/characters/vat_pos.ktx2",
                "nrm_asset_path": "kits/characters/vat_nrm.ktx2",
                "billboard_asset_path": "kits/characters/billboard_impostor.ktx2"
            },
            "props": {
                "woven_market_tote": {
                    "asset_path": "kits/models/prop_woven_market_tote.glb",
                    "socket_joint": "R_Hand"
                }
            }
        }"#;
        let parsed = CharacterManifest::from_json_str(sample).expect("valid manifest json");
        assert_eq!(parsed.bodies.lod0.joint_count, 72);
        assert_eq!(parsed.wardrobe.lod1.joint_count, 38);
        assert_eq!(parsed.vat.joint_count, 19);

        let retired_hm08_path = format!("{}{}", "kits/models/char_julien", "_parisian.glb");
        let bad_hm08 = sample.replace(CC0_LOD0_ASSET_PATH, &retired_hm08_path);
        assert!(
            CharacterManifest::from_json_str(&bad_hm08).is_err(),
            "HM08 path must be rejected by manifest validation"
        );

        let bad_dup_wardrobe = sample.replace(
            "kits/characters/modular_wardrobe_v3_lod1.glb",
            "kits/characters/modular_wardrobe_v3_sculpt.glb",
        );
        assert!(
            CharacterManifest::from_json_str(&bad_dup_wardrobe).is_err(),
            "LOD0 and LOD1 wardrobe paths must remain distinct"
        );
    }

    #[test]
    fn registry_plugin_preloads_distinct_lod0_and_lod1_wardrobe_handles() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Image>()
            .init_asset::<AnimationGraph>()
            .init_asset::<AnimationClip>()
            .init_asset::<WorldAsset>()
            .add_plugins(CharacterRegistryPlugin);
        app.update();

        let registry = app
            .world()
            .get_resource::<CharacterAssetRegistry>()
            .expect("CharacterAssetRegistry initialized on Startup");
        let lod0_handles = resolve_wardrobe_lod_handles(registry, Cc0BodyLod::Lod0);
        let lod1_handles = resolve_wardrobe_lod_handles(registry, Cc0BodyLod::Lod1);
        let lod2_handles = resolve_wardrobe_lod_handles(registry, Cc0BodyLod::Lod2);
        assert_eq!(lod0_handles.len(), CANONICAL_WARDROBE_SLOT_COUNT);
        assert_eq!(lod1_handles.len(), CANONICAL_WARDROBE_SLOT_COUNT);
        assert_eq!(lod2_handles.len(), CANONICAL_WARDROBE_SLOT_COUNT);
        assert_ne!(
            lod0_handles[0].id(),
            lod1_handles[0].id(),
            "LOD0 (72j) and LOD1 (38j) wardrobe handles must be distinct assets"
        );
        assert_eq!(
            lod1_handles[0].id(),
            lod2_handles[0].id(),
            "LOD1 and LOD2 share the decimated 38j modular_wardrobe_v3_lod1.glb handles"
        );
        assert_ne!(
            registry.body_scene(Cc0BodyLod::Lod0).id(),
            registry.body_scene(Cc0BodyLod::Lod1).id()
        );
        assert_ne!(
            registry.body_scene(Cc0BodyLod::Lod1).id(),
            registry.body_scene(Cc0BodyLod::Lod2).id()
        );
        assert!(
            registry.hair_anisotropy_tex.is_some(),
            "registry must synthesize KHR hair anisotropy map when Assets<Image> is present"
        );
        let coils = registry.coils.as_ref().expect("coiled wardrobe cuts");
        let coil_map = coils.get(47).expect("rounded cut").diffuse.id();
        assert_ne!(registry.hair_tex.diffuse.id(), coil_map);
        for index in 36..84 {
            assert_eq!(
                coils.get(index).map(|m| m.diffuse.id()),
                matches!(index, 47 | 48 | 71 | 72).then_some(coil_map)
            );
        }
        let images = app.world().resource::<Assets<Image>>();
        let panels = registry.panels.as_ref().expect("shared closures");
        let mut material = StandardMaterial::default();
        let mut pages = std::collections::HashSet::new();
        for slot in [
            2, 3, 7, 8, 12, 14, 15, 17, 18, 19, 20, 23, 24, 25, 30, 31, 32, 88, 99,
        ] {
            panels.dress(Panel::for_slot(slot).expect("panel"), &mut material);
            assert_eq!(material.base_color_channel, bevy::mesh::UvChannel::Uv1);
            assert_eq!(material.normal_map_channel, bevy::mesh::UvChannel::Uv0);
            let page = material.base_color_texture.as_ref().expect("panel image");
            pages.insert(page.id());
            let img = images.get(page).expect("panel bitmap");
            assert_eq!(img.texture_descriptor.mip_level_count, 9);
            if slot == 31 {
                let data = img.data.as_ref().expect("weather shell");
                let row = 158 * CHARACTER_PROCEDURAL_PBR_RES as usize;
                assert!(
                    data[4 * (row + 128)].saturating_add(40) < data[4 * (row + 152)],
                    "zipper is visible in diffuse"
                );
            }
        }
        assert_eq!(pages.len(), 8);
        let diffuse = images
            .get(coil_map)
            .expect("coil atlas")
            .data
            .as_ref()
            .expect("pixels");
        let side = CHARACTER_PROCEDURAL_PBR_RES as usize;
        let alpha = |u: usize, v: usize| diffuse[(v * side + u) * 4 + 3];
        assert!((0..side * side / 2).all(|i| diffuse[i * 4 + 3] == 255));
        let cut = (0..side).filter(|&i| alpha(i, side * 4 / 5) < 132).count();
        assert!((4..side / 2).contains(&cut));
        for row in (side * 62 / 100)..side {
            assert!(alpha(0, row) < 132 && alpha(side - 1, row) < 132);
        }
        assert!((0..side).all(|u| alpha(u, side - 1) < 132 && alpha(u, side * 62 / 100) < 132));
        assert_ne!(
            registry
                .fabric_tex_for_weave(FabricWeaveKind::Twill)
                .normal
                .id(),
            registry
                .fabric_tex_for_weave(FabricWeaveKind::RibKnit)
                .normal
                .id(),
            "distinct textile weave families must bind distinct normal maps"
        );
    }

    #[test]
    fn mip_layout_covers_the_final_texel_on_preview_and_non_power_of_two_maps() {
        for size in [8, 96] {
            let (diff, nrm, arm, dir) = generate_anisotropic_hair_pbr_images(size);
            for map in [diff, nrm, arm, dir] {
                let side = size.max(16);
                let levels = side.ilog2() + 1;
                assert_eq!(map.width(), side);
                assert_eq!(map.texture_descriptor.mip_level_count, levels);
                let bytes = (0..levels).map(|i| (side >> i).pow(2) * 4).sum::<u32>();
                assert_eq!(map.data.expect("resident map bytes").len(), bytes as usize);
            }
        }
    }

    #[test]
    fn procedural_woven_garment_and_anisotropic_hair_pbr_maps_carry_non_flat_relief_and_alpha_cutout()
     {
        // 1. All 5 textile weave families must produce non-flat normal relief, mipmaps, and dielectric ARM.
        for weave in FabricWeaveKind::ALL {
            let (diff, nrm, arm) = generate_woven_fabric_pbr_images(weave, 128);
            assert_eq!(nrm.texture_descriptor.mip_level_count, 8);
            let (std_x, std_y) = measure_normal_map_xy_std(&nrm);
            assert!(
                std_x > 0.045 && std_y > 0.030,
                "weave {weave:?} normal map must have non-flat woven relief (std_x={std_x:.4}, std_y={std_y:.4})"
            );
            if weave == FabricWeaveKind::RibKnit {
                assert!(
                    std_x > std_y * 1.15,
                    "RibKnit vertical wales must show stronger horizontal normal relief (std_x={std_x:.4}, std_y={std_y:.4})"
                );
            }
            let diff_data = diff.data.as_deref().expect("diffuse mip data");
            let mut min_r = 255u8;
            let mut max_r = 0u8;
            for px in diff_data[..128 * 128 * 4].chunks_exact(4) {
                min_r = min_r.min(px[0]);
                max_r = max_r.max(px[0]);
            }
            assert!(
                max_r.saturating_sub(min_r) >= 24,
                "weave {weave:?} diffuse must carry readable tonal weave contrast (range {min_r}..{max_r})"
            );
            let arm_data = arm.data.as_deref().expect("arm mip data");
            assert!(
                arm_data[..128 * 128 * 4]
                    .chunks_exact(4)
                    .all(|px| px[2] == 0),
                "woven fabric ARM metallic channel must remain strictly dielectric (0)"
            );
        }

        // 2. Layered anisotropic hair PBR maps must show strong cross-strand normal anisotropy,
        //    root-to-tip tonal depth darkening, solid root alpha, and wispy tip cutout at 0.52.
        let (h_diff, h_nrm, h_arm, h_aniso) = generate_anisotropic_hair_pbr_images(128);
        assert_eq!(h_diff.texture_descriptor.mip_level_count, 8);
        let (hx, hy) = measure_normal_map_xy_std(&h_nrm);
        assert!(
            hx > 0.14 && hx > hy * 1.5,
            "anisotropic hair normals must exhibit strong vertical strand curvature (std_x={hx:.4}, std_y={hy:.4})"
        );
        // A root spans the whole head. It must have some grain, but a
        // stronger slope than the loose locks produces a ridged helmet.
        let strip = &h_nrm.data.as_deref().expect("hair normal")[2 * 128 * 4..8 * 128 * 4];
        let slope = strip
            .chunks_exact(4)
            .map(|p| (f32::from(p[0]) / 127.5 - 1.).powi(2))
            .sum::<f32>()
            / (strip.len() / 4) as f32;
        assert!(
            (0.04..hx).contains(&slope.sqrt()),
            "scalp relief {}",
            slope.sqrt()
        );
        let h_data = h_diff.data.as_deref().expect("hair diffuse data");
        let mip0 = &h_data[..128 * 128 * 4];
        let cutoff_u8 = (crate::character_cast::HAIR_ALPHA_MASK_CUTOFF * 255.0) as u8;
        let transparent_frac =
            mip0.chunks_exact(4).filter(|px| px[3] < cutoff_u8).count() as f32 / (128.0 * 128.0);
        assert!(
            (0.14..=0.40).contains(&transparent_frac),
            "hair wispy tip cutout coverage at cutoff 0.52 must sit in [14%, 40%], got {:.1}%",
            transparent_frac * 100.0
        );
        // Root rows (`v < 0.08`) must stay solid & darker than mid-shaft (`v ∈ [0.38, 0.55]`).
        // The last texel row must cut away the card, even at UV 1.
        assert!(
            mip0[127 * 128 * 4..]
                .chunks_exact(4)
                .all(|px| px[3] < cutoff_u8)
        );
        let mut offset = 0;
        for side in [128, 64, 32, 16, 8, 4] {
            let samples = &h_data[offset..offset + 4 * side * side];
            assert!(
                samples[..side * 4]
                    .chunks_exact(4)
                    .all(|px| px[3] > cutoff_u8),
                "transparent scalp at mip width {side}"
            );
            offset += samples.len();
        }
        // The card ends are still broad halfway down the lock. Keep the
        // centre and lose the outer edge before the thin flyaway tips.
        for row in 54..86 {
            let alpha = |x: usize| mip0[(row * 128 + x) * 4 + 3];
            assert!(alpha(3) < cutoff_u8 && alpha(124) < cutoff_u8);
            assert!((42..86).filter(|x| alpha(*x) >= cutoff_u8).count() > 27);
        }
        let root_rows = &mip0[..10 * 128 * 4];
        let mid_rows = &mip0[48 * 128 * 4..70 * 128 * 4];
        let root_solid_frac = root_rows
            .chunks_exact(4)
            .filter(|px| px[3] >= cutoff_u8)
            .count() as f32
            / (10.0 * 128.0);
        assert!(
            root_solid_frac >= 0.98,
            "hair root band must stay solid to prevent crown holes, got {:.2}%",
            root_solid_frac * 100.0
        );
        let mean_luma = |slice: &[u8]| -> f32 {
            slice
                .chunks_exact(4)
                .map(|px| f32::from(px[0]))
                .sum::<f32>()
                / (slice.len() / 4) as f32
        };
        assert!(
            mean_luma(root_rows) < mean_luma(mid_rows) - 18.0,
            "hair roots must shade darker than mid-shaft for root-to-tip depth (root={:.1}, mid={:.1})",
            mean_luma(root_rows),
            mean_luma(mid_rows)
        );
        let arm_mip0 = &h_arm.data.as_deref().expect("hair arm")[..128 * 128 * 4];
        let mean_rough = arm_mip0
            .chunks_exact(4)
            .map(|px| f32::from(px[1]) / 255.0)
            .sum::<f32>()
            / (128.0 * 128.0);
        assert!(
            (0.32..=0.60).contains(&mean_rough),
            "hair ARM roughness must sit in glossy anisotropic keratin band [0.32, 0.60], got {mean_rough:.3}"
        );
        let aniso_mip0 = &h_aniso.data.as_deref().expect("hair aniso")[..128 * 128 * 4];
        let mean_strength = aniso_mip0
            .chunks_exact(4)
            .map(|px| f32::from(px[2]) / 255.0)
            .sum::<f32>()
            / (128.0 * 128.0);
        assert!(
            mean_strength > 0.65,
            "hair KHR anisotropy texture must carry strong strand anisotropy strength, got {mean_strength:.3}"
        );
    }
}
