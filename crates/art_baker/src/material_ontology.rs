use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Canonical 3D architectural acoustic surface class coupled directly to
/// `sandbox_world::acoustics_3d::AcousticMaterial` (`"stone" | "wood" | "velvet" | "glass"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AcousticClass {
    Stone,
    Wood,
    Velvet,
    Glass,
}

impl AcousticClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stone => "stone",
            Self::Wood => "wood",
            Self::Velvet => "velvet",
            Self::Glass => "glass",
        }
    }
}

/// Spatial footwear synthesis timbre class coupled to `bevy_client::footfall_audio::Cue`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FootfallTimbre {
    Paved,
    Wood,
    Metal,
    Ceramic,
    Carpet,
    Earth,
    Gravel,
}

impl FootfallTimbre {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Paved => "paved",
            Self::Wood => "wood",
            Self::Metal => "metal",
            Self::Ceramic => "ceramic",
            Self::Carpet => "carpet",
            Self::Earth => "earth",
            Self::Gravel => "gravel",
        }
    }
}

/// Official UE Fab quality / texture resolution tier (`Raw`, `High`, `Medium`, `Low`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FabQualityTier {
    Raw,
    High,
    Medium,
    Low,
}

impl FabQualityTier {
    /// Target maximum square texture resolution in pixels (`8192 / 4096 / 2048 / 1024`).
    #[allow(dead_code)]
    pub const fn target_resolution_px(self) -> u32 {
        match self {
            Self::Raw => 8192,
            Self::High => 4096,
            Self::Medium => 2048,
            Self::Low => 1024,
        }
    }

    /// Canonical UE Fab LOD tier label.
    #[allow(dead_code)]
    pub const fn lod_label(self) -> &'static str {
        match self {
            Self::Raw => "Raw/Source",
            Self::High => "LOD0/High",
            Self::Medium => "LOD1/Medium",
            Self::Low => "LOD2-3/Low",
        }
    }

    /// Classify an observed maximum bound texture dimension in pixels into a UE Fab tier.
    #[allow(dead_code)]
    pub const fn from_resolution_px(max_dim_px: u32) -> Self {
        if max_dim_px >= 8192 {
            Self::Raw
        } else if max_dim_px >= 4096 {
            Self::High
        } else if max_dim_px >= 2048 {
            Self::Medium
        } else {
            Self::Low
        }
    }
}

/// Official UE Fab asset category taxonomy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FabAssetType {
    Model3d,
    SurfaceMaterial,
    Foliage,
    Character,
    Architecture,
    Prop,
}

impl FabAssetType {
    #[allow(dead_code)]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Model3d => "model_3d",
            Self::SurfaceMaterial => "surface_material",
            Self::Foliage => "foliage",
            Self::Character => "character",
            Self::Architecture => "architecture",
            Self::Prop => "prop",
        }
    }
}

/// Official UE Fab simple collision hull prefix convention (`UBX_`, `UCP_`, `UCX_`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FabCollisionKind {
    BoxUbx,
    CapsuleUcp,
    ConvexUcx,
}

impl FabCollisionKind {
    /// Canonical Unreal Engine / Fab simple collision prefix.
    #[allow(dead_code)]
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::BoxUbx => "UBX_",
            Self::CapsuleUcp => "UCP_",
            Self::ConvexUcx => "UCX_",
        }
    }
}

/// Target texel density band (`px/cm`) aligned with UE Fab & production camera distances.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FabTexelDensityBand {
    HeroFirstPerson,
    StandardThirdPerson,
    ArchitectureTiling,
}

impl FabTexelDensityBand {
    /// Target texel density envelope `[min_px_per_cm, max_px_per_cm]`.
    #[allow(dead_code)]
    pub const fn px_per_cm_range(self) -> [f32; 2] {
        match self {
            Self::HeroFirstPerson => [5.12, 10.24],
            Self::StandardThirdPerson => [2.56, 5.12],
            Self::ArchitectureTiling => [1.28, 5.12],
        }
    }

    /// Return `true` when `px_per_cm` is finite and falls within this band's target range.
    #[allow(dead_code)]
    pub fn contains_density(self, px_per_cm: f32) -> bool {
        let [lo, hi] = self.px_per_cm_range();
        px_per_cm.is_finite() && px_per_cm >= lo && px_per_cm <= hi
    }
}

/// Derived UE Fab surface metadata for a canonical [`PhysicalMaterialSpec`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FabSurfaceMetadata {
    pub family_id: String,
    pub asset_type: FabAssetType,
    pub recommended_tier: FabQualityTier,
    pub texel_band: FabTexelDensityBand,
    pub preferred_collision: FabCollisionKind,
    pub has_wet_porosity: bool,
    pub has_fuzz_sheen: bool,
}

impl FabSurfaceMetadata {
    /// Derive UE Fab surface taxonomy metadata from a validated [`PhysicalMaterialSpec`].
    #[allow(dead_code)]
    pub fn from_spec(spec: &PhysicalMaterialSpec) -> Self {
        let fam = spec.family_id.as_str();
        let asset_type = match fam {
            "foliage-leaf"
            | "foliage-matte"
            | "v53-linden-leaf-cluster"
            | "v53-linden-furrowed-bark"
            | "rural-golden-straw" => FabAssetType::Foliage,
            "brick"
            | "concrete"
            | "plaster"
            | "soil-loam"
            | "rural-furrowed-loam"
            | "v53-dark-honed-slate"
            | "v53-dressed-ashlar-stone"
            | "rural-fluted-steel"
            | "rural-patinated-zinc"
            | "clear-glass"
            | "v53-amber-fluted-glass"
            | "v53-anodized-hvac-louver" => FabAssetType::Architecture,
            "ceramic-glaze"
            | "porcelain"
            | "v53-cream-porcelain"
            | "v53-porcelain-enamel-sign"
            | "v53-glazed-pastry-crust"
            | "v53-oiled-walnut-tray"
            | "v53-hammered-copper"
            | "v53-charred-barrel-oak"
            | "leather"
            | "linen-fabric"
            | "matte-print"
            | "emissive-optic"
            | "mirror-glass" => FabAssetType::Prop,
            _ => FabAssetType::SurfaceMaterial,
        };

        let recommended_tier = match fam {
            // High-frequency hero organic, masonry, woven, and handcrafted micro-detail families
            "v53-dressed-ashlar-stone"
            | "v53-dark-honed-slate"
            | "v53-oiled-walnut-tray"
            | "v53-hammered-copper"
            | "v53-linden-furrowed-bark"
            | "v53-linden-leaf-cluster"
            | "linen-fabric"
            | "leather" => FabQualityTier::High,
            // Smooth specular / low-frequency uniform coatings
            "clear-glass"
            | "mirror-glass"
            | "emissive-optic"
            | "ceramic-glaze"
            | "porcelain"
            | "v53-cream-porcelain"
            | "matte-polymer"
            | "painted-metal"
            | "rubber"
            | "vehicle-coat" => FabQualityTier::Low,
            // Standard 2K PBR architectural, timber, metal, soil, and foliage families
            _ => FabQualityTier::Medium,
        };

        let texel_band = match asset_type {
            FabAssetType::Architecture => FabTexelDensityBand::ArchitectureTiling,
            FabAssetType::Prop
                if matches!(
                    fam,
                    "v53-oiled-walnut-tray"
                        | "v53-glazed-pastry-crust"
                        | "v53-porcelain-enamel-sign"
                        | "v53-hammered-copper"
                        | "matte-print"
                        | "leather"
                        | "linen-fabric"
                        | "emissive-optic"
                        | "mirror-glass"
                ) =>
            {
                FabTexelDensityBand::HeroFirstPerson
            }
            FabAssetType::Character => FabTexelDensityBand::HeroFirstPerson,
            _ => FabTexelDensityBand::StandardThirdPerson,
        };

        let preferred_collision = match asset_type {
            FabAssetType::Architecture => FabCollisionKind::BoxUbx,
            FabAssetType::Foliage | FabAssetType::Character => FabCollisionKind::CapsuleUcp,
            FabAssetType::Model3d | FabAssetType::SurfaceMaterial | FabAssetType::Prop => {
                FabCollisionKind::ConvexUcx
            }
        };

        Self {
            family_id: spec.family_id.clone(),
            asset_type,
            recommended_tier,
            texel_band,
            preferred_collision,
            has_wet_porosity: spec.porosity_01 > 0.0,
            has_fuzz_sheen: spec.fuzz_sheen_01 > 0.0,
        }
    }

    /// Recommended UE Fab quality tier for this surface family.
    #[allow(dead_code)]
    pub const fn recommended_tier(&self) -> FabQualityTier {
        self.recommended_tier
    }

    /// Recommended UE Fab texel density band (`px/cm`) for this surface family.
    #[allow(dead_code)]
    pub const fn texel_band(&self) -> FabTexelDensityBand {
        self.texel_band
    }

    /// Return `true` when this surface carries active OpenPBR wet capillary porosity
    /// or grazing microfiber fuzz/sheen.
    #[allow(dead_code)]
    pub const fn has_openpbr_wet_sheen(&self) -> bool {
        self.has_wet_porosity || self.has_fuzz_sheen
    }
}

impl From<&PhysicalMaterialSpec> for FabSurfaceMetadata {
    fn from(spec: &PhysicalMaterialSpec) -> Self {
        Self::from_spec(spec)
    }
}

/// Unified visual PBR + 3D OBVHS acoustic & footfall ontology entry for a material family.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhysicalMaterialSpec {
    pub family_id: String,
    pub is_conductor: bool,
    /// Strictly `0.0` for dielectrics (`!is_conductor`) and `>= 0.90` (`1.0` for pure metals,
    /// `0.92..=1.0` for silvered mirrors / patinated / anodized conductors).
    pub metallic_factor: f32,
    /// Perceptual micro-roughness envelope `[min_roughness, max_roughness]` in `(0.0, 1.0]`.
    pub roughness_range: [f32; 2],
    /// Physical index of refraction `n > 1.0` (dielectrics `1.33..=2.42`, conductors effective
    /// Schlick IOR `>= 6.0` satisfying `F0 = ((n - 1) / (n + 1))^2`).
    pub f0_ior: f32,
    pub acoustic_class: AcousticClass,
    /// Mid-band (~1 kHz) Sabine sound absorption coefficient `alpha` in `(0.0, 1.0)`.
    pub sabine_absorption_mid: f32,
    /// High-band (~4 kHz) Sabine sound absorption coefficient `alpha` in `(0.0, 1.0)`.
    pub sabine_absorption_hi: f32,
    /// Direct-ray panel transmission loss (`dB`, strictly positive).
    pub transmission_loss_db: f32,
    pub footfall_timbre: FootfallTimbre,
    /// OpenPBR capillary pore-volume porosity in `[0.0, 1.0]` (`0.0` on metals/glass/glaze,
    /// `0.35..=0.72` on porous brick/timber/soil/velvet/linen).
    #[serde(default)]
    pub porosity_01: f32,
    /// OpenPBR microfiber grazing retro-reflective fuzz/sheen weight in `[0.0, 1.0]`
    /// (`0.35..=0.85` on woven textiles/foliage, `0.0` on hard stone/metal/glass).
    #[serde(default)]
    pub fuzz_sheen_01: f32,
}

impl PhysicalMaterialSpec {
    /// Normal-incidence Schlick Fresnel reflectance `F0 = ((n - 1) / (n + 1))^2`.
    pub fn normal_incidence_f0(&self) -> f32 {
        let ratio = (self.f0_ior - 1.0) / (self.f0_ior + 1.0);
        ratio * ratio
    }

    /// Ångström internal-reflection wet diffuse darkening multiplier in `[0.42, 1.0]`.
    ///
    /// Porous dielectrics darken as capillary water (`n_w = 1.333`) traps internally scattered
    /// rays; impermeable metals, glass, and vitrified glazes (`porosity_01 == 0.0`) remain `1.0`.
    pub fn wet_diffuse_darkening_factor(&self, wetness_01: f32) -> f32 {
        let w = if wetness_01.is_finite() {
            wetness_01.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let p = self.porosity_01.clamp(0.0, 1.0);
        if self.is_conductor || p <= 0.0 || w <= 0.0 {
            return 1.0;
        }
        const N_WATER: f32 = 1.333;
        let sat = w.powf(0.75) * p;
        let denom = 1.0 + (N_WATER * N_WATER - 1.0) * sat;
        (1.0 / denom).clamp(0.42, 1.0)
    }

    /// Compute wet-surface `(effective_f0, effective_roughness, effective_sheen)` under a liquid
    /// water film (`n_w = 1.333`):
    /// - Dielectric specular `F0` converges smoothly toward the water-film coat envelope
    ///   `0.02..=0.04` while conductors retain metallic conductance attenuated by the water
    ///   interface index contrast plus the top air-water coat reflection.
    /// - Micro-roughness smooths monotonically as the water meniscus fills surface pores.
    /// - Standing woven/foliage microfibers mat down under surface tension, collapsing `fuzz_sheen_01`.
    pub fn wet_specular_and_sheen(&self, wetness_01: f32) -> (f32, f32, f32) {
        let w = if wetness_01.is_finite() {
            wetness_01.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let p = self.porosity_01.clamp(0.0, 1.0);
        let dry_f0 = self.normal_incidence_f0();
        let dry_rough = 0.5 * (self.roughness_range[0] + self.roughness_range[1]);
        let dry_sheen = self.fuzz_sheen_01.clamp(0.0, 1.0);
        if w <= 0.0 {
            return (dry_f0, dry_rough, dry_sheen);
        }

        const N_WATER: f32 = 1.333;
        const WATER_RATIO: f32 = (N_WATER - 1.0) / (N_WATER + 1.0);
        const WATER_FILM_F0: f32 = WATER_RATIO * WATER_RATIO; // ~0.02037

        // Porous substrates wick water internally before building a glossy surface film.
        let film = w.powf(1.0 + 0.65 * p);

        let effective_f0 = if self.is_conductor {
            let wm_ratio = (self.f0_ior - N_WATER) / (self.f0_ior + N_WATER);
            let wet_metal_f0 =
                (WATER_FILM_F0 + (1.0 - WATER_FILM_F0) * wm_ratio * wm_ratio).clamp(0.35, 0.99);
            dry_f0 + (wet_metal_f0 - dry_f0) * film
        } else {
            let coat_target_f0 = (WATER_FILM_F0 + 0.014 * (1.0 - p)).clamp(0.02, 0.04);
            dry_f0 + (coat_target_f0 - dry_f0) * film
        };

        let target_wet_rough = (0.045 + 0.24 * p).min(dry_rough).max(0.015);
        let effective_roughness =
            (dry_rough + (target_wet_rough - dry_rough) * film).clamp(0.015, 1.0);

        // Surface tension mats wet microfibers flat against yarns/cuticles (~86% collapse at w = 1).
        let effective_sheen = (dry_sheen * (1.0 - 0.86 * w.powf(0.8))).clamp(0.0, 1.0);

        (effective_f0, effective_roughness, effective_sheen)
    }

    /// Verify all coupled visual PBR and 3D acoustic invariants on this specification.
    pub fn validate(&self) -> Result<(), String> {
        if self.family_id.trim().is_empty() {
            return Err("material family_id must not be empty".into());
        }
        if !self.is_conductor {
            if self.metallic_factor != 0.0 {
                return Err(format!(
                    "dielectric family `{}` must have metallic_factor == 0.0, got {}",
                    self.family_id, self.metallic_factor
                ));
            }
            if !(1.30..=2.42).contains(&self.f0_ior) {
                return Err(format!(
                    "dielectric family `{}` f0_ior {} outside physical [1.30, 2.42]",
                    self.family_id, self.f0_ior
                ));
            }
            let f0 = self.normal_incidence_f0();
            if !(0.015..=0.18).contains(&f0) {
                return Err(format!(
                    "dielectric family `{}` normal-incidence F0 {f0} outside [0.015, 0.18]",
                    self.family_id
                ));
            }
        } else {
            if !(0.90..=1.0).contains(&self.metallic_factor) {
                return Err(format!(
                    "conductor/mirror family `{}` must have metallic_factor in [0.90, 1.0], got {}",
                    self.family_id, self.metallic_factor
                ));
            }
            if self.f0_ior < 5.0 || !self.f0_ior.is_finite() {
                return Err(format!(
                    "conductor/mirror family `{}` effective f0_ior {} must be finite and >= 5.0",
                    self.family_id, self.f0_ior
                ));
            }
            let f0 = self.normal_incidence_f0();
            if !(0.40..1.0).contains(&f0) {
                return Err(format!(
                    "conductor/mirror family `{}` normal-incidence F0 {f0} outside [0.40, 1.0)",
                    self.family_id
                ));
            }
        }
        let [r_lo, r_hi] = self.roughness_range;
        if !(0.01..=1.0).contains(&r_lo) || !(0.01..=1.0).contains(&r_hi) || r_lo >= r_hi {
            return Err(format!(
                "family `{}` invalid roughness_range [{r_lo}, {r_hi}]",
                self.family_id
            ));
        }
        if !(0.005..=0.98).contains(&self.sabine_absorption_mid) {
            return Err(format!(
                "family `{}` sabine_absorption_mid {} outside [0.005, 0.98]",
                self.family_id, self.sabine_absorption_mid
            ));
        }
        if !(0.005..=0.98).contains(&self.sabine_absorption_hi) {
            return Err(format!(
                "family `{}` sabine_absorption_hi {} outside [0.005, 0.98]",
                self.family_id, self.sabine_absorption_hi
            ));
        }
        if !(1.0..=60.0).contains(&self.transmission_loss_db) {
            return Err(format!(
                "family `{}` transmission_loss_db {} outside [1.0, 60.0] dB",
                self.family_id, self.transmission_loss_db
            ));
        }
        if !self.porosity_01.is_finite() || !(0.0..=1.0).contains(&self.porosity_01) {
            return Err(format!(
                "family `{}` porosity_01 {} outside [0.0, 1.0]",
                self.family_id, self.porosity_01
            ));
        }
        if !self.fuzz_sheen_01.is_finite() || !(0.0..=1.0).contains(&self.fuzz_sheen_01) {
            return Err(format!(
                "family `{}` fuzz_sheen_01 {} outside [0.0, 1.0]",
                self.family_id, self.fuzz_sheen_01
            ));
        }
        if self.is_conductor && (self.porosity_01 != 0.0 || self.fuzz_sheen_01 != 0.0) {
            return Err(format!(
                "conductor family `{}` must have porosity_01 == 0.0 and fuzz_sheen_01 == 0.0",
                self.family_id
            ));
        }
        if self.acoustic_class == AcousticClass::Glass
            && (self.porosity_01 != 0.0 || self.fuzz_sheen_01 != 0.0)
        {
            return Err(format!(
                "glass family `{}` must have porosity_01 == 0.0 and fuzz_sheen_01 == 0.0",
                self.family_id
            ));
        }
        let wet_dark = self.wet_diffuse_darkening_factor(1.0);
        if !wet_dark.is_finite() || !(0.42..=1.0).contains(&wet_dark) {
            return Err(format!(
                "family `{}` wet_diffuse_darkening_factor(1.0) {} outside [0.42, 1.0]",
                self.family_id, wet_dark
            ));
        }
        let (wet_f0, wet_rough, wet_sheen) = self.wet_specular_and_sheen(1.0);
        if !wet_f0.is_finite()
            || !wet_rough.is_finite()
            || !wet_sheen.is_finite()
            || !(0.015..=1.0).contains(&wet_rough)
            || !(0.0..=1.0).contains(&wet_sheen)
        {
            return Err(format!(
                "family `{}` invalid wet_specular_and_sheen(1.0)=({wet_f0}, {wet_rough}, {wet_sheen})",
                self.family_id
            ));
        }
        let _ = (self.acoustic_class.as_str(), self.footfall_timbre.as_str());
        Ok(())
    }

    /// Derive official UE Fab surface metadata (`recommended_tier`, `texel_band`, OpenPBR wet/sheen).
    #[allow(dead_code)]
    pub fn fab_surface_metadata(&self) -> FabSurfaceMetadata {
        FabSurfaceMetadata::from_spec(self)
    }
}

/// Serializable JSON dump produced by `art_baker dump-material-ontology`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialOntologyManifest {
    pub schema_version: u32,
    pub family_count: usize,
    pub families: Vec<PhysicalMaterialSpec>,
}

/// Dedicated semantic PBR families required across all procedural kits and GLB classifiers.
pub const REQUIRED_DEDICATED_SEMANTIC_FAMILIES: [&str; 14] = [
    "clear-glass",
    "mirror-glass",
    "emissive-optic",
    "ceramic-glaze",
    "painted-metal",
    "bare-steel",
    "brushed-aluminum",
    "copper",
    "brass",
    "oak-timber",
    "aged-wood",
    "foliage-matte",
    "soil-loam",
    "matte-polymer",
];

/// Physically derived OpenPBR `(porosity_01, fuzz_sheen_01)` per canonical material family.
///
/// Kept as a pure helper invoked by `spec(...)` so the 10-argument `spec(...)` call syntax in
/// `canonical_material_ontology()` remains 100% compatible with `tools/validate_asset_library.py`.
fn derive_openpbr_porosity_and_fuzz(
    family_id: &str,
    is_conductor: bool,
    acoustic_class: AcousticClass,
) -> (f32, f32) {
    if is_conductor || acoustic_class == AcousticClass::Glass {
        return (0.0, 0.0);
    }
    match family_id {
        // Impermeable vitrified ceramic/porcelain glazes & sealed clearcoats
        "ceramic-glaze"
        | "porcelain"
        | "v53-cream-porcelain"
        | "v53-porcelain-enamel-sign"
        | "vehicle-coat" => (0.0, 0.0),
        // Thin sealed industrial coatings & elastomers
        "painted-metal" => (0.02, 0.0),
        "matte-polymer" => (0.04, 0.0),
        "rubber" => (0.05, 0.0),
        // Dense metamorphic stone & porous architectural masonry/plaster
        "v53-dark-honed-slate" => (0.14, 0.0),
        "v53-dressed-ashlar-stone" => (0.42, 0.0),
        "concrete" => (0.46, 0.0),
        "plaster" => (0.56, 0.0),
        "brick" => (0.58, 0.0),
        // Porous structural & weathered timber + furrowed tree bark
        "v53-oiled-walnut-tray" => (0.35, 0.04),
        "oak-timber" => (0.44, 0.05),
        "aged-wood" => (0.52, 0.08),
        "rural-weathered-oak" => (0.56, 0.08),
        "v53-charred-barrel-oak" => (0.58, 0.06),
        "v53-linden-furrowed-bark" => (0.64, 0.22),
        // Organic soils, crust, cellulose prints & grain leather
        "v53-glazed-pastry-crust" => (0.36, 0.08),
        "leather" => (0.38, 0.14),
        "matte-print" => (0.48, 0.18),
        "soil-loam" => (0.70, 0.10),
        "rural-furrowed-loam" => (0.72, 0.12),
        // Woven textiles, fibrous thatch & pubescent foliage (`fuzz_sheen_01` in 0.35..=0.85)
        "foliage-leaf" => (0.18, 0.42),
        "v53-linden-leaf-cluster" => (0.22, 0.50),
        "foliage-matte" => (0.24, 0.56),
        "rural-golden-straw" => (0.62, 0.58),
        "linen-fabric" => (0.68, 0.78),
        _ => match acoustic_class {
            AcousticClass::Stone => (0.35, 0.0),
            AcousticClass::Wood => (0.46, 0.06),
            AcousticClass::Velvet => (0.60, 0.55),
            AcousticClass::Glass => (0.0, 0.0),
        },
    }
}

#[allow(clippy::too_many_arguments)]
fn spec(
    family_id: &str,
    is_conductor: bool,
    metallic_factor: f32,
    roughness_range: [f32; 2],
    f0_ior: f32,
    acoustic_class: AcousticClass,
    sabine_absorption_mid: f32,
    sabine_absorption_hi: f32,
    transmission_loss_db: f32,
    footfall_timbre: FootfallTimbre,
) -> PhysicalMaterialSpec {
    let (porosity_01, fuzz_sheen_01) =
        derive_openpbr_porosity_and_fuzz(family_id, is_conductor, acoustic_class);
    PhysicalMaterialSpec {
        family_id: family_id.to_string(),
        is_conductor,
        metallic_factor,
        roughness_range,
        f0_ior,
        acoustic_class,
        sabine_absorption_mid,
        sabine_absorption_hi,
        transmission_loss_db,
        footfall_timbre,
        porosity_01,
        fuzz_sheen_01,
    }
}

/// Return the canonical unified visual-acoustic material ontology sorted by `family_id`.
pub fn canonical_material_ontology() -> Vec<PhysicalMaterialSpec> {
    let mut entries = vec![
        spec(
            "aged-wood",
            false,
            0.0,
            [0.68, 0.88],
            1.52,
            AcousticClass::Wood,
            0.16,
            0.22,
            14.5,
            FootfallTimbre::Wood,
        ),
        spec(
            "bare-steel",
            true,
            1.0,
            [0.32, 0.54],
            7.10,
            AcousticClass::Stone,
            0.03,
            0.04,
            28.0,
            FootfallTimbre::Metal,
        ),
        spec(
            "brass",
            true,
            1.0,
            [0.24, 0.44],
            16.50,
            AcousticClass::Stone,
            0.03,
            0.04,
            29.0,
            FootfallTimbre::Metal,
        ),
        spec(
            "brick",
            false,
            0.0,
            [0.74, 0.94],
            1.54,
            AcousticClass::Stone,
            0.04,
            0.06,
            26.0,
            FootfallTimbre::Paved,
        ),
        spec(
            "brushed-aluminum",
            true,
            1.0,
            [0.20, 0.40],
            42.00,
            AcousticClass::Stone,
            0.04,
            0.05,
            23.0,
            FootfallTimbre::Metal,
        ),
        spec(
            "ceramic-glaze",
            false,
            0.0,
            [0.14, 0.24],
            1.54,
            AcousticClass::Stone,
            0.02,
            0.03,
            25.0,
            FootfallTimbre::Ceramic,
        ),
        spec(
            "clear-glass",
            false,
            0.0,
            [0.04, 0.09],
            1.52,
            AcousticClass::Glass,
            0.07,
            0.05,
            18.0,
            FootfallTimbre::Ceramic,
        ),
        spec(
            "concrete",
            false,
            0.0,
            [0.78, 0.94],
            1.55,
            AcousticClass::Stone,
            0.04,
            0.06,
            28.0,
            FootfallTimbre::Paved,
        ),
        spec(
            "copper",
            true,
            1.0,
            [0.28, 0.48],
            14.00,
            AcousticClass::Stone,
            0.03,
            0.04,
            28.5,
            FootfallTimbre::Metal,
        ),
        spec(
            "emissive-optic",
            false,
            0.0,
            [0.08, 0.18],
            1.51,
            AcousticClass::Glass,
            0.07,
            0.05,
            17.5,
            FootfallTimbre::Ceramic,
        ),
        spec(
            "foliage-leaf",
            false,
            0.0,
            [0.52, 0.74],
            1.44,
            AcousticClass::Velvet,
            0.46,
            0.64,
            4.5,
            FootfallTimbre::Earth,
        ),
        spec(
            "foliage-matte",
            false,
            0.0,
            [0.66, 0.82],
            1.43,
            AcousticClass::Velvet,
            0.48,
            0.66,
            4.5,
            FootfallTimbre::Earth,
        ),
        spec(
            "leather",
            false,
            0.0,
            [0.48, 0.68],
            1.48,
            AcousticClass::Velvet,
            0.38,
            0.52,
            10.5,
            FootfallTimbre::Carpet,
        ),
        spec(
            "linen-fabric",
            false,
            0.0,
            [0.82, 0.96],
            1.46,
            AcousticClass::Velvet,
            0.62,
            0.78,
            7.5,
            FootfallTimbre::Carpet,
        ),
        spec(
            "matte-polymer",
            false,
            0.0,
            [0.54, 0.70],
            1.49,
            AcousticClass::Wood,
            0.12,
            0.16,
            14.0,
            FootfallTimbre::Carpet,
        ),
        spec(
            "matte-print",
            false,
            0.0,
            [0.68, 0.86],
            1.47,
            AcousticClass::Velvet,
            0.34,
            0.48,
            8.5,
            FootfallTimbre::Carpet,
        ),
        spec(
            "mirror-glass",
            true,
            0.95,
            [0.015, 0.04],
            78.00,
            AcousticClass::Glass,
            0.06,
            0.04,
            19.0,
            FootfallTimbre::Ceramic,
        ),
        spec(
            "oak-timber",
            false,
            0.0,
            [0.54, 0.74],
            1.53,
            AcousticClass::Wood,
            0.14,
            0.19,
            15.5,
            FootfallTimbre::Wood,
        ),
        spec(
            "painted-metal",
            false,
            0.0,
            [0.38, 0.56],
            1.50,
            AcousticClass::Stone,
            0.05,
            0.06,
            22.5,
            FootfallTimbre::Metal,
        ),
        spec(
            "plaster",
            false,
            0.0,
            [0.70, 0.88],
            1.52,
            AcousticClass::Stone,
            0.05,
            0.07,
            21.0,
            FootfallTimbre::Paved,
        ),
        spec(
            "porcelain",
            false,
            0.0,
            [0.16, 0.26],
            1.54,
            AcousticClass::Stone,
            0.02,
            0.03,
            25.5,
            FootfallTimbre::Ceramic,
        ),
        spec(
            "rubber",
            false,
            0.0,
            [0.78, 0.96],
            1.52,
            AcousticClass::Wood,
            0.18,
            0.26,
            16.5,
            FootfallTimbre::Carpet,
        ),
        spec(
            "rural-fluted-steel",
            true,
            1.0,
            [0.34, 0.58],
            7.40,
            AcousticClass::Stone,
            0.05,
            0.06,
            22.0,
            FootfallTimbre::Metal,
        ),
        spec(
            "rural-furrowed-loam",
            false,
            0.0,
            [0.86, 0.98],
            1.40,
            AcousticClass::Velvet,
            0.58,
            0.74,
            19.5,
            FootfallTimbre::Earth,
        ),
        spec(
            "rural-golden-straw",
            false,
            0.0,
            [0.76, 0.94],
            1.45,
            AcousticClass::Velvet,
            0.64,
            0.80,
            6.5,
            FootfallTimbre::Earth,
        ),
        spec(
            "rural-patinated-zinc",
            true,
            0.95,
            [0.38, 0.62],
            11.50,
            AcousticClass::Stone,
            0.04,
            0.05,
            24.0,
            FootfallTimbre::Metal,
        ),
        spec(
            "rural-weathered-oak",
            false,
            0.0,
            [0.72, 0.92],
            1.52,
            AcousticClass::Wood,
            0.17,
            0.23,
            14.0,
            FootfallTimbre::Wood,
        ),
        spec(
            "soil-loam",
            false,
            0.0,
            [0.86, 0.98],
            1.40,
            AcousticClass::Velvet,
            0.55,
            0.72,
            19.0,
            FootfallTimbre::Earth,
        ),
        spec(
            "v53-amber-fluted-glass",
            false,
            0.0,
            [0.06, 0.16],
            1.53,
            AcousticClass::Glass,
            0.08,
            0.06,
            18.5,
            FootfallTimbre::Ceramic,
        ),
        spec(
            "v53-anodized-hvac-louver",
            true,
            0.92,
            [0.28, 0.48],
            24.00,
            AcousticClass::Stone,
            0.06,
            0.08,
            20.5,
            FootfallTimbre::Metal,
        ),
        spec(
            "v53-charred-barrel-oak",
            false,
            0.0,
            [0.62, 0.86],
            1.51,
            AcousticClass::Wood,
            0.18,
            0.24,
            15.0,
            FootfallTimbre::Wood,
        ),
        spec(
            "v53-cream-porcelain",
            false,
            0.0,
            [0.15, 0.26],
            1.54,
            AcousticClass::Stone,
            0.02,
            0.03,
            25.5,
            FootfallTimbre::Ceramic,
        ),
        spec(
            "v53-dark-honed-slate",
            false,
            0.0,
            [0.38, 0.60],
            1.57,
            AcousticClass::Stone,
            0.02,
            0.03,
            29.5,
            FootfallTimbre::Paved,
        ),
        spec(
            "v53-dressed-ashlar-stone",
            false,
            0.0,
            [0.68, 0.88],
            1.56,
            AcousticClass::Stone,
            0.03,
            0.05,
            30.0,
            FootfallTimbre::Paved,
        ),
        spec(
            "v53-glazed-pastry-crust",
            false,
            0.0,
            [0.34, 0.62],
            1.48,
            AcousticClass::Velvet,
            0.44,
            0.58,
            6.0,
            FootfallTimbre::Carpet,
        ),
        spec(
            "v53-hammered-copper",
            true,
            0.96,
            [0.24, 0.46],
            14.50,
            AcousticClass::Stone,
            0.04,
            0.05,
            27.5,
            FootfallTimbre::Metal,
        ),
        spec(
            "v53-linden-furrowed-bark",
            false,
            0.0,
            [0.80, 0.96],
            1.48,
            AcousticClass::Wood,
            0.22,
            0.30,
            13.5,
            FootfallTimbre::Wood,
        ),
        spec(
            "v53-linden-leaf-cluster",
            false,
            0.0,
            [0.56, 0.78],
            1.44,
            AcousticClass::Velvet,
            0.52,
            0.70,
            5.0,
            FootfallTimbre::Earth,
        ),
        spec(
            "v53-oiled-walnut-tray",
            false,
            0.0,
            [0.36, 0.56],
            1.54,
            AcousticClass::Wood,
            0.12,
            0.16,
            16.0,
            FootfallTimbre::Wood,
        ),
        spec(
            "v53-porcelain-enamel-sign",
            false,
            0.0,
            [0.14, 0.25],
            1.55,
            AcousticClass::Stone,
            0.03,
            0.04,
            23.5,
            FootfallTimbre::Metal,
        ),
        spec(
            "vehicle-coat",
            false,
            0.0,
            [0.08, 0.28],
            1.51,
            AcousticClass::Stone,
            0.05,
            0.06,
            21.5,
            FootfallTimbre::Metal,
        ),
    ];
    entries.sort_by(|a, b| a.family_id.cmp(&b.family_id));
    entries
}

/// Build an indexed map `family_id -> PhysicalMaterialSpec`, validating all physical invariants.
pub fn canonical_material_ontology_map() -> Result<BTreeMap<String, PhysicalMaterialSpec>, String> {
    let list = canonical_material_ontology();
    let mut map = BTreeMap::new();
    for entry in list {
        entry.validate()?;
        if map.insert(entry.family_id.clone(), entry).is_some() {
            return Err("duplicate family_id in canonical_material_ontology".into());
        }
    }
    for req in REQUIRED_DEDICATED_SEMANTIC_FAMILIES {
        if !map.contains_key(req) {
            return Err(format!(
                "missing required dedicated semantic family `{req}` in ontology"
            ));
        }
    }
    Ok(map)
}

/// Look up a validated `PhysicalMaterialSpec` by `family_id`.
pub fn lookup_material_spec(family_id: &str) -> Result<PhysicalMaterialSpec, String> {
    let map = canonical_material_ontology_map()?;
    map.get(family_id)
        .cloned()
        .ok_or_else(|| format!("unknown material ontology family `{family_id}`"))
}

/// Build the validated `MaterialOntologyManifest` for CLI JSON export or parity auditing.
pub fn build_ontology_manifest() -> Result<MaterialOntologyManifest, String> {
    let map = canonical_material_ontology_map()?;
    let families: Vec<PhysicalMaterialSpec> = map.into_values().collect();
    Ok(MaterialOntologyManifest {
        schema_version: 1,
        family_count: families.len(),
        families,
    })
}

/// Discover all non-hash (`!char_*` and `!emb_*`) `shared_pbr` family stems inside `shared_pbr_dir`.
pub fn discover_shared_pbr_families(shared_pbr_dir: &Path) -> Result<BTreeSet<String>, String> {
    let entries = fs::read_dir(shared_pbr_dir).map_err(|e| {
        format!(
            "failed to read shared_pbr dir {}: {e}",
            shared_pbr_dir.display()
        )
    })?;
    let suffixes = [
        "-Diffuse.ktx2",
        "-nor_gl.ktx2",
        "-normal.ktx2",
        "-arm.ktx2",
        "-depth.ktx2",
        "-bark.ktx2",
        "-spray.ktx2",
    ];
    let mut stems = BTreeSet::new();
    for item in entries {
        let path = item.map_err(|e| format!("dir entry error: {e}"))?.path();
        if path.extension().and_then(|s| s.to_str()) != Some("ktx2") {
            continue;
        }
        let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if fname.starts_with("char_") || fname.starts_with("emb_") {
            continue;
        }
        let mut matched = None;
        for suf in suffixes {
            if let Some(stem) = fname.strip_suffix(suf) {
                matched = Some(stem.to_string());
                break;
            }
        }
        if let Some(stem) = matched {
            stems.insert(stem);
        }
    }
    Ok(stems)
}

/// Verify bidirectional parity between `canonical_material_ontology()` and `assets/kits/shared_pbr`.
pub fn verify_shared_pbr_directory_parity(shared_pbr_dir: &Path) -> Result<usize, String> {
    let map = canonical_material_ontology_map()?;
    let on_disk = discover_shared_pbr_families(shared_pbr_dir)?;
    let missing_in_ontology: Vec<String> = on_disk
        .iter()
        .filter(|fam| !map.contains_key(*fam))
        .cloned()
        .collect();
    if !missing_in_ontology.is_empty() {
        return Err(format!(
            "shared_pbr families missing from ontology: {missing_in_ontology:?}"
        ));
    }
    let missing_on_disk: Vec<String> = map
        .keys()
        .filter(|fam| !on_disk.contains(*fam))
        .cloned()
        .collect();
    if !missing_on_disk.is_empty() {
        return Err(format!(
            "ontology families missing from shared_pbr dir: {missing_on_disk:?}"
        ));
    }
    Ok(map.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn ontology_enforces_visual_pbr_and_acoustic_invariants() {
        let manifest = build_ontology_manifest().expect("valid canonical ontology");
        assert!(
            manifest.family_count >= 41,
            "expected >= 41 shared_pbr families, got {}",
            manifest.family_count
        );
        for spec in &manifest.families {
            spec.validate().expect("entry validates");
            let f0 = spec.normal_incidence_f0();
            if spec.is_conductor {
                assert!(
                    (0.90..=1.0).contains(&spec.metallic_factor),
                    "{} conductor metallic {}",
                    spec.family_id,
                    spec.metallic_factor
                );
                assert!(
                    (0.45..1.0).contains(&f0),
                    "{} conductor F0 {}",
                    spec.family_id,
                    f0
                );
            } else {
                assert_eq!(
                    spec.metallic_factor, 0.0,
                    "{} dielectric metallic must be strictly 0.0",
                    spec.family_id
                );
                assert!(
                    (0.015..=0.10).contains(&f0),
                    "{} dielectric F0 {}",
                    spec.family_id,
                    f0
                );
            }
            assert!(matches!(
                spec.acoustic_class.as_str(),
                "stone" | "wood" | "velvet" | "glass"
            ));
        }

        // Verify JSON roundtrip preserves exact fields and lowercase acoustic/footfall tags
        let json = serde_json::to_string_pretty(&manifest).expect("serialize ontology");
        let parsed: MaterialOntologyManifest =
            serde_json::from_str(&json).expect("deserialize ontology");
        assert_eq!(parsed, manifest);
    }

    #[test]
    fn ontology_matches_live_shared_pbr_directory_and_dedicated_semantic_families() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let shared_pbr_dir = manifest_dir.join("../../assets/kits/shared_pbr");
        let count =
            verify_shared_pbr_directory_parity(&shared_pbr_dir).expect("100% shared_pbr parity");
        assert!(count >= 41);

        let painted = lookup_material_spec("painted-metal").expect("painted-metal");
        assert!(!painted.is_conductor);
        assert_eq!(painted.metallic_factor, 0.0);

        let mirror = lookup_material_spec("mirror-glass").expect("mirror-glass");
        assert!(mirror.is_conductor);
        assert!(mirror.metallic_factor >= 0.90);
        assert_eq!(mirror.acoustic_class, AcousticClass::Glass);

        let clear = lookup_material_spec("clear-glass").expect("clear-glass");
        assert!(!clear.is_conductor);
        assert_eq!(clear.metallic_factor, 0.0);
        assert_eq!(clear.acoustic_class, AcousticClass::Glass);
    }

    #[test]
    fn p18_openpbr_wet_porosity_and_fuzz_sheen_physics_holds_across_all_41_families() {
        let manifest = build_ontology_manifest().expect("valid ontology manifest");
        assert_eq!(
            manifest.family_count, 41,
            "expected all 41 canonical material families"
        );

        for spec in &manifest.families {
            spec.validate()
                .expect("family validates with OpenPBR fields");
            assert!((0.0..=1.0).contains(&spec.porosity_01));
            assert!((0.0..=1.0).contains(&spec.fuzz_sheen_01));

            // Metals, glass, and vitrified glazes must be strictly non-porous with zero fuzz sheen.
            if spec.is_conductor
                || spec.acoustic_class == AcousticClass::Glass
                || matches!(
                    spec.family_id.as_str(),
                    "ceramic-glaze"
                        | "porcelain"
                        | "v53-cream-porcelain"
                        | "v53-porcelain-enamel-sign"
                        | "vehicle-coat"
                )
            {
                assert_eq!(
                    spec.porosity_01, 0.0,
                    "{} must have zero porosity",
                    spec.family_id
                );
                assert_eq!(
                    spec.fuzz_sheen_01, 0.0,
                    "{} must have zero fuzz_sheen_01",
                    spec.family_id
                );
                assert_eq!(
                    spec.wet_diffuse_darkening_factor(1.0),
                    1.0,
                    "{} non-porous family must not darken diffuse via pore absorption",
                    spec.family_id
                );
            }

            // Hard architectural stone/masonry/metal must carry zero microfiber fuzz sheen.
            if matches!(
                spec.family_id.as_str(),
                "brick"
                    | "concrete"
                    | "plaster"
                    | "v53-dark-honed-slate"
                    | "v53-dressed-ashlar-stone"
            ) {
                assert_eq!(
                    spec.fuzz_sheen_01, 0.0,
                    "hard mineral {} must have zero fuzz sheen",
                    spec.family_id
                );
            }

            // Porous brick, timber, soil, and woven linen must sit in [0.35, 0.72].
            if matches!(
                spec.family_id.as_str(),
                "brick"
                    | "oak-timber"
                    | "aged-wood"
                    | "rural-weathered-oak"
                    | "v53-charred-barrel-oak"
                    | "v53-oiled-walnut-tray"
                    | "soil-loam"
                    | "rural-furrowed-loam"
                    | "linen-fabric"
            ) {
                assert!(
                    (0.35..=0.72).contains(&spec.porosity_01),
                    "{} porosity {} outside [0.35, 0.72]",
                    spec.family_id,
                    spec.porosity_01
                );
            }

            // Woven textiles & foliage must exhibit strong grazing fuzz/sheen in [0.35, 0.85].
            if matches!(
                spec.family_id.as_str(),
                "linen-fabric"
                    | "rural-golden-straw"
                    | "foliage-leaf"
                    | "foliage-matte"
                    | "v53-linden-leaf-cluster"
            ) {
                assert!(
                    (0.35..=0.85).contains(&spec.fuzz_sheen_01),
                    "{} fuzz_sheen_01 {} outside [0.35, 0.85]",
                    spec.family_id,
                    spec.fuzz_sheen_01
                );
            }

            // Dry baseline identity & NaN sanitization.
            assert_eq!(spec.wet_diffuse_darkening_factor(0.0), 1.0);
            assert_eq!(spec.wet_diffuse_darkening_factor(f32::NAN), 1.0);
            let (f0_dry, r_dry, s_dry) = spec.wet_specular_and_sheen(0.0);
            assert!((f0_dry - spec.normal_incidence_f0()).abs() < 1e-6);
            assert!(
                (r_dry - 0.5 * (spec.roughness_range[0] + spec.roughness_range[1])).abs() < 1e-6
            );
            assert!((s_dry - spec.fuzz_sheen_01).abs() < 1e-6);

            // Monotonic wet darkening, roughness smoothing, water-film F0, and sheen collapse.
            let mut prev_dark = 1.0_f32;
            let mut prev_rough = r_dry;
            let mut prev_sheen = s_dry;
            for step in 1..=5 {
                let w = step as f32 * 0.2;
                let dark = spec.wet_diffuse_darkening_factor(w);
                let (f0_w, r_w, s_w) = spec.wet_specular_and_sheen(w);
                assert!(dark.is_finite() && (0.42..=1.0).contains(&dark));
                assert!(f0_w.is_finite() && r_w.is_finite() && s_w.is_finite());
                assert!(
                    dark <= prev_dark + 1e-6,
                    "{} darkening non-monotonic at w={w}: {dark} > {prev_dark}",
                    spec.family_id
                );
                assert!(
                    r_w <= prev_rough + 1e-6,
                    "{} wet roughness non-monotonic at w={w}: {r_w} > {prev_rough}",
                    spec.family_id
                );
                assert!(
                    s_w <= prev_sheen + 1e-6,
                    "{} wet sheen non-monotonic at w={w}: {s_w} > {prev_sheen}",
                    spec.family_id
                );
                prev_dark = dark;
                prev_rough = r_w;
                prev_sheen = s_w;
            }

            let (f0_wet, r_wet, s_wet) = spec.wet_specular_and_sheen(1.0);
            if !spec.is_conductor {
                assert!(
                    (0.02..=0.04).contains(&f0_wet),
                    "dielectric {} wet water-film coat F0 {f0_wet} outside [0.02, 0.04]",
                    spec.family_id
                );
            } else {
                assert!(
                    f0_wet < f0_dry && f0_wet >= 0.35,
                    "conductor {} wet F0 {f0_wet} should modestly attenuate below dry {f0_dry}",
                    spec.family_id
                );
            }
            if spec.porosity_01 >= 0.35 {
                assert!(
                    spec.wet_diffuse_darkening_factor(1.0) <= 0.80,
                    "porous {} must darken noticeably at w=1.0 (got {})",
                    spec.family_id,
                    spec.wet_diffuse_darkening_factor(1.0)
                );
                assert!(
                    r_wet < r_dry * 0.65,
                    "porous {} wet meniscus should smooth roughness ({r_dry} -> {r_wet})",
                    spec.family_id
                );
            }
            if spec.fuzz_sheen_01 >= 0.35 {
                assert!(
                    s_wet <= spec.fuzz_sheen_01 * 0.20,
                    "fuzzy {} must collapse microfiber sheen >=80% when soaked ({} -> {s_wet})",
                    spec.family_id,
                    spec.fuzz_sheen_01
                );
            }
        }

        // Verify strictly additive JSON export includes porosity_01 and fuzz_sheen_01.
        let json = serde_json::to_string(&manifest).expect("serialize manifest");
        assert!(json.contains("\"porosity_01\""));
        assert!(json.contains("\"fuzz_sheen_01\""));
        let roundtrip: MaterialOntologyManifest =
            serde_json::from_str(&json).expect("deserialize manifest");
        assert_eq!(roundtrip, manifest);
    }

    #[test]
    fn p25_ue_fab_taxonomy_enums_and_surface_metadata_cover_all_41_families() {
        // 1. Quality tiers: exact UE Fab resolution ladder & LOD labels
        let tiers = [
            (FabQualityTier::Raw, 8192_u32, "Raw/Source"),
            (FabQualityTier::High, 4096_u32, "LOD0/High"),
            (FabQualityTier::Medium, 2048_u32, "LOD1/Medium"),
            (FabQualityTier::Low, 1024_u32, "LOD2-3/Low"),
        ];
        for (tier, px, label) in tiers {
            assert_eq!(tier.target_resolution_px(), px);
            assert_eq!(tier.lod_label(), label);
            assert_eq!(FabQualityTier::from_resolution_px(px), tier);
        }
        assert_eq!(FabQualityTier::from_resolution_px(512), FabQualityTier::Low);

        // 2. Asset types & collision prefixes
        assert_eq!(FabAssetType::Model3d.as_str(), "model_3d");
        assert_eq!(FabAssetType::SurfaceMaterial.as_str(), "surface_material");
        assert_eq!(FabAssetType::Foliage.as_str(), "foliage");
        assert_eq!(FabAssetType::Character.as_str(), "character");
        assert_eq!(FabAssetType::Architecture.as_str(), "architecture");
        assert_eq!(FabAssetType::Prop.as_str(), "prop");

        assert_eq!(FabCollisionKind::BoxUbx.prefix(), "UBX_");
        assert_eq!(FabCollisionKind::CapsuleUcp.prefix(), "UCP_");
        assert_eq!(FabCollisionKind::ConvexUcx.prefix(), "UCX_");

        // 3. Texel density bands (px/cm)
        assert_eq!(
            FabTexelDensityBand::HeroFirstPerson.px_per_cm_range(),
            [5.12, 10.24]
        );
        assert_eq!(
            FabTexelDensityBand::StandardThirdPerson.px_per_cm_range(),
            [2.56, 5.12]
        );
        assert_eq!(
            FabTexelDensityBand::ArchitectureTiling.px_per_cm_range(),
            [1.28, 5.12]
        );
        assert!(FabTexelDensityBand::HeroFirstPerson.contains_density(8.0));
        assert!(!FabTexelDensityBand::HeroFirstPerson.contains_density(2.0));
        assert!(FabTexelDensityBand::StandardThirdPerson.contains_density(3.84));
        assert!(FabTexelDensityBand::ArchitectureTiling.contains_density(2.0));
        assert!(!FabTexelDensityBand::ArchitectureTiling.contains_density(f32::NAN));

        // 4. Derived FabSurfaceMetadata across all 41 canonical families
        let manifest = build_ontology_manifest().expect("valid ontology manifest");
        assert_eq!(manifest.family_count, 41);

        let mut wet_sheen_count = 0usize;
        let mut non_wet_count = 0usize;
        for spec in &manifest.families {
            let meta = spec.fab_surface_metadata();
            assert_eq!(meta, FabSurfaceMetadata::from(spec));
            assert_eq!(meta.family_id, spec.family_id);
            assert!(meta.recommended_tier().target_resolution_px() >= 1024);
            let [lo, hi] = meta.texel_band().px_per_cm_range();
            assert!(lo > 0.0 && hi > lo);

            let expected_wet_sheen = spec.porosity_01 > 0.0 || spec.fuzz_sheen_01 > 0.0;
            assert_eq!(
                meta.has_openpbr_wet_sheen(),
                expected_wet_sheen,
                "{} OpenPBR wet/sheen flag mismatch",
                spec.family_id
            );
            if meta.has_openpbr_wet_sheen() {
                wet_sheen_count += 1;
            } else {
                non_wet_count += 1;
            }

            // JSON roundtrip for FabSurfaceMetadata
            let json = serde_json::to_string(&meta).expect("serialize fab metadata");
            let parsed: FabSurfaceMetadata =
                serde_json::from_str(&json).expect("deserialize fab metadata");
            assert_eq!(parsed, meta);
        }
        assert!(wet_sheen_count > 0 && non_wet_count > 0);

        // Spot-check representative families
        let linen = lookup_material_spec("linen-fabric")
            .expect("linen")
            .fab_surface_metadata();
        assert_eq!(linen.recommended_tier(), FabQualityTier::High);
        assert_eq!(linen.texel_band(), FabTexelDensityBand::HeroFirstPerson);
        assert!(linen.has_openpbr_wet_sheen());

        let brick = lookup_material_spec("brick")
            .expect("brick")
            .fab_surface_metadata();
        assert_eq!(brick.recommended_tier(), FabQualityTier::Medium);
        assert_eq!(brick.texel_band(), FabTexelDensityBand::ArchitectureTiling);
        assert_eq!(brick.preferred_collision, FabCollisionKind::BoxUbx);
        assert!(brick.has_openpbr_wet_sheen());

        let steel = lookup_material_spec("bare-steel")
            .expect("bare-steel")
            .fab_surface_metadata();
        assert!(!steel.has_openpbr_wet_sheen());

        let clear_glass = lookup_material_spec("clear-glass")
            .expect("clear-glass")
            .fab_surface_metadata();
        assert_eq!(clear_glass.recommended_tier(), FabQualityTier::Low);
        assert!(!clear_glass.has_openpbr_wet_sheen());
    }
}
