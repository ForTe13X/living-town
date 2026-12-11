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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalogue {
    schema_version: u32,
    families: BTreeMap<FixtureFamily, Family>,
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
        static CATALOGUE: OnceLock<Catalogue> = OnceLock::new();
        &CATALOGUE
            .get_or_init(|| Catalogue::parse(MANIFEST).expect("bundled fixture catalogue"))
            .families[&self]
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
}
