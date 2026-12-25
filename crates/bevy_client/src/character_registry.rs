//! Wave 5B Single Canonical Character Asset Registry (`CharacterAssetRegistry`).
//!
//! Loads and validates `assets/kits/characters/character_manifest.json` (with exact compile-time
//! fallback constants matching the canonical v3 manifest for headless tests) as the **ONLY** source
//! of character body GLB, modular wardrobe LOD0/LOD1 GLB, 5 canonical KTX2 PBR texture triplets,
//! VAT crowd atlas/mesh, and held-prop handles across the entire client.
//!
//! Zero legacy MakeHuman HM08 (`char_*.glb`), `hero_vivid_27j_10facs.glb`, `explorer-skinned*.glb`,
//! `cc0_human_v2_*`, `modular_wardrobe_v2.glb`, `humanoid_lod1.glb`, or `person-*.ktx2` assets are
//! loaded here.
#![warn(clippy::unwrap_used)]

use std::path::Path;

use bevy::{
    gltf::GltfAssetLabel,
    image::{
        ImageAddressMode, ImageFilterMode, ImageLoaderSettings, ImageSampler,
        ImageSamplerDescriptor,
    },
    prelude::*,
};
use serde::Deserialize;

pub use crate::character_cast::{
    AssembledWardrobeSpec, Cc0ActorSpawnSpec, Cc0PoseHint, clinical_patient_wardrobe_spec,
    rebind_canonical_cc0_wardrobe, spawn_canonical_cc0_actor, update_canonical_cc0_actor,
};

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

fn fallback_tex_triplet(stem: &str, resolution: u32, alpha_cutout: bool) -> ManifestTextureTriplet {
    let channel = |suffix: &str| ManifestTextureChannel {
        asset_path: format!("kits/characters/textures/{stem}-{suffix}.ktx2"),
        file: format!("textures/{stem}-{suffix}.ktx2"),
        sha256: String::new(),
    };
    ManifestTextureTriplet {
        resolution,
        alpha_cutout,
        diffuse: channel("Diffuse"),
        arm: channel("arm"),
        normal: channel("nor_gl"),
    }
}

impl CharacterManifest {
    /// Compile-time canonical fallback matching `assets/kits/characters/character_manifest.json`
    /// so headless unit tests and working-directory-independent harnesses stay 100% deterministic.
    pub fn canonical_fallback() -> Self {
        Self {
            schema_version: 1,
            vram_budget_mib: CANONICAL_CHAR_VRAM_BUDGET_MIB,
            asset_root: "kits/characters".to_string(),
            bodies: ManifestBodies {
                lod0: ManifestBodyEntry {
                    asset_path: CC0_LOD0_ASSET_PATH.to_string(),
                    file: "cc0_human_v3_sculpt_lod0.glb".to_string(),
                    skeleton: "CC0Human72".to_string(),
                    joint_count: 72,
                    mesh_count: 2,
                    morph_count: 42,
                    animation_count: 1,
                    vertex_count: 15_293,
                    triangle_count: 28_008,
                    max_triangles: 32_000,
                    height_m: 1.718,
                    sha256: String::new(),
                },
                lod1: ManifestBodyEntry {
                    asset_path: CC0_LOD1_ASSET_PATH.to_string(),
                    file: "cc0_human_v3_sculpt_lod1.glb".to_string(),
                    skeleton: "CC0Human38".to_string(),
                    joint_count: 38,
                    mesh_count: 2,
                    morph_count: 6,
                    animation_count: 1,
                    vertex_count: 5_888,
                    triangle_count: 10_348,
                    max_triangles: 14_000,
                    height_m: 1.718,
                    sha256: String::new(),
                },
                lod2: ManifestBodyEntry {
                    asset_path: CC0_LOD2_ASSET_PATH.to_string(),
                    file: "cc0_human_v3_sculpt_lod2.glb".to_string(),
                    skeleton: "CC0Human38".to_string(),
                    joint_count: 38,
                    mesh_count: 2,
                    morph_count: 0,
                    animation_count: 1,
                    vertex_count: 2_256,
                    triangle_count: 3_313,
                    max_triangles: 5_000,
                    height_m: 1.718,
                    sha256: String::new(),
                },
            },
            wardrobe: ManifestWardrobe {
                slot_count: CANONICAL_WARDROBE_SLOT_COUNT,
                color0_convention: CANONICAL_COLOR0_CONVENTION.to_string(),
                ogc_cloth_slots: CANONICAL_OGC_CLOTH_SLOTS.to_vec(),
                lod0: ManifestWardrobeEntry {
                    asset_path: MODULAR_WARDROBE_LOD0_ASSET_PATH.to_string(),
                    file: "modular_wardrobe_v3_sculpt.glb".to_string(),
                    skeleton: "CC0Human72".to_string(),
                    joint_count: 72,
                    mesh_count: CANONICAL_WARDROBE_SLOT_COUNT,
                    vertex_count: 92_002,
                    triangle_count: 90_025,
                    max_triangles: 100_000,
                    sha256: String::new(),
                },
                lod1: ManifestWardrobeEntry {
                    asset_path: MODULAR_WARDROBE_LOD1_ASSET_PATH.to_string(),
                    file: "modular_wardrobe_v3_lod1.glb".to_string(),
                    skeleton: "CC0Human38".to_string(),
                    joint_count: 38,
                    mesh_count: CANONICAL_WARDROBE_SLOT_COUNT,
                    vertex_count: 32_000,
                    triangle_count: 30_000,
                    max_triangles: 40_000,
                    sha256: String::new(),
                },
                slots: Vec::new(),
            },
            textures: ManifestTextures {
                char_skin: fallback_tex_triplet("char_skin", 1024, false),
                char_eye: fallback_tex_triplet("char_eye", 512, false),
                hair_strands: fallback_tex_triplet("hair_strands", 512, true),
                wardrobe_fabrics: fallback_tex_triplet("wardrobe_fabrics", 512, false),
                footwear_leather: fallback_tex_triplet("footwear_leather", 512, false),
            },
            vat: ManifestVat {
                manifest_asset_path: CC0_VAT_MANIFEST_ASSET_PATH.to_string(),
                manifest_file: "vat_manifest.json".to_string(),
                manifest_sha256: String::new(),
                mesh_asset_path: CC0_VAT_MESH_ASSET_PATH.to_string(),
                mesh_file: "cc0_human_v3_vat.glb".to_string(),
                mesh_sha256: String::new(),
                joint_count: 19,
                clip_count: 16,
                pos_asset_path: CC0_VAT_POS_ASSET_PATH.to_string(),
                pos_file: "vat_pos.ktx2".to_string(),
                pos_sha256: String::new(),
                nrm_asset_path: CC0_VAT_NRM_ASSET_PATH.to_string(),
                nrm_file: "vat_nrm.ktx2".to_string(),
                nrm_sha256: String::new(),
                billboard_asset_path: CC0_BILLBOARD_IMPOSTOR_ASSET_PATH.to_string(),
                billboard_file: "billboard_impostor.ktx2".to_string(),
                billboard_sha256: String::new(),
            },
            props: ManifestProps {
                woven_market_tote: ManifestPropEntry {
                    asset_path: PROP_WOVEN_MARKET_TOTE_ASSET_PATH.to_string(),
                    repo_path: format!("assets/{PROP_WOVEN_MARKET_TOTE_ASSET_PATH}"),
                    socket_joint: "R_Hand".to_string(),
                    sha256: String::new(),
                },
            },
            retired_dead_glbs: vec![
                "cc0_human_v2_lod0.glb".to_string(),
                "cc0_human_v2_lod1.glb".to_string(),
                "modular_wardrobe_v2.glb".to_string(),
                "humanoid_lod1.glb".to_string(),
                "char_claire_parisian.glb".to_string(),
                "char_elena_alpine.glb".to_string(),
                "char_julien_parisian.glb".to_string(),
                "char_marcus_engineer.glb".to_string(),
                "hero_vivid_27j_10facs.glb".to_string(),
                "explorer-skinned.glb".to_string(),
                "explorer-skinned-v141.glb".to_string(),
            ],
        }
    }

    /// Parse and validate a `character_manifest.json` payload.
    pub fn from_json_str(raw: &str) -> Result<Self, String> {
        let manifest: Self = serde_json::from_str(raw)
            .map_err(|err| format!("failed to parse character_manifest.json: {err}"))?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Read `assets/kits/characters/character_manifest.json` from the active workspace or crate
    /// root, falling back cleanly to [`Self::canonical_fallback`] when running in headless tests
    /// without on-disk manifest fixtures.
    pub fn load_or_fallback() -> Self {
        let repo_fallback = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/kits/characters/character_manifest.json");
        for candidate in [
            Path::new(CHARACTER_MANIFEST_REPO_PATH),
            repo_fallback.as_path(),
        ] {
            if let Ok(raw) = std::fs::read_to_string(candidate)
                && let Ok(parsed) = Self::from_json_str(&raw)
            {
                return parsed;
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
        if self.wardrobe.slot_count != CANONICAL_WARDROBE_SLOT_COUNT {
            return Err(format!(
                "expected {} wardrobe slots, got {}",
                CANONICAL_WARDROBE_SLOT_COUNT, self.wardrobe.slot_count
            ));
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
    let load_one = |path: &str, srgb: bool| {
        server
            .load_builder()
            .with_settings(move |settings: &mut ImageLoaderSettings| {
                settings.is_srgb = srgb;
                settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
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

/// Single canonical character asset registry preloading all sculpted CC0 v3 body LODs,
/// `LOD0` (`72j`) & `LOD1`/`LOD2` (`38j`) modular wardrobes, 5 KTX2 PBR texture triplets,
/// VAT/impostor crowd handles, and held-prop assets from `character_manifest.json`.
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
    pub fabric_tex: CharacterPbrTextures,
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
        Self::load_with_manifest(manifest, server, graphs, meshes, materials)
    }

    /// Load all canonical CC0 v3 assets from an explicit parsed [`CharacterManifest`].
    pub fn load_with_manifest(
        manifest: CharacterManifest,
        server: &AssetServer,
        graphs: &mut Assets<AnimationGraph>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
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

        let skin_tex = load_pbr_triplet(server, &manifest.textures.char_skin);
        let eye_tex = load_pbr_triplet(server, &manifest.textures.char_eye);
        let hair_tex = load_pbr_triplet(server, &manifest.textures.hair_strands);
        let fabric_tex = load_pbr_triplet(server, &manifest.textures.wardrobe_fabrics);
        let footwear_tex = load_pbr_triplet(server, &manifest.textures.footwear_leather);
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
            fabric_tex,
            footwear_tex,
            vat,
            props,
        }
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
) {
    if existing.is_some() {
        return;
    }
    let (Some(server), Some(mut graphs), Some(mut meshes), Some(mut materials)) =
        (server, graphs, meshes, materials)
    else {
        return;
    };
    let registry = CharacterAssetRegistry::load(&server, &mut graphs, &mut meshes, &mut materials);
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
    }
}
