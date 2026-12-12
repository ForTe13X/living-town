//! A signed fixture has one physical contract and multiple visual scenes.

use serde::Deserialize;
use std::{collections::BTreeMap, str::FromStr, sync::OnceLock};

const MANIFEST: &str = include_str!("../../../../assets/kits/fixture_catalog.json");

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FixtureTier {
    Base,
    #[default]
    Detailed,
}

impl FromStr for FixtureTier {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "base" => Ok(Self::Base),
            "detailed" => Ok(Self::Detailed),
            _ => Err("--fixture-tier expects base or detailed"),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FixtureFamily {
    ExamPrep,
    ExamRecords,
    WorksReceivingSkid,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Support {
    pub center: [f32; 3],
    pub size: [f32; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bounds {
    min: [f32; 3],
    max: [f32; 3],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tier {
    model: String,
    max_triangles: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Family {
    bounds: Bounds,
    supports: BTreeMap<String, Support>,
    tiers: BTreeMap<FixtureTier, Tier>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
pub(crate) struct SurfaceSocket {
    pub id: String,
    pub model: String,
    pub role: String,
    pub base_min_y_m: f32,
    pub socket_y_m: f32,
    pub center_xz_m: [f32; 2],
    pub usable_half_xz_m: [f32; 2],
    pub bounds_min_m: [f32; 3],
    pub bounds_max_m: [f32; 3],
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
pub(crate) struct PropBase {
    pub id: String,
    pub model: String,
    pub tag: String,
    pub base_min_y_m: f32,
    pub height_m: f32,
    pub radius_xz_m: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalogue {
    schema_version: u32,
    families: BTreeMap<FixtureFamily, Family>,
    #[serde(default)]
    surface_sockets: Vec<SurfaceSocket>,
    #[serde(default)]
    prop_bases: Vec<PropBase>,
}

fn bundled() -> &'static Catalogue {
    static CATALOGUE: OnceLock<Catalogue> = OnceLock::new();
    CATALOGUE.get_or_init(|| Catalogue::parse(MANIFEST).expect("bundled fixture catalogue"))
}

/// Measured top-plane height in metres above `base_min_y = 0` for a catalogued support surface.
pub(crate) fn surface_socket_y(id: &str) -> Option<f32> {
    bundled()
        .surface_sockets
        .iter()
        .find(|s| s.id == id)
        .map(|s| s.socket_y_m - s.base_min_y_m)
}

/// Measured base `min_y` compensation so a tabletop/floor GLB sits strictly flush (`<= 2 mm`) on
/// `surface_y` without floating or sinking.
pub(crate) fn grounded_prop_y(surface_y: f32, model: &str) -> f32 {
    if let Some(prop) = bundled().prop_bases.iter().find(|p| p.model == model) {
        return surface_y - prop.base_min_y_m;
    }
    if let Some(surf) = bundled().surface_sockets.iter().find(|s| s.model == model) {
        return surface_y - surf.base_min_y_m;
    }
    surface_y
}

impl FixtureFamily {
    pub(crate) fn model(self, tier: FixtureTier) -> &'static str {
        &self.definition().tiers[&tier].model
    }

    pub(crate) fn stock(self) -> Support {
        self.definition().supports["stock"]
    }

    pub(crate) fn bounds(self) -> [[f32; 3]; 2] {
        let Bounds { min, max } = self.definition().bounds;
        [min, max]
    }

    fn definition(self) -> &'static Family {
        &bundled().families[&self]
    }
}

impl Catalogue {
    fn parse(src: &str) -> Result<Self, String> {
        let catalog: Self = serde_json::from_str(src).map_err(|e| e.to_string())?;
        if catalog.schema_version != 1 {
            return Err("Unsupported fixture catalogue version".into());
        }
        for key in [
            FixtureFamily::ExamPrep,
            FixtureFamily::ExamRecords,
            FixtureFamily::WorksReceivingSkid,
        ] {
            let family = catalog
                .families
                .get(&key)
                .ok_or_else(|| format!("Missing {key:?}"))?;
            let Bounds { min, max } = family.bounds;
            if min[1] != 0.0 || min.iter().zip(max).any(|(&lo, hi)| lo >= hi) {
                return Err(format!("Invalid {key:?} envelope"));
            }
            let required: &[&str] = match key {
                FixtureFamily::ExamPrep | FixtureFamily::ExamRecords => &["stock"],
                FixtureFamily::WorksReceivingSkid => &[
                    "outer_left",
                    "inner_left",
                    "centre",
                    "inner_right",
                    "outer_right",
                ],
            };
            for &name in required {
                if !family.supports.contains_key(name) {
                    return Err(format!("Missing support {name:?} for {key:?}"));
                }
            }
            for (name, support) in &family.supports {
                let [x, y, z] = support.center;
                let [w, d] = support.size;
                if w <= 0.0
                    || d <= 0.0
                    || y <= min[1]
                    || y > max[1]
                    || x - w * 0.5 < min[0] - 0.000_001
                    || x + w * 0.5 > max[0] + 0.000_001
                    || z - d * 0.5 < min[2] - 0.000_001
                    || z + d * 0.5 > max[2] + 0.000_001
                {
                    return Err(format!("Support {name:?} exceeds {key:?} envelope"));
                }
            }
            for tier in [FixtureTier::Base, FixtureTier::Detailed] {
                let asset = family
                    .tiers
                    .get(&tier)
                    .ok_or_else(|| format!("Missing {tier:?} model for {key:?}"))?;
                if !asset.model.ends_with(".glb")
                    || !super::valid_model_path(&asset.model)
                    || asset.max_triangles == 0
                {
                    return Err(format!("Invalid {tier:?} model or budget for {key:?}"));
                }
            }
        }
        for sock in &catalog.surface_sockets {
            if !sock.model.ends_with(".glb")
                || !super::valid_model_path(&sock.model)
                || !sock.socket_y_m.is_finite()
                || sock.socket_y_m <= sock.base_min_y_m
                || sock
                    .usable_half_xz_m
                    .iter()
                    .any(|&v| !v.is_finite() || v <= 0.0)
            {
                return Err(format!("Invalid surface_socket {:?}", sock.id));
            }
        }
        for prop in &catalog.prop_bases {
            if !prop.model.ends_with(".glb")
                || !super::valid_model_path(&prop.model)
                || !prop.base_min_y_m.is_finite()
                || !prop.height_m.is_finite()
                || prop.height_m <= 0.0
            {
                return Err(format!("Invalid prop_base {:?}", prop.id));
            }
        }
        Ok(catalog)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worktop_support_is_shared_between_distinct_visual_tiers() {
        let family = FixtureFamily::ExamRecords;
        assert_eq!(family.stock().center, [0.090, 0.912, -0.078]);
        assert_ne!(
            family.model(FixtureTier::Base),
            family.model(FixtureTier::Detailed)
        );
        let mut invalid: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
        invalid["families"]["exam_records"]["supports"]["stock"]["center"][0] =
            serde_json::json!(0.8);
        assert!(
            Catalogue::parse(&invalid.to_string())
                .err()
                .unwrap()
                .contains("exceeds")
        );
    }

    #[test]
    fn surface_sockets_and_prop_bases_compensate_vertical_offsets() {
        let cat = bundled();
        assert_eq!(cat.surface_sockets.len(), 8);
        assert_eq!(cat.prop_bases.len(), 13);
        let lamp_y = grounded_prop_y(0.75, "kits/models/home-activity-desk-lamp.glb");
        assert!((lamp_y - 0.738).abs() <= 0.0005);
        let trestle_h = surface_socket_y("trestle_table").expect("trestle_table socket");
        assert!((trestle_h - 0.735).abs() <= 0.001);
    }
}
