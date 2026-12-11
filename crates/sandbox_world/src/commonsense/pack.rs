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
        let raw: RawPack =
            serde_json::from_str(raw_json).map_err(|e| format!("parse commonsense pack: {e}"))?;
        if raw.schema_version != 1 {
            return Err(format!(
                "unsupported commonsense schema_version {}",
                raw.schema_version
            ));
        }
        let digest = blake3::hash(raw_json.as_bytes());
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
