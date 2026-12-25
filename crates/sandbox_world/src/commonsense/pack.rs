//! Compiled `CommonsensePack` loader with embedded default JSON and `blake3` content stamping.
#![warn(clippy::unwrap_used)]

use super::scorer::FastMaskPred;
use super::traits::{
    ALL_ITEMS, GarmentTraits, ITEM_KIND_COUNT, MLogit, ObjectTraits, garment_key, item_index,
    item_serde_key,
};
use super::vm::{AxiomTier, CompiledPred, EvalInput, RuleExpr};
use crate::routines::atomic::ClothingState;
use crate::stock::ItemKind;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Embedded baseline rule pack (`assets/rules/commonsense_v1.json`) for zero-setup builds.
pub const DEFAULT_PACK_JSON: &str = include_str!("../../../../assets/rules/commonsense_v1.json");
/// Embedded Report 17 `v9c` modular venue variants soft-clause overlay (`13` clauses, `V9_S01..V9_S13`).
pub const MODULAR_VARIANTS_OVERLAY_JSON: &str =
    include_str!("../../../../assets/rules/overlays/modular_variants_v9c.json");
/// Embedded Wave 7 `v54` everyday SKU `ObjectTraits` overlay (`ItemKind` `71..=86`).
pub const EVERYDAY_SKUS_OVERLAY_JSON: &str =
    include_str!("../../../../assets/rules/overlays/everyday_skus_v54.json");

#[derive(Clone, Debug, Serialize, Deserialize)]
struct RawPack {
    schema_version: u32,
    pack_id: String,
    default_temperature_ml: MLogit,
    commitment_bonus_ml: MLogit,
    gbdt_clamp_ml: MLogit,
    #[serde(default)]
    items: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    garments: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    hard_axioms: Vec<RawHardAxiom>,
    #[serde(default)]
    soft_clauses: Vec<RawSoftClause>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct RawOverlay {
    schema_version: u32,
    overlay_id: String,
    extends_pack: Option<String>,
    #[serde(default)]
    items: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    garments: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    hard_axioms: Vec<RawHardAxiom>,
    #[serde(default)]
    soft_clauses: Vec<RawSoftClause>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct RawHardAxiom {
    id: String,
    tier: AxiomTier,
    forbid: RuleExpr,
    #[serde(default)]
    repairs: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct RawSoftClause {
    id: String,
    when: RuleExpr,
    weight_ml: MLogit,
}

#[derive(Clone, Debug)]
pub struct CompiledHardAxiom {
    pub index: u16,
    pub id: String,
    pub tier: AxiomTier,
    pub forbid: CompiledPred,
    pub fast_forbid: Option<FastMaskPred>,
    pub repairs: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct CompiledSoftClause {
    pub index: u16,
    pub id: String,
    pub when: CompiledPred,
    pub fast_when: Option<FastMaskPred>,
    pub weight_ml: MLogit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClauseHit {
    pub clause_idx: u16,
    pub delta_ml: MLogit,
}

/// Stack-allocated explainability summary matching Report 12 §5.5 (`Copy`, zero heap allocation).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DecisionTrace {
    pub pack_hash_prefix: u64,
    pub violated_count: u8,
    pub violated_axioms: [u16; 4],
    pub soft_energy_ml: MLogit,
    pub clause_hit_count: u8,
    pub top_clauses: [ClauseHit; 4],
}

impl DecisionTrace {
    pub const fn is_valid(&self) -> bool {
        self.violated_count == 0
    }
}

/// Immutable compiled rule diagram ready for lock-free concurrent read across `rayon` threads.
#[derive(Clone, Debug)]
pub struct CompiledDiagram {
    pub schema_version: u32,
    pub pack_id: String,
    pub hash_prefix: u64,
    pub default_temperature_ml: MLogit,
    pub commitment_bonus_ml: MLogit,
    pub gbdt_clamp_ml: MLogit,
    items: FxHashMap<String, ObjectTraits>,
    item_lut: [ObjectTraits; ITEM_KIND_COUNT],
    garments: FxHashMap<String, GarmentTraits>,
    pub hard_axioms: Vec<CompiledHardAxiom>,
    pub soft_clauses: Vec<CompiledSoftClause>,
}

impl CompiledDiagram {
    /// Compile and validate a JSON commonsense pack with deterministic `blake3` prefix stamp.
    pub fn from_json_str(raw_json: &str) -> Result<Self, String> {
        Self::from_json_with_overlays(raw_json, &[])
    }

    /// Compile the embedded baseline pack merged in-memory with `modular_variants_v9c.json` (`v45`).
    pub fn with_modular_variants_overlay() -> Result<Self, String> {
        Self::from_json_with_overlays(DEFAULT_PACK_JSON, &[MODULAR_VARIANTS_OVERLAY_JSON])
    }

    /// Compile the embedded baseline pack merged in-memory with `everyday_skus_v54.json` (`v54`),
    /// populating `ObjectTraits` for `ItemKind` `71..=86` without mutating frozen `commonsense_v1.json`.
    pub fn with_everyday_skus_overlay() -> Result<Self, String> {
        Self::from_json_with_overlays(
            DEFAULT_PACK_JSON,
            &[MODULAR_VARIANTS_OVERLAY_JSON, EVERYDAY_SKUS_OVERLAY_JSON],
        )
    }

    /// Compile a base JSON commonsense pack merged in-memory with zero or more optional overlay
    /// JSON payloads (such as `assets/rules/overlays/modular_variants_v9c.json`), leaving the
    /// frozen base pack untouched while stamping a combined deterministic `blake3` prefix.
    pub fn from_json_with_overlays(base_json: &str, overlays: &[&str]) -> Result<Self, String> {
        let mut raw: RawPack =
            serde_json::from_str(base_json).map_err(|e| format!("parse commonsense pack: {e}"))?;
        if raw.schema_version != 1 {
            return Err(format!(
                "unsupported commonsense schema_version {}",
                raw.schema_version
            ));
        }
        let mut hasher = blake3::Hasher::new();
        hasher.update(base_json.as_bytes());
        for (oi, ov_json) in overlays.iter().enumerate() {
            let ov: RawOverlay = serde_json::from_str(ov_json)
                .map_err(|e| format!("parse commonsense overlay #{oi}: {e}"))?;
            if ov.schema_version != 1 {
                return Err(format!(
                    "unsupported commonsense overlay '{}' schema_version {}",
                    ov.overlay_id, ov.schema_version
                ));
            }
            if let Some(extends) = &ov.extends_pack
                && extends != &raw.pack_id
            {
                return Err(format!(
                    "overlay '{}' extends '{}', but base pack is '{}'",
                    ov.overlay_id, extends, raw.pack_id
                ));
            }
            hasher.update(b"\n--overlay--\n");
            hasher.update(ov_json.as_bytes());
            for (k, v) in ov.items {
                raw.items.insert(k, v);
            }
            for (k, v) in ov.garments {
                raw.garments.insert(k, v);
            }
            for ax in ov.hard_axioms {
                if let Some(slot) = raw.hard_axioms.iter_mut().find(|a| a.id == ax.id) {
                    *slot = ax;
                } else {
                    raw.hard_axioms.push(ax);
                }
            }
            for cl in ov.soft_clauses {
                if let Some(slot) = raw.soft_clauses.iter_mut().find(|c| c.id == cl.id) {
                    *slot = cl;
                } else {
                    raw.soft_clauses.push(cl);
                }
            }
        }
        let digest = hasher.finalize();
        let mut prefix_bytes = [0u8; 8];
        prefix_bytes.copy_from_slice(&digest.as_bytes()[..8]);
        let hash_prefix = u64::from_le_bytes(prefix_bytes);

        let mut items = FxHashMap::default();
        for (k, flags) in raw.items {
            let mut bits = 0u64;
            for f in flags {
                bits |= ObjectTraits::from_name(&f)
                    .ok_or_else(|| format!("item '{k}': unknown ObjectTraits flag '{f}'"))?;
            }
            items.insert(k, ObjectTraits(bits));
        }

        let mut item_lut = [ObjectTraits::default(); ITEM_KIND_COUNT];
        for item in ALL_ITEMS {
            if let Some(&traits) = items.get(&item_serde_key(item)) {
                item_lut[item_index(item)] = traits;
            }
        }

        let mut garments = FxHashMap::default();
        for (k, flags) in raw.garments {
            let mut bits = 0u32;
            for f in flags {
                bits |= GarmentTraits::from_name(&f)
                    .ok_or_else(|| format!("garment '{k}': unknown GarmentTraits flag '{f}'"))?;
            }
            garments.insert(k, GarmentTraits(bits));
        }

        let mut hard_axioms = Vec::with_capacity(raw.hard_axioms.len());
        for (idx, ax) in raw.hard_axioms.into_iter().enumerate() {
            let index = u16::try_from(idx).map_err(|_| "hard_axioms count exceeds u16::MAX")?;
            hard_axioms.push(CompiledHardAxiom {
                index,
                id: ax.id,
                tier: ax.tier,
                forbid: CompiledPred::compile(&ax.forbid)?,
                fast_forbid: FastMaskPred::try_compile(&ax.forbid),
                repairs: ax.repairs,
            });
        }

        let mut soft_clauses = Vec::with_capacity(raw.soft_clauses.len());
        for (idx, cl) in raw.soft_clauses.into_iter().enumerate() {
            let index = u16::try_from(idx).map_err(|_| "soft_clauses count exceeds u16::MAX")?;
            let clamped = cl.weight_ml.clamp(-8_000, 8_000);
            soft_clauses.push(CompiledSoftClause {
                index,
                id: cl.id,
                when: CompiledPred::compile(&cl.when)?,
                fast_when: FastMaskPred::try_compile(&cl.when),
                weight_ml: clamped,
            });
        }

        Ok(Self {
            schema_version: raw.schema_version,
            pack_id: raw.pack_id,
            hash_prefix,
            default_temperature_ml: raw.default_temperature_ml,
            commitment_bonus_ml: raw.commitment_bonus_ml,
            gbdt_clamp_ml: raw.gbdt_clamp_ml,
            items,
            item_lut,
            garments,
            hard_axioms,
            soft_clauses,
        })
    }

    /// O(1) zero-allocation lookup table backed by dense `ItemKind` discriminant indexing.
    #[inline(always)]
    pub fn item_traits(&self, item: ItemKind) -> ObjectTraits {
        self.item_lut[item_index(item)]
    }

    /// Legacy `serde_json` + hash map lookup retained strictly for equivalence tests & benchmarking.
    pub fn item_traits_legacy(&self, item: ItemKind) -> ObjectTraits {
        self.items
            .get(&item_serde_key(item))
            .copied()
            .unwrap_or_default()
    }

    pub fn garment_traits(&self, clothing: ClothingState) -> GarmentTraits {
        self.garments
            .get(garment_key(clothing))
            .copied()
            .unwrap_or_default()
    }

    pub fn axiom_id(&self, idx: u16) -> &str {
        self.hard_axioms
            .get(usize::from(idx))
            .map_or("unknown", |a| a.id.as_str())
    }

    pub fn clause_id(&self, idx: u16) -> &str {
        self.soft_clauses
            .get(usize::from(idx))
            .map_or("unknown", |c| c.id.as_str())
    }

    /// Evaluate Layer 1 hard axioms and Layer 2 soft milli-logit clauses deterministically.
    ///
    /// When `input.emergency_active` is true, `AxiomTier::SocialStrict` rules are skipped while
    /// `Physical`, `Custody`, and `Spatial` axioms remain strictly enforced.
    pub fn evaluate(&self, input: &EvalInput<'_>) -> DecisionTrace {
        let mut trace = DecisionTrace {
            pack_hash_prefix: self.hash_prefix,
            ..DecisionTrace::default()
        };

        for ax in &self.hard_axioms {
            if input.emergency_active && ax.tier == AxiomTier::SocialStrict {
                continue;
            }
            if ax.forbid.eval(input) {
                let slot = usize::from(trace.violated_count);
                if slot < trace.violated_axioms.len() {
                    trace.violated_axioms[slot] = ax.index;
                }
                trace.violated_count = trace.violated_count.saturating_add(1);
            }
        }

        let mut energy: i64 = 0;
        let mut top = [ClauseHit::default(); 4];
        let mut count = 0usize;
        for cl in &self.soft_clauses {
            if cl.when.eval(input) {
                energy += i64::from(cl.weight_ml);
                let hit = ClauseHit {
                    clause_idx: cl.index,
                    delta_ml: cl.weight_ml,
                };
                if count < 4 {
                    top[count] = hit;
                    count += 1;
                } else if let Some((min_i, min_h)) = top
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, h)| h.delta_ml.unsigned_abs())
                    && hit.delta_ml.unsigned_abs() > min_h.delta_ml.unsigned_abs()
                {
                    top[min_i] = hit;
                }
            }
        }
        top[..count].sort_by(|a, b| {
            b.delta_ml
                .unsigned_abs()
                .cmp(&a.delta_ml.unsigned_abs())
                .then_with(|| a.clause_idx.cmp(&b.clause_idx))
        });
        trace.soft_energy_ml = energy.clamp(-30_000, 30_000) as MLogit;
        trace.clause_hit_count = count as u8;
        trace.top_clauses = top;
        trace
    }
}

/// Process-wide lazily compiled baseline pack (`assets/rules/commonsense_v1.json`).
pub fn default_diagram() -> &'static CompiledDiagram {
    static CELL: OnceLock<CompiledDiagram> = OnceLock::new();
    CELL.get_or_init(|| match CompiledDiagram::from_json_str(DEFAULT_PACK_JSON) {
        Ok(d) => d,
        Err(msg) => panic!("embedded commonsense_v1.json is invalid: {msg}"),
    })
}

/// Process-wide lazily compiled baseline pack + `modular_variants_v9c.json` overlay (`v45` Option 3).
pub fn modular_variants_diagram() -> &'static CompiledDiagram {
    static CELL: OnceLock<CompiledDiagram> = OnceLock::new();
    CELL.get_or_init(|| match CompiledDiagram::with_modular_variants_overlay() {
        Ok(d) => d,
        Err(msg) => panic!("embedded commonsense + modular_variants_v9c overlay is invalid: {msg}"),
    })
}

/// Process-wide lazily compiled baseline pack + `modular_variants_v9c` + `everyday_skus_v54` overlays.
pub fn everyday_skus_diagram() -> &'static CompiledDiagram {
    static CELL: OnceLock<CompiledDiagram> = OnceLock::new();
    CELL.get_or_init(|| match CompiledDiagram::with_everyday_skus_overlay() {
        Ok(d) => d,
        Err(msg) => panic!("embedded commonsense + everyday_skus_v54 overlay is invalid: {msg}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v9c_overlay_merges_cleanly_without_mutating_frozen_baseline() {
        let base = CompiledDiagram::from_json_str(DEFAULT_PACK_JSON).expect("baseline pack");
        let overlay_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/rules/overlays/modular_variants_v9c.json");
        let ov_json = std::fs::read_to_string(&overlay_path).expect("read v9c overlay json");
        let merged = CompiledDiagram::from_json_with_overlays(DEFAULT_PACK_JSON, &[&ov_json])
            .expect("compile baseline + v9c overlay");
        assert_eq!(merged.hard_axioms.len(), base.hard_axioms.len());
        assert_eq!(merged.soft_clauses.len(), base.soft_clauses.len() + 13);
        assert_ne!(merged.hash_prefix, base.hash_prefix);
        assert!(
            merged
                .soft_clauses
                .iter()
                .any(|c| c.id == "V9_S01_dress_smart_formal_bonus")
        );
    }

    #[test]
    fn v45_embedded_modular_variants_diagram_compiles_deterministically() {
        let base = default_diagram();
        let merged = modular_variants_diagram();
        assert_eq!(merged.hard_axioms.len(), base.hard_axioms.len());
        assert_eq!(merged.soft_clauses.len(), base.soft_clauses.len() + 13);
        assert_ne!(merged.hash_prefix, base.hash_prefix);
        assert!(
            merged
                .soft_clauses
                .iter()
                .any(|c| c.id == "V9_S13_late_night_youth_unaccompanied_penalty")
        );
    }

    #[test]
    fn v54_everyday_skus_overlay_populates_traits_without_touching_frozen_g3_pack() {
        let base = default_diagram();
        let merged = everyday_skus_diagram();
        assert_eq!(merged.hard_axioms.len(), base.hard_axioms.len());
        assert!(
            merged
                .item_traits(ItemKind::Umbrella)
                .has(ObjectTraits::RAIN_SHIELD)
        );
        assert!(
            merged
                .item_traits(ItemKind::ColdMedicine)
                .has(ObjectTraits::PERSONAL_HYGIENE)
        );
        assert!(
            merged
                .item_traits(ItemKind::Shampoo)
                .has(ObjectTraits::PERSONAL_HYGIENE)
        );
        assert!(
            merged
                .item_traits(ItemKind::LightBulb)
                .has(ObjectTraits::LIGHT_SOURCE)
        );
        assert!(
            merged
                .item_traits(ItemKind::PastryBox)
                .has(ObjectTraits::HANDHELD_EDIBLE)
        );
        assert!(
            merged
                .item_traits(ItemKind::CraftSoda)
                .has(ObjectTraits::COLD_BEVERAGE)
        );
        assert!(
            merged
                .item_traits(ItemKind::CastIronPan)
                .has(ObjectTraits::HEAT_HAZARD)
        );
    }
}
