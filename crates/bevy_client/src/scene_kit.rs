use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};
use worldgen::RoomKind;

#[path = "scene_kit/fixture_catalog.rs"]
pub(crate) mod fixture_catalog;
pub(crate) use fixture_catalog::{FixtureFamily, FixtureTier};

const KIT_SCHEMA_VERSION: u32 = 1;
const COASTAL: &str = include_str!("../../../assets/kits/coastal.json");
const SURVEY: &str = include_str!("../../../assets/kits/survey.json");

/// A visual role carried by terrain, structures, vegetation, or furnishing slots.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Water,
    Sand,
    Grass,
    Forest,
    Rock,
    Road,
    Floor,
    Wall,
    Door,
    Supply,
    Relay,
    Roof,
    Tree,
    Cot,
    Table,
    Chair,
    Shelf,
    Counter,
    Lamp,
    CourtyardCondenser,
    MarketCrates,
    WallPrint,
    ParlorRug,
    DiningChair,
    Armchair,
    EndTable,
    WardBed,
    OpenWardBed,
    ExamTable,
    MedicalStool,
    PrivacyTrack,
    BedsideTable,
    WardDivider,
}

impl Role {
    const ALL: [Self; 33] = [
        Self::Water,
        Self::Sand,
        Self::Grass,
        Self::Forest,
        Self::Rock,
        Self::Road,
        Self::Floor,
        Self::Wall,
        Self::Door,
        Self::Supply,
        Self::Relay,
        Self::Roof,
        Self::Tree,
        Self::Cot,
        Self::Table,
        Self::Chair,
        Self::Shelf,
        Self::Counter,
        Self::Lamp,
        Self::CourtyardCondenser,
        Self::MarketCrates,
        Self::WallPrint,
        Self::ParlorRug,
        Self::DiningChair,
        Self::Armchair,
        Self::EndTable,
        Self::WardBed,
        Self::OpenWardBed,
        Self::ExamTable,
        Self::MedicalStool,
        Self::PrivacyTrack,
        Self::BedsideTable,
        Self::WardDivider,
    ];

    fn supports_model(self) -> bool {
        matches!(
            self,
            Self::Relay
                | Self::Tree
                | Self::Cot
                | Self::Table
                | Self::Chair
                | Self::Shelf
                | Self::Counter
                | Self::Lamp
                | Self::CourtyardCondenser
                | Self::MarketCrates
                | Self::WallPrint
                | Self::ParlorRug
                | Self::DiningChair
                | Self::Armchair
                | Self::EndTable
                | Self::WardBed
                | Self::OpenWardBed
                | Self::ExamTable
                | Self::MedicalStool
                | Self::PrivacyTrack
                | Self::BedsideTable
                | Self::WardDivider
        )
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema_version: u32,
    name: String,
    styles: BTreeMap<Role, Style>,
    apartment_floors: Option<ApartmentFloors>,
    #[serde(default)]
    washable_ward_walls: bool,
}

/// A validated visual manifest. Swapping the manifest leaves the world plan unchanged.
#[derive(Clone, Debug)]
pub struct Kit {
    name: String,
    styles: BTreeMap<Role, Style>,
    apartment_floors: ApartmentFloors,
    washable_ward_walls: bool,
    pub(crate) fixture_tier: FixtureTier,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ApartmentFloors {
    circulation: [f32; 3],
    wet: [f32; 3],
    living: [f32; 3],
    sleeping: [f32; 3],
}

impl ApartmentFloors {
    fn from_floor(floor: [f32; 3]) -> Self {
        let blend = |material: [f32; 3]| {
            std::array::from_fn(|i| (floor[i] - material[i]).mul_add(0.30, material[i]))
        };
        Self {
            circulation: blend([0.37, 0.46, 0.44]),
            wet: blend([0.66, 0.68, 0.65]),
            living: blend([0.66, 0.47, 0.29]),
            sleeping: blend([0.48, 0.47, 0.43]),
        }
    }

    fn validate(self) -> Result<Self, String> {
        for (name, rgb) in [
            ("circulation", self.circulation),
            ("wet", self.wet),
            ("living", self.living),
            ("sleeping", self.sleeping),
        ] {
            validate_color(rgb, &format!("Apartment floor {name}"))?;
        }
        Ok(self)
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    pub color: [f32; 3],
    pub accent: [f32; 3],
    /// Procedural geometry dimensions in metres, with Y up.
    pub size: [f32; 3],
    #[serde(default)]
    pub variant: Variant,
    /// AssetServer path relative to assets/. The loader selects the first glTF scene.
    pub model: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Variant {
    #[default]
    Plain,
    Planked,
    Ribbed,
}

impl Kit {
    pub fn builtin(id: &str) -> Result<Self, String> {
        let json = match id {
            "coastal" => COASTAL,
            "survey" => SURVEY,
            _ => {
                return Err(format!(
                    "Unknown visual kit {id:?}. Choose coastal or survey."
                ));
            }
        };
        Self::parse(json).map_err(|error| format!("Invalid built-in visual kit {id:?}: {error}"))
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        let path = path.as_ref();
        let json = std::fs::read_to_string(path)
            .map_err(|error| format!("Cannot read visual kit {}: {error}", path.display()))?;
        Self::parse(&json)
            .map_err(|error| format!("Invalid visual kit {}: {error}", path.display()))
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn washable_ward_walls(&self) -> bool {
        self.washable_ward_walls
    }

    pub fn style(&self, role: Role) -> &Style {
        &self.styles[&role]
    }

    pub fn apartment_floor(&self, room: RoomKind) -> Option<[f32; 3]> {
        let style = self.apartment_floors;
        Some(match room {
            RoomKind::Circulation => style.circulation,
            RoomKind::Kitchen | RoomKind::Bath => style.wet,
            RoomKind::Living => style.living,
            RoomKind::Rest => style.sleeping,
            _ => return None,
        })
    }

    pub fn models(&self) -> impl Iterator<Item = (Role, &str)> {
        self.styles
            .iter()
            .filter_map(|(&role, style)| style.model.as_deref().map(|path| (role, path)))
    }

    fn parse(json: &str) -> Result<Self, String> {
        let mut manifest: Manifest =
            serde_json::from_str(json).map_err(|error| error.to_string())?;
        if manifest.schema_version != KIT_SCHEMA_VERSION {
            return Err(format!(
                "Expected schema version {KIT_SCHEMA_VERSION}, found {}",
                manifest.schema_version
            ));
        }
        let name = manifest.name.trim();
        if name.is_empty() || name.chars().any(char::is_control) {
            return Err("A visual kit needs a nonempty, single-line name".into());
        }
        // The original manifest schema predates service equipment. A kit may supply
        // either role independently; all older manifests get a matching procedural prop.
        for (role, palette, size) in [
            (Role::CourtyardCondenser, Role::Wall, [0.91, 0.84, 0.47]),
            (Role::MarketCrates, Role::Shelf, [0.68, 0.60, 0.48]),
            (Role::ParlorRug, Role::Floor, [2.70, 0.018, 1.68]),
            (Role::DiningChair, Role::Chair, [0.48, 0.94, 0.49]),
            (Role::Armchair, Role::Chair, [0.8203, 1.0229, 0.9866]),
            (Role::EndTable, Role::Table, [0.55, 0.55, 0.45]),
            (Role::WardBed, Role::Cot, [1.80, 0.98, 0.83]),
            (Role::ExamTable, Role::Cot, [1.61, 0.96, 0.72]),
            (Role::MedicalStool, Role::Chair, [0.49, 0.61, 0.49]),
            (Role::BedsideTable, Role::Table, [0.72, 0.881, 0.45]),
            (Role::WardDivider, Role::Wall, [1.67, 2.18, 0.10]),
            (Role::PrivacyTrack, Role::Wall, [1.67, 2.18, 0.10]),
            (Role::WallPrint, Role::Wall, [1.14, 0.78, 0.035]),
        ] {
            if let Some(mut fallback) = manifest.styles.get(&palette).cloned() {
                fallback.model = None;
                fallback.size = size;
                manifest.styles.entry(role).or_insert(fallback);
            }
        }
        // A replaceable kit can use its existing ward bed in shared bays.
        if let Some(ward_bed) = manifest.styles.get(&Role::WardBed).cloned() {
            manifest.styles.entry(Role::OpenWardBed).or_insert(ward_bed);
        }
        for role in Role::ALL {
            let style = manifest
                .styles
                .get(&role)
                .ok_or_else(|| format!("Missing style for {role:?}"))?;
            style.validate(role)?;
        }
        Ok(Self {
            name: name.to_owned(),
            washable_ward_walls: manifest.washable_ward_walls,
            apartment_floors: manifest.apartment_floors.map_or_else(
                || {
                    Ok(ApartmentFloors::from_floor(
                        manifest.styles[&Role::Floor].color,
                    ))
                },
                ApartmentFloors::validate,
            )?,
            styles: manifest.styles,
            fixture_tier: FixtureTier::default(),
        })
    }
}

impl Default for Kit {
    fn default() -> Self {
        Self::builtin("coastal").expect("bundled coastal visual kit must pass validation")
    }
}

impl Style {
    fn validate(&self, role: Role) -> Result<(), String> {
        let style = format!("{role:?}");
        validate_color(self.color, &style)?;
        validate_color(self.accent, &style)?;
        if self
            .size
            .iter()
            .any(|length| !length.is_finite() || *length <= 0.0 || *length > 8.0)
        {
            return Err(format!("{role:?} dimensions must be in (0, 8] metres"));
        }
        if let Some(model) = self.model.as_deref() {
            if !role.supports_model() {
                return Err(format!("{role:?} uses tile-anchored procedural geometry"));
            }
            if !valid_model_path(model) {
                return Err(format!(
                    "{role:?} model {model:?} must be an assets-relative .glb or .gltf path"
                ));
            }
        }
        Ok(())
    }
}

fn validate_color(rgb: [f32; 3], name: &str) -> Result<(), String> {
    if rgb.iter().any(|channel| !(0.0..=1.0).contains(channel)) {
        return Err(format!("{name} colors must be sRGB triples in [0, 1]"));
    }
    Ok(())
}

fn valid_model_path(model: &str) -> bool {
    matches!(
        model.rsplit_once('.').map(|(_, extension)| extension),
        Some("glb" | "gltf")
    ) && model.split('/').all(|component| {
        !component.is_empty()
            && !matches!(component, "." | "..")
            && !component.starts_with(' ')
            && !component.ends_with(['.', ' '])
            && component
                .chars()
                .all(|character| character.is_alphanumeric() || " ._-".contains(character))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn builtins_cover_the_same_roles_with_distinct_assemblies() {
        let coastal = Kit::default();
        let survey = Kit::builtin("survey").unwrap();
        assert_ne!(coastal.name(), survey.name());
        assert_ne!(
            coastal.style(Role::Wall).variant,
            survey.style(Role::Wall).variant
        );
        assert_ne!(
            coastal.style(Role::Chair).size,
            survey.style(Role::Chair).size
        );
        assert_eq!(coastal.style(Role::Lamp).model, None);
        assert_eq!(
            survey.style(Role::Lamp).model.as_deref(),
            Some("kits/models/survey-lamp.glb")
        );
        for (role, path) in [
            (
                Role::CourtyardCondenser,
                "kits/models/courtyard-condenser.glb",
            ),
            (Role::MarketCrates, "kits/models/market-crates.glb"),
            (Role::WallPrint, "kits/models/river-print.glb"),
            (Role::ParlorRug, "kits/models/marsh-rug.glb"),
        ] {
            assert_eq!(coastal.style(role).model, None);
            assert_eq!(survey.style(role).model.as_deref(), Some(path));
        }
        assert!(Kit::builtin("missing").is_err());
    }

    #[test]
    fn washable_ward_paint_is_an_explicit_manifest_choice() {
        for kit in ["survey", "coastal"] {
            assert!(Kit::builtin(kit).unwrap().washable_ward_walls());
        }
        let mut manifest: Value = serde_json::from_str(SURVEY).unwrap();
        manifest
            .as_object_mut()
            .unwrap()
            .remove("washable_ward_walls");
        assert!(
            !Kit::parse(&manifest.to_string())
                .unwrap()
                .washable_ward_walls()
        );
        manifest["washable_ward_walls"] = json!(false);
        assert!(
            !Kit::parse(&manifest.to_string())
                .unwrap()
                .washable_ward_walls()
        );
    }

    #[test]
    fn older_kits_keep_their_ward_model_in_open_bays() {
        let mut manifest: Value = serde_json::from_str(SURVEY).unwrap();
        manifest["styles"]
            .as_object_mut()
            .unwrap()
            .remove("open_ward_bed");
        manifest["styles"]["ward_bed"]["model"] = json!("kits/models/replacement.glb");
        let kit = Kit::parse(&manifest.to_string()).unwrap();
        assert_eq!(
            kit.style(Role::OpenWardBed).model.as_deref(),
            Some("kits/models/replacement.glb")
        );
    }

    #[test]
    fn user_manifest_is_loaded_from_disk() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/kits/coastal.json");
        assert_eq!(Kit::load(path).unwrap().name(), Kit::default().name());
    }

    #[test]
    fn optional_apartment_floor_finishes_keep_existing_kits_usable() {
        let mut manifest: Value = serde_json::from_str(COASTAL).unwrap();
        manifest["apartment_floors"]["wet"] = json!([0.3, 0.4, 1.3]);
        assert!(
            Kit::parse(&manifest.to_string())
                .unwrap_err()
                .contains("wet")
        );
        manifest.as_object_mut().unwrap().remove("apartment_floors");
        let original = Kit::parse(&manifest.to_string()).unwrap();
        assert_ne!(
            original.apartment_floor(RoomKind::Living),
            original.apartment_floor(RoomKind::Circulation)
        );
    }

    #[test]
    fn validates_completeness_and_geometry_before_use() {
        let original: Value = serde_json::from_str(COASTAL).unwrap();
        let mut manifest = original.clone();
        manifest["styles"].as_object_mut().unwrap().remove("grass");
        assert!(
            Kit::parse(&manifest.to_string())
                .unwrap_err()
                .contains("Grass")
        );

        let mut manifest = original.clone();
        manifest["styles"]["wall"]["color"] = json!([1.4, 0.5, 0.5]);
        assert!(
            Kit::parse(&manifest.to_string())
                .unwrap_err()
                .contains("sRGB")
        );

        let mut manifest = original.clone();
        manifest["styles"]["floor"]["size"] = json!([1.0, 0.0, 1.0]);
        assert!(
            Kit::parse(&manifest.to_string())
                .unwrap_err()
                .contains("metres")
        );

        let mut manifest = original;
        manifest["schema_version"] = json!(2);
        assert!(
            Kit::parse(&manifest.to_string())
                .unwrap_err()
                .contains("schema version")
        );
    }

    #[test]
    fn models_use_portable_local_asset_paths() {
        let mut manifest: Value = serde_json::from_str(SURVEY).unwrap();
        for path in [
            "/lamp.glb",
            "../lamp.glb",
            "kit/../lamp.glb",
            "file://lamp.glb",
            "C:/lamp.glb",
            "kit\\lamp.glb",
            "models/lamp.png",
            "models/lamp.glb#Scene0",
        ] {
            manifest["styles"]["lamp"]["model"] = json!(path);
            assert!(
                Kit::parse(&manifest.to_string()).is_err(),
                "accepted {path:?}"
            );
        }
        manifest["styles"]["lamp"]["model"] = json!("models/desk lamp.gltf");
        assert!(Kit::parse(&manifest.to_string()).is_ok());
        manifest["styles"]["wall"]["model"] = json!("models/metal wall.glb");
        assert!(Kit::parse(&manifest.to_string()).is_err());
    }
}
