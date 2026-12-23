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
}

impl PhysicalMaterialSpec {
    /// Normal-incidence Schlick Fresnel reflectance `F0 = ((n - 1) / (n + 1))^2`.
    pub fn normal_incidence_f0(&self) -> f32 {
        let ratio = (self.f0_ior - 1.0) / (self.f0_ior + 1.0);
        ratio * ratio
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
        let _ = (self.acoustic_class.as_str(), self.footfall_timbre.as_str());
        Ok(())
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
}
