//! `P23` Proven Win #1: Christaller Tree Tensor Network (`ChristallerTtn`) and
//! Hybrid 16-Hub Ring Exact Contraction (`HybridRingTtn`) for Regional Ecology.
//!
//! # Scientific & Architectural Scope
//! - Implements **ONLY** the empirically validated exact `ChristallerTtn` and
//!   `HybridRingTtn` architectures from the Tensor Network Superiority Benchmark
//!   (`#145`), where:
//!   - Pure rooted trees (`1 Metro -> 16 Regional -> 108 Town -> 295 Village`) contract
//!     exactly in `O(N * d^2)` (`d = 4` ecological regimes) with log-domain normalization
//!     (`0` underflow/overflow across all 420 nodes, `< 1e-12` L1 error, `< 128 KB` RAM).
//!   - Loopy cross-tree regional trade/river shortcut rings (`16` hubs) contract
//!     **100% exactly** (`< 1e-12` error) via bottom-up tree elimination of all Town &
//!     Village leaves onto the `(1 + K)`-node wheel followed by exact `4x4` transfer-matrix
//!     contraction conditioned on `(root, hub_0)`.
//! - Flat 1D Matrix Product States (`MPS`) were empirically falsified in `#145`
//!   (`33x` RAM, `45x` slower, and still inaccurate on 4-tier hierarchies) and are
//!   intentionally excluded.
//! - Pure deterministic Rust (`#![forbid(unsafe_code)]`), zero external BLAS/ML
//!   dependencies, zero per-collapse heap allocations on rings with `K <= 32`.

#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::mem::size_of;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use worldgen::Point;
use worldgen::region::{
    REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH, Settlement, SettlementKind,
};
use worldgen::regional::RegionalWorld;

use crate::pseudo_survey::{SurveyMacroCell, SurveyTransect};
use crate::xar_contracts::{
    ContractKind, ContractViolation, Xar, checked_conservation_balance, verify_ensures,
    verify_finite_range, verify_requires, wrapping_hash_combine64, wrapping_hash_mix64,
};

/// Canonical 8-byte magic tag for serialized Christaller TTN records.
pub const TTN_MAGIC: [u8; 8] = *b"SLTTN001";
/// Current schema version of [`ChristallerTtn`] and [`HybridRingTtn`].
pub const TTN_SCHEMA_VERSION: u32 = 1;
/// Local Hilbert / state-space dimension (`d = 4`: Boom, Normal, Depleted, Stressed).
pub const ECOLOGICAL_REGIME_COUNT: usize = 4;
/// Canonical regional Christaller settlement count (`1 + 16 + 108 + 295`).
pub const CHRISTALLER_DEFAULT_NODES: usize = 420;
/// Canonical regional trade/river ring hub count (`16` regional centers).
pub const CHRISTALLER_DEFAULT_REGIONAL_HUBS: usize = 16;
/// Strict resident memory budget (`128 KB`) for the full 420-settlement regional TTN.
pub const TTN_MAX_MEMORY_BUDGET_BYTES: usize = 128 * 1024;

/// Conditional `P21` inverse-CDF arrival hazard rate multipliers per [`EcologicalRegime`].
pub const ECOLOGICAL_ARRIVAL_RATE_MULTIPLIERS: [f64; ECOLOGICAL_REGIME_COUNT] =
    [1.45, 1.00, 0.62, 0.35];

/// Canonical log-potential coupling template `M[parent_state][child_state]` along Christaller
/// parent-to-child hierarchy edges (`exp(J * M)`).
pub const CHRISTALLER_LOG_COUPLING_TEMPLATE: [[f64; ECOLOGICAL_REGIME_COUNT];
    ECOLOGICAL_REGIME_COUNT] = [
    [1.15, 0.30, -0.55, -0.95], // Parent Boom
    [0.25, 0.90, 0.15, -0.45],  // Parent Normal
    [-0.45, 0.10, 1.05, 0.45],  // Parent Depleted
    [-0.90, -0.40, 0.50, 1.25], // Parent Stressed
];

/// Symmetric assortative log-potential template `M[u_state][v_state]` along regional trade/river
/// ring shortcuts connecting neighboring regional hubs.
pub const RING_TRADE_LOG_COUPLING_TEMPLATE: [[f64; ECOLOGICAL_REGIME_COUNT];
    ECOLOGICAL_REGIME_COUNT] = [
    [1.10, 0.28, -0.48, -0.88],
    [0.28, 0.88, 0.16, -0.40],
    [-0.48, 0.16, 1.00, 0.46],
    [-0.88, -0.40, 0.46, 1.18],
];

const NO_INTERNAL_SLOT: u32 = u32::MAX;
const NO_RING_POS: u16 = u16::MAX;
const STACK_RING_MAX: usize = 32;
const CAVITY_DIV_FLOOR: f64 = 1e-100;
const D_SEP_PRUNE_EPS: f64 = 1e-15;
const LOG_WEIGHT_CLAMP: f64 = 60.0;

/// Discrete regional ecological regime (`d = 4`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EcologicalRegime {
    Boom = 0,
    Normal = 1,
    Depleted = 2,
    Stressed = 3,
}

impl EcologicalRegime {
    /// Ordered array of all four ecological regimes matching their numeric index.
    pub const ALL: [Self; ECOLOGICAL_REGIME_COUNT] =
        [Self::Boom, Self::Normal, Self::Depleted, Self::Stressed];

    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    pub const fn from_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(Self::Boom),
            1 => Some(Self::Normal),
            2 => Some(Self::Depleted),
            3 => Some(Self::Stressed),
            _ => None,
        }
    }

    /// Multiplicative hazard modulation applied to `P21` inverse-CDF arrival clocks.
    #[inline]
    pub const fn arrival_rate_multiplier(self) -> f64 {
        ECOLOGICAL_ARRIVAL_RATE_MULTIPLIERS[self as usize]
    }

    /// Normalized `[0, 1]` habitat prosperity score used to guide entangled border migrations.
    #[inline]
    pub const fn prosperity_score(self) -> f64 {
        match self {
            Self::Boom => 1.00,
            Self::Normal => 0.72,
            Self::Depleted => 0.36,
            Self::Stressed => 0.12,
        }
    }

    /// Infer the MAP ecological regime and a well-conditioned soft likelihood vector from a
    /// wilderness chunk's live forage saturation, fauna biomass saturation, and forensic scar
    /// stress ratios.
    pub fn infer_from_chunk_ratios(
        forage_ratio: f64,
        fauna_ratio: f64,
        scar_stress: f64,
    ) -> (Self, [f64; ECOLOGICAL_REGIME_COUNT]) {
        let f = if forage_ratio.is_finite() {
            forage_ratio.clamp(0.0, 1.5)
        } else {
            0.5
        };
        let a = if fauna_ratio.is_finite() {
            fauna_ratio.clamp(0.0, 1.5)
        } else {
            0.5
        };
        let s = if scar_stress.is_finite() {
            scar_stress.clamp(0.0, 1.5)
        } else {
            0.0
        };

        // Composite ecological health in [-0.5, 1.5]: high forage/fauna + low scar => Boom;
        // high scar disturbance => Stressed; low biomass without severe scarring => Depleted.
        let vitality = (0.55 * f + 0.45 * a).clamp(0.0, 1.5);
        let net_health = vitality - 0.55 * s;

        let raw_scores = [
            // Boom: strong vitality and low scar disturbance.
            -2.4 * (vitality - 1.05).powi(2) - 2.2 * s.powi(2),
            // Normal: balanced vitality with mild disturbance.
            -2.2 * (vitality - 0.65).powi(2) - 1.4 * (s - 0.18).powi(2),
            // Depleted: low vitality with low-to-moderate scar disturbance.
            -2.4 * (vitality - 0.22).powi(2) - 1.0 * (s - 0.32).powi(2),
            // Stressed: high scar disturbance or severely depressed net health.
            -1.8 * (s - 0.90).powi(2) - 1.4 * (net_health + 0.10).powi(2),
        ];

        let max_s = raw_scores.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let mut likelihood = [0.0_f64; ECOLOGICAL_REGIME_COUNT];
        let mut best_idx = 1_usize;
        let mut best_val = -1.0_f64;
        for i in 0..ECOLOGICAL_REGIME_COUNT {
            // Soft floor `0.12` prevents a single 24x24 m chunk from zero-locking an entire town.
            let v = (0.12 + 0.88 * (raw_scores[i] - max_s).exp()).clamp(0.12, 1.0);
            likelihood[i] = v;
            if v > best_val {
                best_val = v;
                best_idx = i;
            }
        }
        let regime = Self::from_index(best_idx).unwrap_or(Self::Normal);
        (regime, likelihood)
    }
}

/// Strongly typed zero-based node identifier inside a [`ChristallerTtn`] or [`HybridRingTtn`].
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct TtnNodeId(pub u32);

impl TtnNodeId {
    #[inline]
    pub const fn new(id: u32) -> Self {
        Self(id)
    }

    #[inline]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// `4 x 4` positive transfer matrix coupling two adjacent settlements in a tensor network.
///
/// For tree edges `(parent -> child)`, `weights[parent_state][child_state]` scores the joint
/// compatibility of `(x_parent, x_child)`. For ring edges `(h_k -> h_{k+1})`,
/// `weights[state_k][state_next]` scores the joint compatibility across the regional trade/river
/// corridor.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TtnEdgeCoupling {
    pub weights: [[f64; ECOLOGICAL_REGIME_COUNT]; ECOLOGICAL_REGIME_COUNT],
}

impl TtnEdgeCoupling {
    /// Construct a validated non-negative `4 x 4` transfer matrix.
    pub fn new(
        weights: [[f64; ECOLOGICAL_REGIME_COUNT]; ECOLOGICAL_REGIME_COUNT],
    ) -> Result<Self, ContractViolation> {
        let mut total = 0.0_f64;
        for row in &weights {
            for &v in row {
                verify_requires(
                    "req_ttn_coupling_finite_non_neg",
                    v.is_finite() && v >= 0.0,
                    "TtnEdgeCoupling entries must be finite and non-negative",
                )?;
                total += v;
            }
        }
        verify_requires(
            "req_ttn_coupling_positive_mass",
            total > 0.0,
            "TtnEdgeCoupling matrix must have strictly positive total weight",
        )?;
        Ok(Self { weights })
    }

    /// Construct a strictly positive Boltzmann transfer matrix `exp(strength * template[i][j])`.
    pub fn from_log_potentials(
        strength: f64,
        template: &[[f64; ECOLOGICAL_REGIME_COUNT]; ECOLOGICAL_REGIME_COUNT],
    ) -> Result<Self, ContractViolation> {
        verify_finite_range(
            "req_ttn_coupling_strength",
            ContractKind::Requires,
            strength,
            -16.0,
            16.0,
        )?;
        let mut weights = [[0.0_f64; ECOLOGICAL_REGIME_COUNT]; ECOLOGICAL_REGIME_COUNT];
        for i in 0..ECOLOGICAL_REGIME_COUNT {
            for j in 0..ECOLOGICAL_REGIME_COUNT {
                verify_requires(
                    "req_ttn_template_finite",
                    template[i][j].is_finite(),
                    "coupling log-potential template must be finite",
                )?;
                let exponent =
                    (strength * template[i][j]).clamp(-LOG_WEIGHT_CLAMP, LOG_WEIGHT_CLAMP);
                weights[i][j] = exponent.exp();
            }
        }
        Ok(Self { weights })
    }

    /// Canonical Christaller hierarchy transfer matrix `exp(strength * CHRISTALLER_LOG_COUPLING_TEMPLATE)`.
    pub fn christaller_default(strength: f64) -> Result<Self, ContractViolation> {
        Self::from_log_potentials(strength, &CHRISTALLER_LOG_COUPLING_TEMPLATE)
    }

    /// Canonical regional trade/river shortcut transfer matrix
    /// `exp(strength * RING_TRADE_LOG_COUPLING_TEMPLATE)`.
    pub fn ring_trade_default(strength: f64) -> Result<Self, ContractViolation> {
        Self::from_log_potentials(strength, &RING_TRADE_LOG_COUPLING_TEMPLATE)
    }

    /// Neutral uncoupled transfer matrix (`1.0` everywhere).
    #[inline]
    pub const fn uniform() -> Self {
        Self {
            weights: [[1.0; ECOLOGICAL_REGIME_COUNT]; ECOLOGICAL_REGIME_COUNT],
        }
    }

    /// Return the transposed transfer matrix `weights^T`.
    #[inline]
    pub fn transpose(&self) -> Self {
        let mut out = [[0.0_f64; ECOLOGICAL_REGIME_COUNT]; ECOLOGICAL_REGIME_COUNT];
        for (i, row) in out.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell = self.weights[j][i];
            }
        }
        Self { weights: out }
    }

    /// `true` iff every entry is finite and strictly positive.
    #[inline]
    pub fn is_strictly_positive(&self) -> bool {
        self.weights
            .iter()
            .all(|row| row.iter().all(|&v| v.is_finite() && v > 0.0))
    }
}

/// Observation likelihood evidence injected at a single TTN settlement node.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TtnObservationEvidence {
    /// Remove any observation at this node (neutral likelihood `[1, 1, 1, 1]`).
    Unobserved,
    /// Hard exact observation clamping the node to one [`EcologicalRegime`].
    Hard(EcologicalRegime),
    /// Soft non-negative likelihood weights `[L(Boom), L(Normal), L(Depleted), L(Stressed)]`.
    Soft([f64; ECOLOGICAL_REGIME_COUNT]),
}

impl TtnObservationEvidence {
    #[inline]
    pub const fn unobserved() -> Self {
        Self::Unobserved
    }

    #[inline]
    pub const fn hard(regime: EcologicalRegime) -> Self {
        Self::Hard(regime)
    }

    /// Construct validated soft likelihood evidence (all finite, `>= 0.0`, sum `> 0.0`).
    pub fn soft(likelihoods: [f64; ECOLOGICAL_REGIME_COUNT]) -> Result<Self, ContractViolation> {
        let mut total = 0.0_f64;
        for &v in &likelihoods {
            verify_requires(
                "req_ttn_evidence_finite_non_neg",
                v.is_finite() && v >= 0.0,
                "TtnObservationEvidence likelihoods must be finite and non-negative",
            )?;
            total += v;
        }
        verify_requires(
            "req_ttn_evidence_positive_sum",
            total > 0.0,
            "TtnObservationEvidence likelihoods must have strictly positive sum",
        )?;
        Ok(Self::Soft(likelihoods))
    }

    /// Validate an existing evidence instance.
    pub fn validate(self) -> Result<(), ContractViolation> {
        match self {
            Self::Unobserved | Self::Hard(_) => Ok(()),
            Self::Soft(v) => {
                let _ = Self::soft(v)?;
                Ok(())
            }
        }
    }

    #[inline]
    pub const fn likelihood_vector(self) -> [f64; ECOLOGICAL_REGIME_COUNT] {
        match self {
            Self::Unobserved => [1.0; ECOLOGICAL_REGIME_COUNT],
            Self::Hard(regime) => {
                let mut v = [0.0; ECOLOGICAL_REGIME_COUNT];
                v[regime.index()] = 1.0;
                v
            }
            Self::Soft(v) => v,
        }
    }

    #[inline]
    pub const fn is_unobserved(self) -> bool {
        matches!(self, Self::Unobserved)
    }
}

/// Exact marginal posterior summary for a single settlement node.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TtnPosteriorSummary {
    pub node: TtnNodeId,
    pub marginals: [f64; ECOLOGICAL_REGIME_COUNT],
    pub map_regime: EcologicalRegime,
    pub expected_arrival_rate_multiplier: f64,
    pub prosperity_score_01: f64,
    pub stress_probability: f64,
    pub entropy_nats: f64,
}

impl TtnPosteriorSummary {
    pub fn from_marginals(node: TtnNodeId, marginals: [f64; ECOLOGICAL_REGIME_COUNT]) -> Self {
        let mut best_idx = 0_usize;
        let mut best_p = -1.0_f64;
        let mut arrival_mult = 0.0_f64;
        let mut prosperity = 0.0_f64;
        let mut entropy = 0.0_f64;
        for (i, &regime) in EcologicalRegime::ALL.iter().enumerate() {
            let p = marginals[i].max(0.0);
            if p > best_p {
                best_p = p;
                best_idx = i;
            }
            arrival_mult += p * regime.arrival_rate_multiplier();
            prosperity += p * regime.prosperity_score();
            if p > 1e-300 {
                entropy -= p * p.ln();
            }
        }
        let stress_probability = (marginals[EcologicalRegime::Depleted.index()]
            + marginals[EcologicalRegime::Stressed.index()])
        .clamp(0.0, 1.0);
        Self {
            node,
            marginals,
            map_regime: EcologicalRegime::from_index(best_idx).unwrap_or(EcologicalRegime::Normal),
            expected_arrival_rate_multiplier: arrival_mult,
            prosperity_score_01: prosperity.clamp(0.0, 1.0),
            stress_probability,
            entropy_nats: entropy.max(0.0),
        }
    }
}

/// Diagnostic and contract statistics emitted by every full or incremental TTN collapse.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TtnCollapseStats {
    /// Total resident heap + struct memory footprint in bytes.
    pub memory_bytes: usize,
    /// Exact log partition function `ln Z` under active evidence.
    pub exact_log_z: f64,
    /// Wall-clock contraction latency in microseconds.
    pub elapsed_us: f64,
    /// Maximum `|sum(marginal) - 1.0|` probability conservation residual across all nodes.
    pub conservation_error: f64,
    /// Number of settlement nodes touched during this collapse.
    pub nodes_updated: usize,
    /// Deterministic `BLAKE3` 64-bit state digest after collapse.
    pub blake3_digest_u64: u64,
}

#[inline]
fn sum4(v: [f64; ECOLOGICAL_REGIME_COUNT]) -> f64 {
    v[0] + v[1] + v[2] + v[3]
}

#[inline]
fn normalize4_with_scale(v: &mut [f64; ECOLOGICAL_REGIME_COUNT]) -> f64 {
    let s = sum4(*v);
    if s.is_finite() && s > 0.0 {
        let inv = 1.0 / s;
        v[0] *= inv;
        v[1] *= inv;
        v[2] *= inv;
        v[3] *= inv;
        s
    } else {
        0.0
    }
}

#[inline]
fn normalize4_safe(v: &mut [f64; ECOLOGICAL_REGIME_COUNT]) {
    let s = normalize4_with_scale(v);
    if s == 0.0 {
        *v = [0.25; ECOLOGICAL_REGIME_COUNT];
    }
}

#[inline]
fn max_abs_diff4(a: [f64; ECOLOGICAL_REGIME_COUNT], b: [f64; ECOLOGICAL_REGIME_COUNT]) -> f64 {
    let d0 = (a[0] - b[0]).abs();
    let d1 = (a[1] - b[1]).abs();
    let d2 = (a[2] - b[2]).abs();
    let d3 = (a[3] - b[3]).abs();
    d0.max(d1).max(d2).max(d3)
}

#[inline]
fn mat_vec_mul4(
    psi: &[[f64; ECOLOGICAL_REGIME_COUNT]; ECOLOGICAL_REGIME_COUNT],
    x: [f64; ECOLOGICAL_REGIME_COUNT],
) -> [f64; ECOLOGICAL_REGIME_COUNT] {
    [
        psi[0][0] * x[0] + psi[0][1] * x[1] + psi[0][2] * x[2] + psi[0][3] * x[3],
        psi[1][0] * x[0] + psi[1][1] * x[1] + psi[1][2] * x[2] + psi[1][3] * x[3],
        psi[2][0] * x[0] + psi[2][1] * x[1] + psi[2][2] * x[2] + psi[2][3] * x[3],
        psi[3][0] * x[0] + psi[3][1] * x[1] + psi[3][2] * x[2] + psi[3][3] * x[3],
    ]
}

#[inline]
fn vec_mat_mul4(
    x: [f64; ECOLOGICAL_REGIME_COUNT],
    psi: &[[f64; ECOLOGICAL_REGIME_COUNT]; ECOLOGICAL_REGIME_COUNT],
) -> [f64; ECOLOGICAL_REGIME_COUNT] {
    [
        x[0] * psi[0][0] + x[1] * psi[1][0] + x[2] * psi[2][0] + x[3] * psi[3][0],
        x[0] * psi[0][1] + x[1] * psi[1][1] + x[2] * psi[2][1] + x[3] * psi[3][1],
        x[0] * psi[0][2] + x[1] * psi[1][2] + x[2] * psi[2][2] + x[3] * psi[3][2],
        x[0] * psi[0][3] + x[1] * psi[1][3] + x[2] * psi[2][3] + x[3] * psi[3][3],
    ]
}

#[inline]
fn sample_inverse_cdf_from_marginal(
    marginal: [f64; ECOLOGICAL_REGIME_COUNT],
    u01: f64,
) -> Result<EcologicalRegime, ContractViolation> {
    verify_finite_range("req_ttn_sample_u01", ContractKind::Requires, u01, 0.0, 1.0)?;
    let mut cdf = 0.0_f64;
    let mut last_positive = EcologicalRegime::Normal;
    for (i, &regime) in EcologicalRegime::ALL.iter().enumerate() {
        let p = marginal[i].max(0.0);
        if p > 0.0 {
            last_positive = regime;
        }
        cdf += p;
        if u01 < cdf {
            return Ok(regime);
        }
    }
    Ok(last_positive)
}

#[inline]
fn deterministic_unit_f64(seed: u64, salt_a: u64, salt_b: u64) -> f64 {
    let h = wrapping_hash_mix64(wrapping_hash_combine64(seed ^ salt_a, salt_b));
    (((h >> 11) as f64) + 0.5) / ((1_u64 << 53) as f64)
}

/// Deterministic Box-Muller zero-mean unit-variance Gaussian sample using pure wrapping hashes.
#[inline]
fn deterministic_normal_f64(seed: u64, salt_a: u64, salt_b: u64) -> f64 {
    let u1 = deterministic_unit_f64(seed, salt_a, salt_b).clamp(1e-15, 1.0 - 1e-15);
    let u2 = deterministic_unit_f64(seed, salt_a.wrapping_add(0x9e37_79b9), salt_b);
    (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
}

/// Deterministic exact Tree Tensor Network (`TTN`) over any rooted settlement hierarchy
/// (specifically our `420`-settlement `1 Metro -> 16 Regional -> 108 Town -> 295 Village`
/// Christaller tree).
///
/// Uses upward leaf-to-root and downward root-to-leaf message passing in `f64` with per-step
/// log-domain normalization (`0` underflow/overflow across hundreds of nodes, `< 1e-12` exact
/// marginals and exact `log_z`, `< 128 KB` RAM, zero per-collapse allocations).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChristallerTtn {
    pub magic: [u8; 8],
    pub schema_version: u32,
    pub seed: u64,
    root: u32,
    parents: Vec<i32>,
    tiers: Vec<u8>,
    topo_order: Vec<u32>,
    child_offsets: Vec<u32>,
    child_indices: Vec<u32>,
    internal_slot: Vec<u32>,
    unary_phi: Vec<[f64; ECOLOGICAL_REGIME_COUNT]>,
    edge_psi: Vec<TtnEdgeCoupling>,
    observations: BTreeMap<u32, [f64; ECOLOGICAL_REGIME_COUNT]>,
    up_msg: Vec<[f64; ECOLOGICAL_REGIME_COUNT]>,
    local_log_scale: Vec<f64>,
    internal_belief_up: Vec<[f64; ECOLOGICAL_REGIME_COUNT]>,
    internal_down_msg: Vec<[f64; ECOLOGICAL_REGIME_COUNT]>,
    marginals: Vec<[f64; ECOLOGICAL_REGIME_COUNT]>,
    exact_log_z: f64,
}

impl ChristallerTtn {
    /// Construct and immediately contract an exact [`ChristallerTtn`] over an arbitrary rooted tree.
    pub fn new(
        seed: u64,
        mut parents: Vec<i32>,
        mut tiers: Vec<u8>,
        mut unary_phi: Vec<[f64; ECOLOGICAL_REGIME_COUNT]>,
        mut edge_psi: Vec<TtnEdgeCoupling>,
    ) -> Result<Self, ContractViolation> {
        let n = parents.len();
        verify_requires(
            "req_ttn_non_empty",
            n >= 1,
            "ChristallerTtn requires at least 1 node",
        )?;
        verify_requires(
            "req_ttn_parallel_lens",
            tiers.len() == n && unary_phi.len() == n && edge_psi.len() == n,
            "parents, tiers, unary_phi, and edge_psi must have identical lengths",
        )?;

        let mut root_opt: Option<usize> = None;
        let mut child_counts = vec![0_u32; n];
        for (i, &p) in parents.iter().enumerate() {
            if p == -1 {
                verify_requires(
                    "req_ttn_single_root",
                    root_opt.is_none(),
                    "ChristallerTtn must have exactly one root (parent == -1)",
                )?;
                root_opt = Some(i);
            } else {
                verify_requires(
                    "req_ttn_parent_bounds",
                    p >= 0 && (p as usize) < n && (p as usize) != i,
                    "every non-root node must reference a valid distinct parent index",
                )?;
                child_counts[p as usize] = child_counts[p as usize].saturating_add(1);
            }
        }
        let Some(root) = root_opt else {
            return Err(ContractViolation::new(
                ContractKind::Requires,
                "req_ttn_has_root",
                "ChristallerTtn requires a root node with parent == -1",
            ));
        };

        for (i, phi) in unary_phi.iter().enumerate() {
            let mut sum = 0.0_f64;
            for &v in phi {
                verify_requires(
                    "req_ttn_unary_finite_non_neg",
                    v.is_finite() && v >= 0.0,
                    "unary_phi entries must be finite and non-negative",
                )?;
                sum += v;
            }
            verify_requires(
                "req_ttn_unary_positive_sum",
                sum > 0.0,
                "each node unary_phi must have strictly positive sum",
            )?;
            if i != root {
                let _ = TtnEdgeCoupling::new(edge_psi[i].weights)?;
            }
        }

        // Build contiguous CSR children arrays.
        let mut child_offsets = Vec::with_capacity(n + 1);
        let mut running = 0_u32;
        for &cnt in &child_counts {
            child_offsets.push(running);
            running = running.saturating_add(cnt);
        }
        child_offsets.push(running);
        let mut cursor = child_offsets[..n].to_vec();
        let mut child_indices = vec![0_u32; running as usize];
        for (i, &p) in parents.iter().enumerate() {
            if p >= 0 {
                let pu = p as usize;
                let pos = cursor[pu] as usize;
                child_indices[pos] = i as u32;
                cursor[pu] += 1;
            }
        }

        // BFS from root verifies connected acyclicity and builds top-down topological order.
        let mut topo_order = Vec::with_capacity(n);
        topo_order.push(root as u32);
        let mut head = 0_usize;
        while head < topo_order.len() {
            let u = topo_order[head] as usize;
            head += 1;
            let start = child_offsets[u] as usize;
            let end = child_offsets[u + 1] as usize;
            for &c in &child_indices[start..end] {
                topo_order.push(c);
            }
        }
        verify_requires(
            "req_ttn_connected_tree",
            topo_order.len() == n,
            "parents graph must form a single connected acyclic rooted tree",
        )?;

        let mut internal_slot = vec![NO_INTERNAL_SLOT; n];
        let mut internal_count = 0_u32;
        for i in 0..n {
            if child_offsets[i] < child_offsets[i + 1] {
                internal_slot[i] = internal_count;
                internal_count += 1;
            }
        }

        parents.shrink_to_fit();
        tiers.shrink_to_fit();
        unary_phi.shrink_to_fit();
        edge_psi.shrink_to_fit();
        topo_order.shrink_to_fit();
        child_offsets.shrink_to_fit();
        child_indices.shrink_to_fit();
        internal_slot.shrink_to_fit();

        let ic = internal_count as usize;
        let mut ttn = Self {
            magic: TTN_MAGIC,
            schema_version: TTN_SCHEMA_VERSION,
            seed,
            root: root as u32,
            parents,
            tiers,
            topo_order,
            child_offsets,
            child_indices,
            internal_slot,
            unary_phi,
            edge_psi,
            observations: BTreeMap::new(),
            up_msg: vec![[1.0; ECOLOGICAL_REGIME_COUNT]; n],
            local_log_scale: vec![0.0; n],
            internal_belief_up: vec![[0.25; ECOLOGICAL_REGIME_COUNT]; ic],
            internal_down_msg: vec![[1.0; ECOLOGICAL_REGIME_COUNT]; ic],
            marginals: vec![[0.25; ECOLOGICAL_REGIME_COUNT]; n],
            exact_log_z: 0.0,
        };
        let _ = ttn.contract_full()?;
        Ok(ttn)
    }

    /// Build a deterministic canonical Christaller hierarchy tree for `N = 10` (`1 M / 3 R / 6 T`)
    /// or `N = 420` (`1 M / 16 R / 108 T / 295 V`, matching the regional atlas and `#145`!).
    pub fn build_synthetic_christaller(
        seed: u64,
        n_nodes: usize,
        bid_rents: &[f64],
    ) -> Result<Self, ContractViolation> {
        verify_requires(
            "req_synthetic_ttn_nodes",
            n_nodes == 10 || n_nodes == CHRISTALLER_DEFAULT_NODES || n_nodes >= 2,
            "synthetic Christaller TTN requires at least 2 nodes",
        )?;

        let mut parents = vec![-1_i32; n_nodes];
        let mut tiers = vec![0_u8; n_nodes];

        if n_nodes == 10 {
            parents = vec![-1, 0, 0, 0, 1, 1, 2, 2, 3, 3];
            tiers = vec![0, 1, 1, 1, 2, 2, 2, 2, 2, 2];
        } else if n_nodes == CHRISTALLER_DEFAULT_NODES {
            for r in 1..=16 {
                parents[r] = 0;
                tiers[r] = 1;
            }
            let mut idx = 17_usize;
            for r_idx in 0..16_usize {
                let cnt = if r_idx < 12 { 7 } else { 6 };
                for _ in 0..cnt {
                    parents[idx] = (1 + r_idx) as i32;
                    tiers[idx] = 2;
                    idx += 1;
                }
            }
            for t_idx in 0..108_usize {
                let cnt = if t_idx < 79 { 3 } else { 2 };
                for _ in 0..cnt {
                    parents[idx] = (17 + t_idx) as i32;
                    tiers[idx] = 3;
                    idx += 1;
                }
            }
        } else {
            let n_reg = ((n_nodes - 1) / 6).clamp(1, 16).min(n_nodes - 1);
            for r in 1..=n_reg {
                parents[r] = 0;
                tiers[r] = 1;
            }
            let rem = n_nodes - 1 - n_reg;
            let n_town = (rem / 3).min(rem);
            for t in 0..n_town {
                let idx = 1 + n_reg + t;
                parents[idx] = (1 + (t % n_reg)) as i32;
                tiers[idx] = 2;
            }
            let town_start = 1 + n_reg;
            for v in (town_start + n_town)..n_nodes {
                let p = if n_town > 0 {
                    town_start + ((v - town_start - n_town) % n_town)
                } else {
                    1 + ((v - 1) % n_reg)
                };
                parents[v] = p as i32;
                tiers[v] = 3;
            }
        }

        let mut sorted_br = if bid_rents.is_empty() {
            vec![0.75, 0.55, 0.42, 0.35, 0.28, 0.22, 0.16, 0.12]
        } else {
            bid_rents
                .iter()
                .map(|&v| {
                    if v.is_finite() {
                        v.clamp(0.0, 1.0)
                    } else {
                        0.25
                    }
                })
                .collect::<Vec<_>>()
        };
        sorted_br.sort_by(|a, b| b.total_cmp(a));

        let tier_base_h: [[f64; 4]; 4] = [
            [0.35, 0.45, -0.25, -0.45], // Tier 0 Metro
            [0.15, 0.35, -0.10, -0.25], // Tier 1 Regional
            [-0.05, 0.25, 0.05, -0.10], // Tier 2 Town
            [-0.15, 0.15, 0.15, 0.00],  // Tier 3 Village
        ];
        let tier_j: [f64; 4] = [0.0, 1.20, 1.00, 0.85];
        let prosperity_slope: [f64; 4] = [0.80, 0.30, -0.40, -0.70];

        let mut unary_phi = Vec::with_capacity(n_nodes);
        let mut edge_psi = Vec::with_capacity(n_nodes);

        for i in 0..n_nodes {
            let tier = (tiers[i] as usize).min(3);
            let br_val = sorted_br[i % sorted_br.len()];
            let mut h = [0.0_f64; ECOLOGICAL_REGIME_COUNT];
            let mut h_max = f64::NEG_INFINITY;
            for s in 0..ECOLOGICAL_REGIME_COUNT {
                let jitter = 0.12
                    * deterministic_normal_f64(seed ^ 0x5454_4e5f_5048_4931, i as u64, s as u64);
                let val = tier_base_h[tier][s] + (br_val - 0.25) * prosperity_slope[s] + jitter;
                h[s] = val;
                if val > h_max {
                    h_max = val;
                }
            }
            let mut phi = [0.0_f64; ECOLOGICAL_REGIME_COUNT];
            for s in 0..ECOLOGICAL_REGIME_COUNT {
                phi[s] = (h[s] - h_max).exp();
            }
            unary_phi.push(phi);

            if i == 0 {
                edge_psi.push(TtnEdgeCoupling::uniform());
            } else {
                let u = deterministic_unit_f64(seed ^ 0x5454_4e5f_4a31, i as u64, tier as u64);
                let j_val = tier_j[tier] * (0.92 + 0.16 * u);
                edge_psi.push(TtnEdgeCoupling::christaller_default(j_val)?);
            }
        }

        Self::new(seed, parents, tiers, unary_phi, edge_psi)
    }

    #[inline]
    pub fn node_count(&self) -> usize {
        self.parents.len()
    }

    #[inline]
    pub fn root(&self) -> TtnNodeId {
        TtnNodeId(self.root)
    }

    #[inline]
    pub fn parent_of(&self, node: TtnNodeId) -> Option<TtnNodeId> {
        let p = *self.parents.get(node.index())?;
        if p < 0 {
            None
        } else {
            Some(TtnNodeId(p as u32))
        }
    }

    #[inline]
    pub fn tier_of(&self, node: TtnNodeId) -> Option<u8> {
        self.tiers.get(node.index()).copied()
    }

    #[inline]
    pub fn children_of(&self, node: TtnNodeId) -> &[u32] {
        let idx = node.index();
        if idx >= self.parents.len() {
            return &[];
        }
        let start = self.child_offsets[idx] as usize;
        let end = self.child_offsets[idx + 1] as usize;
        &self.child_indices[start..end]
    }

    #[inline]
    pub fn unary_phi(&self, node: TtnNodeId) -> Option<[f64; ECOLOGICAL_REGIME_COUNT]> {
        self.unary_phi.get(node.index()).copied()
    }

    #[inline]
    pub fn edge_coupling(&self, child: TtnNodeId) -> Option<&TtnEdgeCoupling> {
        self.edge_psi.get(child.index())
    }

    #[inline]
    pub fn marginal(&self, node: TtnNodeId) -> Option<[f64; ECOLOGICAL_REGIME_COUNT]> {
        self.marginals.get(node.index()).copied()
    }

    #[inline]
    pub fn marginals(&self) -> &[[f64; ECOLOGICAL_REGIME_COUNT]] {
        &self.marginals
    }

    #[inline]
    pub fn exact_log_z(&self) -> f64 {
        self.exact_log_z
    }

    #[inline]
    pub fn observation_count(&self) -> usize {
        self.observations.len()
    }

    #[inline]
    fn effective_phi(&self, idx: usize) -> [f64; ECOLOGICAL_REGIME_COUNT] {
        let mut phi = self.unary_phi[idx];
        if let Some(ev) = self.observations.get(&(idx as u32)) {
            phi[0] *= ev[0];
            phi[1] *= ev[1];
            phi[2] *= ev[2];
            phi[3] *= ev[3];
        }
        phi
    }

    #[inline]
    fn belief_up_for(&self, idx: usize) -> [f64; ECOLOGICAL_REGIME_COUNT] {
        let slot = self.internal_slot[idx];
        if slot != NO_INTERNAL_SLOT {
            self.internal_belief_up[slot as usize]
        } else {
            let mut b = self.effective_phi(idx);
            normalize4_safe(&mut b);
            b
        }
    }

    /// Resident struct + heap memory footprint in bytes (honestly counting all `Vec` capacities
    /// and sparse observation entries).
    pub fn memory_bytes(&self) -> usize {
        let vec_bytes = self.parents.capacity() * size_of::<i32>()
            + self.tiers.capacity() * size_of::<u8>()
            + self.topo_order.capacity() * size_of::<u32>()
            + self.child_offsets.capacity() * size_of::<u32>()
            + self.child_indices.capacity() * size_of::<u32>()
            + self.internal_slot.capacity() * size_of::<u32>()
            + self.unary_phi.capacity() * size_of::<[f64; ECOLOGICAL_REGIME_COUNT]>()
            + self.edge_psi.capacity() * size_of::<TtnEdgeCoupling>()
            + self.up_msg.capacity() * size_of::<[f64; ECOLOGICAL_REGIME_COUNT]>()
            + self.local_log_scale.capacity() * size_of::<f64>()
            + self.internal_belief_up.capacity() * size_of::<[f64; ECOLOGICAL_REGIME_COUNT]>()
            + self.internal_down_msg.capacity() * size_of::<[f64; ECOLOGICAL_REGIME_COUNT]>()
            + self.marginals.capacity() * size_of::<[f64; ECOLOGICAL_REGIME_COUNT]>();
        let map_bytes = self.observations.len()
            * (size_of::<u32>() + size_of::<[f64; ECOLOGICAL_REGIME_COUNT]>() + 16);
        size_of::<Self>() + vec_bytes + map_bytes
    }

    /// Deterministic 64-bit `BLAKE3` digest over the tree topology, exact `log_z`, and all
    /// contracted marginal posteriors.
    pub fn blake3_digest_u64(&self) -> u64 {
        let mut h = blake3::Hasher::new();
        h.update(&self.magic);
        h.update(&self.schema_version.to_le_bytes());
        h.update(&self.seed.to_le_bytes());
        h.update(&(self.parents.len() as u64).to_le_bytes());
        h.update(&self.root.to_le_bytes());
        for &p in &self.parents {
            h.update(&p.to_le_bytes());
        }
        let q64 = |v: f64| -> [u8; 8] {
            if v.is_finite() {
                (v * 1_000_000_000.0).round().to_bits().to_le_bytes()
            } else {
                v.to_bits().to_le_bytes()
            }
        };
        h.update(&q64(self.exact_log_z));
        let mut buf = [0_u8; 32];
        for m in &self.marginals {
            buf[0..8].copy_from_slice(&q64(m[0]));
            buf[8..16].copy_from_slice(&q64(m[1]));
            buf[16..24].copy_from_slice(&q64(m[2]));
            buf[24..32].copy_from_slice(&q64(m[3]));
            h.update(&buf);
        }
        let digest = h.finalize();
        let bytes = digest.as_bytes();
        u64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ])
    }

    /// Compute exact posterior summary for `node`.
    pub fn posterior_summary(
        &self,
        node: TtnNodeId,
    ) -> Result<TtnPosteriorSummary, ContractViolation> {
        let Some(m) = self.marginal(node) else {
            return Err(ContractViolation::new(
                ContractKind::Requires,
                "req_ttn_node_in_bounds",
                format!("node {} out of bounds (n={})", node.0, self.node_count()),
            ));
        };
        Ok(TtnPosteriorSummary::from_marginals(node, m))
    }

    /// Exact conditional `P21` arrival hazard rate multiplier for `node`.
    pub fn arrival_rate_multiplier(&self, node: TtnNodeId) -> Result<f64, ContractViolation> {
        let summary = self.posterior_summary(node)?;
        verify_ensures(
            "ens_ttn_arrival_rate_positive_finite",
            summary.expected_arrival_rate_multiplier.is_finite()
                && summary.expected_arrival_rate_multiplier > 0.0,
            "conditional arrival rate multiplier must be finite and strictly positive",
        )?;
        Ok(summary.expected_arrival_rate_multiplier)
    }

    /// Exact conditional inverse-CDF sampler mapping `u01 in [0, 1]` to an [`EcologicalRegime`].
    pub fn sample_inverse_cdf_regime(
        &self,
        node: TtnNodeId,
        u01: f64,
    ) -> Result<EcologicalRegime, ContractViolation> {
        let Some(m) = self.marginal(node) else {
            return Err(ContractViolation::new(
                ContractKind::Requires,
                "req_ttn_node_in_bounds",
                format!("node {} out of bounds (n={})", node.0, self.node_count()),
            ));
        };
        sample_inverse_cdf_from_marginal(m, u01)
    }

    /// Verify exact probability conservation (`sum_s P(x_i = s) == 1.0`) across all nodes via
    /// `P20`'s [`checked_conservation_balance`].
    pub fn verify_marginal_conservation(&self, tolerance: f64) -> Result<f64, ContractViolation> {
        let mut max_err = 0.0_f64;
        let mut total_prob = 0.0_f64;
        for (i, m) in self.marginals.iter().enumerate() {
            let res = checked_conservation_balance(
                "p23_ttn_node_marginal_conservation",
                m,
                &[1.0],
                tolerance,
            )?;
            let err = res.abs();
            if err > max_err {
                max_err = err;
            }
            total_prob += sum4(*m);
            let _ = i;
        }
        let _ = checked_conservation_balance(
            "p23_ttn_global_marginal_conservation",
            &[total_prob],
            &[self.marginals.len() as f64],
            tolerance * (self.marginals.len().max(1) as f64),
        )?;
        Ok(max_err)
    }

    /// Recompute upward belief and upward message for a single node `u`, returning
    /// `(new_local_log_scale, alive)`.
    fn recompute_upward_node(&mut self, u: usize) -> (f64, bool) {
        let mut b = self.effective_phi(u);
        let mut local_log = 0.0_f64;
        let sb0 = normalize4_with_scale(&mut b);
        if sb0 <= 0.0 {
            if self.internal_slot[u] != NO_INTERNAL_SLOT {
                self.internal_belief_up[self.internal_slot[u] as usize] = [0.0; 4];
            }
            if u != self.root as usize {
                self.up_msg[u] = [0.0; 4];
            }
            return (f64::NEG_INFINITY, false);
        }
        local_log += sb0.ln();

        let start = self.child_offsets[u] as usize;
        let end = self.child_offsets[u + 1] as usize;
        for ci in start..end {
            let c = self.child_indices[ci] as usize;
            let uc = self.up_msg[c];
            b[0] *= uc[0];
            b[1] *= uc[1];
            b[2] *= uc[2];
            b[3] *= uc[3];
            let sb = normalize4_with_scale(&mut b);
            if sb <= 0.0 {
                if self.internal_slot[u] != NO_INTERNAL_SLOT {
                    self.internal_belief_up[self.internal_slot[u] as usize] = [0.0; 4];
                }
                if u != self.root as usize {
                    self.up_msg[u] = [0.0; 4];
                }
                return (f64::NEG_INFINITY, false);
            }
            local_log += sb.ln();
        }

        let slot = self.internal_slot[u];
        if slot != NO_INTERNAL_SLOT {
            self.internal_belief_up[slot as usize] = b;
        }
        if u == self.root as usize {
            self.marginals[u] = b;
            return (local_log, true);
        }

        let mut msg = mat_vec_mul4(&self.edge_psi[u].weights, b);
        let sm = normalize4_with_scale(&mut msg);
        if sm <= 0.0 {
            self.up_msg[u] = [0.0; 4];
            return (f64::NEG_INFINITY, false);
        }
        local_log += sm.ln();
        self.up_msg[u] = msg;
        (local_log, true)
    }

    /// Compute exact cavity message of parent `p` excluding child `c`, with exact zero-safe
    /// fallback whenever any entry of `up_msg[c]` falls below [`CAVITY_DIV_FLOOR`].
    #[inline]
    fn compute_cavity_for_child(&self, p: usize, c: usize) -> [f64; ECOLOGICAL_REGIME_COUNT] {
        let u_c = self.up_msg[c];
        if u_c[0] > CAVITY_DIV_FLOOR
            && u_c[1] > CAVITY_DIV_FLOOR
            && u_c[2] > CAVITY_DIV_FLOOR
            && u_c[3] > CAVITY_DIV_FLOOR
        {
            let mp = self.marginals[p];
            [
                mp[0] / u_c[0],
                mp[1] / u_c[1],
                mp[2] / u_c[2],
                mp[3] / u_c[3],
            ]
        } else {
            let mut cav = self.effective_phi(p);
            let p_slot = self.internal_slot[p];
            if p_slot != NO_INTERNAL_SLOT {
                let pd = self.internal_down_msg[p_slot as usize];
                cav[0] *= pd[0];
                cav[1] *= pd[1];
                cav[2] *= pd[2];
                cav[3] *= pd[3];
            }
            normalize4_safe(&mut cav);
            let start = self.child_offsets[p] as usize;
            let end = self.child_offsets[p + 1] as usize;
            for ci in start..end {
                let sib = self.child_indices[ci] as usize;
                if sib != c {
                    let us = self.up_msg[sib];
                    cav[0] *= us[0];
                    cav[1] *= us[1];
                    cav[2] *= us[2];
                    cav[3] *= us[3];
                    let _ = normalize4_with_scale(&mut cav);
                }
            }
            cav
        }
    }

    /// Full upward leaf-to-root & downward root-to-leaf exact contraction in `f64` with
    /// log-domain normalization (zero allocations).
    pub fn contract_full(&mut self) -> Result<TtnCollapseStats, ContractViolation> {
        let t0 = Instant::now();
        let n = self.parents.len();
        let root = self.root as usize;

        let mut total_log_z = 0.0_f64;
        let mut alive = true;

        // 1. Upward pass: reverse topological order (leaves -> root).
        for idx in (0..n).rev() {
            let u = self.topo_order[idx] as usize;
            let (local_log, node_alive) = self.recompute_upward_node(u);
            self.local_log_scale[u] = local_log;
            if node_alive {
                total_log_z += local_log;
            } else {
                alive = false;
            }
        }

        if !alive || !total_log_z.is_finite() {
            self.exact_log_z = f64::NEG_INFINITY;
            for m in &mut self.marginals {
                *m = [0.25; ECOLOGICAL_REGIME_COUNT];
            }
            let conservation_error = self.verify_marginal_conservation(1e-11)?;
            return Ok(TtnCollapseStats {
                memory_bytes: self.memory_bytes(),
                exact_log_z: self.exact_log_z,
                elapsed_us: t0.elapsed().as_secs_f64() * 1e6,
                conservation_error,
                nodes_updated: n,
                blake3_digest_u64: self.blake3_digest_u64(),
            });
        }

        self.exact_log_z = total_log_z;
        let root_slot = self.internal_slot[root];
        if root_slot != NO_INTERNAL_SLOT {
            self.internal_down_msg[root_slot as usize] = [1.0; ECOLOGICAL_REGIME_COUNT];
        }

        // 2. Downward pass: topological order (root's children -> leaves).
        for idx in 1..n {
            let c = self.topo_order[idx] as usize;
            let p = self.parents[c] as usize;
            let cav = self.compute_cavity_for_child(p, c);
            let mut d_msg = vec_mat_mul4(cav, &self.edge_psi[c].weights);
            normalize4_safe(&mut d_msg);
            let c_slot = self.internal_slot[c];
            if c_slot != NO_INTERNAL_SLOT {
                self.internal_down_msg[c_slot as usize] = d_msg;
            }
            let bu = self.belief_up_for(c);
            let mut m = [
                bu[0] * d_msg[0],
                bu[1] * d_msg[1],
                bu[2] * d_msg[2],
                bu[3] * d_msg[3],
            ];
            normalize4_safe(&mut m);
            self.marginals[c] = m;
        }

        let conservation_error = self.verify_marginal_conservation(1e-11)?;
        let elapsed_us = t0.elapsed().as_secs_f64() * 1e6;
        Ok(TtnCollapseStats {
            memory_bytes: self.memory_bytes(),
            exact_log_z: self.exact_log_z,
            elapsed_us,
            conservation_error,
            nodes_updated: n,
            blake3_digest_u64: self.blake3_digest_u64(),
        })
    }

    /// Inject observation `evidence` at `node` and perform incremental exact collapse:
    /// - Upward pass touches **ONLY** the path `node -> ... -> root` (`<= 4` nodes on the
    ///   420-settlement hierarchy!), keeping `exact_log_z` 100% exact.
    /// - Downward pass updates the path + affected subtrees with exact d-separation pruning
    ///   (zero heap allocations on trees of depth `<= 64`).
    pub fn observe_and_collapse_path(
        &mut self,
        node: TtnNodeId,
        evidence: TtnObservationEvidence,
    ) -> Result<TtnCollapseStats, ContractViolation> {
        let idx = node.index();
        verify_requires(
            "req_ttn_observe_node_bounds",
            idx < self.parents.len(),
            "observation node out of bounds",
        )?;
        evidence.validate()?;

        let t0 = Instant::now();
        if evidence.is_unobserved() {
            self.observations.remove(&node.0);
        } else {
            self.observations
                .insert(node.0, evidence.likelihood_vector());
        }

        // If previously in an impossible (Z == 0) state, perform a clean full contraction.
        if !self.exact_log_z.is_finite() {
            return self.contract_full();
        }

        // 1. Incremental upward pass strictly along `node -> ... -> root`.
        let mut path_buf = [u32::MAX; 64];
        let mut path_len = 0_usize;
        let mut cur = idx;
        let mut path_alive = true;
        loop {
            if path_len < path_buf.len() {
                path_buf[path_len] = cur as u32;
                path_len += 1;
            }
            let old_local = self.local_log_scale[cur];
            let (new_local, ok) = self.recompute_upward_node(cur);
            self.local_log_scale[cur] = new_local;
            if !ok || !new_local.is_finite() {
                path_alive = false;
                break;
            }
            self.exact_log_z += new_local - old_local;
            let p = self.parents[cur];
            if p < 0 {
                break;
            }
            cur = p as usize;
        }

        if !path_alive || !self.exact_log_z.is_finite() {
            return self.contract_full();
        }

        // 2. Exact downward propagation from root with d-separation pruning.
        let root = self.root as usize;
        let root_slot = self.internal_slot[root];
        if root_slot != NO_INTERNAL_SLOT {
            self.internal_down_msg[root_slot as usize] = [1.0; ECOLOGICAL_REGIME_COUNT];
        }
        let mut nodes_updated = path_len;
        let is_on_path = |target: u32| -> bool { path_buf[..path_len].contains(&target) };

        let mut stack = [0_u32; 64];
        let mut sp = 0_usize;
        if self.child_offsets[root] < self.child_offsets[root + 1] {
            stack[0] = root as u32;
            sp = 1;
        }
        let mut overflow_stack: Vec<u32> = Vec::new();

        while sp > 0 || !overflow_stack.is_empty() {
            let p = if let Some(top) = overflow_stack.pop() {
                top as usize
            } else {
                sp -= 1;
                stack[sp] as usize
            };
            let start = self.child_offsets[p] as usize;
            let end = self.child_offsets[p + 1] as usize;
            for ci in start..end {
                let c = self.child_indices[ci] as usize;
                let cav = self.compute_cavity_for_child(p, c);
                let mut d_msg = vec_mat_mul4(cav, &self.edge_psi[c].weights);
                normalize4_safe(&mut d_msg);

                let c_slot = self.internal_slot[c];
                let d_changed = if c_slot != NO_INTERNAL_SLOT {
                    let old_d = self.internal_down_msg[c_slot as usize];
                    self.internal_down_msg[c_slot as usize] = d_msg;
                    max_abs_diff4(d_msg, old_d) > D_SEP_PRUNE_EPS
                } else {
                    true
                };

                let bu = self.belief_up_for(c);
                let mut new_m = [
                    bu[0] * d_msg[0],
                    bu[1] * d_msg[1],
                    bu[2] * d_msg[2],
                    bu[3] * d_msg[3],
                ];
                normalize4_safe(&mut new_m);
                let m_changed = max_abs_diff4(new_m, self.marginals[c]) > D_SEP_PRUNE_EPS;
                self.marginals[c] = new_m;
                nodes_updated += 1;

                if c_slot != NO_INTERNAL_SLOT && (d_changed || m_changed || is_on_path(c as u32)) {
                    if sp < stack.len() {
                        stack[sp] = c as u32;
                        sp += 1;
                    } else {
                        overflow_stack.push(c as u32);
                    }
                }
            }
        }

        let conservation_error = self.verify_marginal_conservation(1e-11)?;
        let elapsed_us = t0.elapsed().as_secs_f64() * 1e6;
        Ok(TtnCollapseStats {
            memory_bytes: self.memory_bytes(),
            exact_log_z: self.exact_log_z,
            elapsed_us,
            conservation_error,
            nodes_updated,
            blake3_digest_u64: self.blake3_digest_u64(),
        })
    }

    /// Clear all active observations and re-contract the prior distribution.
    pub fn clear_observations(&mut self) -> Result<TtnCollapseStats, ContractViolation> {
        self.observations.clear();
        self.contract_full()
    }
}

/// Exact Hybrid Christaller Tree Tensor Network + `K`-Hub Regional Trade Ring Contraction.
///
/// Eliminates all non-wheel Town & Village leaves exactly onto the `(1 + K)`-node Metro +
/// Regional-Hub wheel, then contracts the `K` cross-tree regional trade/river ring shortcuts
/// **100% exactly** via conditioned `4 x 4` transfer-matrix propagation (`< 1e-12` error even
/// on loopy trade rings, `< 128 KB` RAM, `< 1 ms` full contraction, zero heap allocations per
/// collapse for `K <= 32`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HybridRingTtn {
    pub magic: [u8; 8],
    pub schema_version: u32,
    tree: ChristallerTtn,
    /// Ordered ring hubs `h_0, h_1, ..., h_{K-1}` (all direct children of `tree.root`).
    ring_nodes: Vec<u32>,
    /// Ring transfer matrices: `ring_psi[k]` couples `ring_nodes[k]` -> `ring_nodes[(k + 1) % K]`.
    ring_psi: Vec<TtnEdgeCoupling>,
    /// `ring_pos[node] == k` if `node == ring_nodes[k]`, else [`NO_RING_POS`].
    ring_pos: Vec<u16>,
    /// Optional world-metre settlement centers `[x, y]` for `O(N)` zero-alloc spatial lookup.
    node_coords: Vec<[i32; 2]>,
    /// Exact log partition function `ln Z` of the full loopy tree + ring model.
    exact_log_z: f64,
    /// Cached sum of `local_log_scale` across tree elimination steps.
    elim_log_z: f64,
}

impl HybridRingTtn {
    /// Wrap a [`ChristallerTtn`] with an ordered ring of `K` regional hubs (`h_0 -> h_1 -> ... -> h_0`).
    ///
    /// If `ring_nodes.len() < 2`, no cycle exists and contraction reduces identically to the
    /// exact underlying [`ChristallerTtn`].
    pub fn new(
        tree: ChristallerTtn,
        ring_nodes: Vec<TtnNodeId>,
        mut ring_psi: Vec<TtnEdgeCoupling>,
    ) -> Result<Self, ContractViolation> {
        let n = tree.node_count();
        let k_len = ring_nodes.len();
        verify_requires(
            "req_ring_psi_len_matches",
            ring_psi.len() == k_len,
            "ring_psi must have the same length as ring_nodes",
        )?;

        let mut ring_pos = vec![NO_RING_POS; n];
        let mut raw_ring_nodes = Vec::with_capacity(k_len);
        let root = tree.root;
        for (k, &hub) in ring_nodes.iter().enumerate() {
            let idx = hub.index();
            verify_requires(
                "req_ring_hub_bounds",
                idx < n,
                "ring hub node out of bounds",
            )?;
            verify_requires(
                "req_ring_hub_direct_child_of_root",
                tree.parents[idx] == root as i32,
                "every ring hub must be a direct child of the root Metro node",
            )?;
            verify_requires(
                "req_ring_hub_unique",
                ring_pos[idx] == NO_RING_POS,
                "ring_nodes must not contain duplicate hubs",
            )?;
            let _ = TtnEdgeCoupling::new(ring_psi[k].weights)?;
            ring_pos[idx] = k as u16;
            raw_ring_nodes.push(hub.0);
        }

        raw_ring_nodes.shrink_to_fit();
        ring_psi.shrink_to_fit();
        ring_pos.shrink_to_fit();

        let mut hybrid = Self {
            magic: TTN_MAGIC,
            schema_version: TTN_SCHEMA_VERSION,
            tree,
            ring_nodes: raw_ring_nodes,
            ring_psi,
            ring_pos,
            node_coords: Vec::new(),
            exact_log_z: 0.0,
            elim_log_z: 0.0,
        };
        let _ = hybrid.contract_full()?;
        Ok(hybrid)
    }

    /// Attach world-metre `[x, y]` coordinates for each settlement node (enables
    /// [`Self::nearest_node_for_point`]).
    pub fn with_node_coords(
        mut self,
        mut coords: Vec<[i32; 2]>,
    ) -> Result<Self, ContractViolation> {
        verify_requires(
            "req_hybrid_coords_len",
            coords.len() == self.node_count(),
            "node_coords length must match node_count()",
        )?;
        coords.shrink_to_fit();
        self.node_coords = coords;
        Ok(self)
    }

    /// Build a deterministic synthetic `HybridRingTtn` (`N = 10` + 3 regional shortcuts, or
    /// `N = 420` + 16 regional trade-ring shortcuts) matching `#145`.
    pub fn build_synthetic_christaller_ring(
        seed: u64,
        n_nodes: usize,
        bid_rents: &[f64],
        ring_strength: f64,
    ) -> Result<Self, ContractViolation> {
        let tree = ChristallerTtn::build_synthetic_christaller(seed, n_nodes, bid_rents)?;
        let root_children: Vec<TtnNodeId> = tree
            .children_of(tree.root())
            .iter()
            .map(|&id| TtnNodeId(id))
            .collect();
        let mut ring_psi = Vec::with_capacity(root_children.len());
        for (k, _) in root_children.iter().enumerate() {
            let u = deterministic_unit_f64(seed ^ 0x5249_4e47_4a31, k as u64, n_nodes as u64);
            let j_ring = ring_strength * (0.90 + 0.20 * u);
            ring_psi.push(TtnEdgeCoupling::ring_trade_default(j_ring)?);
        }
        Self::new(tree, root_children, ring_psi)
    }

    /// Build a live regional [`HybridRingTtn`] directly from `region.atlas().settlements()` and
    /// `region.atlas().roads()`, anchored to the regional `P19` `Xar<SurveyMacroCell>` grid.
    pub fn from_regional_world(
        region: &RegionalWorld,
        macro_priors: &Xar<SurveyMacroCell>,
        grid_dim: usize,
    ) -> Result<Self, ContractViolation> {
        let atlas = region.atlas();
        let settlements = atlas.settlements();
        if settlements.is_empty() {
            return Self::from_survey_fallback(region.seed(), macro_priors, grid_dim);
        }

        let seed = region.seed();
        let (metro_idx, mut regionals, mut towns, mut villages) =
            partition_settlements_by_tier(settlements);
        let metro = settlements[metro_idx];

        // Sort regional hubs by azimuth around the Metro so the outer ring follows real geography.
        regionals.sort_by(|&a, &b| {
            let sa = settlements[a];
            let sb = settlements[b];
            let ang_a = f64::from(sa.center.y - metro.center.y)
                .atan2(f64::from(sa.center.x - metro.center.x));
            let ang_b = f64::from(sb.center.y - metro.center.y)
                .atan2(f64::from(sb.center.x - metro.center.x));
            ang_a.total_cmp(&ang_b).then_with(|| sa.id.cmp(&sb.id))
        });
        towns.sort_by_key(|&i| settlements[i].id);
        villages.sort_by_key(|&i| settlements[i].id);

        let n = 1 + regionals.len() + towns.len() + villages.len();
        let mut ordered: Vec<Settlement> = Vec::with_capacity(n);
        let mut parents: Vec<i32> = Vec::with_capacity(n);
        let mut tiers: Vec<u8> = Vec::with_capacity(n);
        let mut coords: Vec<[i32; 2]> = Vec::with_capacity(n);

        // Node 0: Metro root.
        ordered.push(metro);
        parents.push(-1);
        tiers.push(0);
        coords.push([metro.center.x, metro.center.y]);

        // Tier 1: Regional hubs -> parent = Metro (0).
        let reg_start = 1_usize;
        for &ri in &regionals {
            let s = settlements[ri];
            ordered.push(s);
            parents.push(0);
            tiers.push(1);
            coords.push([s.center.x, s.center.y]);
        }
        let reg_end = ordered.len();

        // Tier 2: Towns -> parent = nearest Regional hub (or Metro if none).
        let town_start = ordered.len();
        for &ti in &towns {
            let s = settlements[ti];
            let parent = if reg_start < reg_end {
                nearest_ordered_index(&ordered, reg_start..reg_end, s.center)
            } else {
                0
            };
            ordered.push(s);
            parents.push(parent as i32);
            tiers.push(2);
            coords.push([s.center.x, s.center.y]);
        }
        let town_end = ordered.len();

        // Tier 3: Villages -> parent = nearest Town (fallback: nearest Regional, then Metro).
        for &vi in &villages {
            let s = settlements[vi];
            let parent = if town_start < town_end {
                nearest_ordered_index(&ordered, town_start..town_end, s.center)
            } else if reg_start < reg_end {
                nearest_ordered_index(&ordered, reg_start..reg_end, s.center)
            } else {
                0
            };
            ordered.push(s);
            parents.push(parent as i32);
            tiers.push(3);
            coords.push([s.center.x, s.center.y]);
        }

        // Build unary priors & distance-calibrated Christaller tree couplings.
        let tier_base_h: [[f64; 4]; 4] = [
            [0.35, 0.45, -0.25, -0.45],
            [0.15, 0.35, -0.10, -0.25],
            [-0.05, 0.25, 0.05, -0.10],
            [-0.15, 0.15, 0.15, 0.00],
        ];
        let tier_j: [f64; 4] = [0.0, 1.18, 0.98, 0.84];
        let prosperity_slope: [f64; 4] = [0.75, 0.28, -0.38, -0.65];

        let mut unary_phi = Vec::with_capacity(n);
        let mut edge_psi = Vec::with_capacity(n);
        for i in 0..n {
            let s = ordered[i];
            let tier = (tiers[i] as usize).min(3);
            let macro_cell = sample_macro_prior_at_point(macro_priors, grid_dim, s.center);
            let (bid_rent, arable, transect_tilt) = match macro_cell {
                Some(cell) => {
                    let t_tilt = match cell.dominant_transect {
                        SurveyTransect::T1Natural => 0.18,
                        SurveyTransect::T2Rural => 0.12,
                        SurveyTransect::T3SubUrban => 0.04,
                        SurveyTransect::T4GeneralUrban => -0.02,
                        SurveyTransect::T5UrbanCenter => -0.06,
                        SurveyTransect::T6UrbanCore => -0.08,
                    };
                    (
                        f64::from(cell.bid_rent_01).clamp(0.0, 1.0),
                        f64::from(cell.arable_suitability_01).clamp(0.0, 1.0),
                        t_tilt,
                    )
                }
                None => (0.25, 0.50, 0.0),
            };
            let prosperity_driver = (0.55 * bid_rent + 0.45 * arable + transect_tilt) - 0.35;
            let mut h = [0.0_f64; ECOLOGICAL_REGIME_COUNT];
            let mut h_max = f64::NEG_INFINITY;
            for st in 0..ECOLOGICAL_REGIME_COUNT {
                let jitter = 0.08
                    * deterministic_normal_f64(
                        seed ^ 0x5245_475f_5048_4931,
                        u64::from(s.id),
                        st as u64,
                    );
                let val = tier_base_h[tier][st] + prosperity_driver * prosperity_slope[st] + jitter;
                h[st] = val;
                if val > h_max {
                    h_max = val;
                }
            }
            let mut phi = [0.0_f64; ECOLOGICAL_REGIME_COUNT];
            for st in 0..ECOLOGICAL_REGIME_COUNT {
                phi[st] = (h[st] - h_max).exp();
            }
            unary_phi.push(phi);

            if i == 0 {
                edge_psi.push(TtnEdgeCoupling::uniform());
            } else {
                let parent_pt = ordered[parents[i] as usize].center;
                let dist_km = euclidean_distance_km(s.center, parent_pt);
                let dist_factor = (1.15 - (dist_km / 280.0).clamp(0.0, 0.35)).clamp(0.75, 1.15);
                edge_psi.push(TtnEdgeCoupling::christaller_default(
                    tier_j[tier] * dist_factor,
                )?);
            }
        }

        let tree = ChristallerTtn::new(seed, parents, tiers, unary_phi, edge_psi)?;

        // Construct the geographic regional trade/river ring over all Tier-1 Regional hubs.
        let roads = atlas.roads();
        let k_len = reg_end.saturating_sub(reg_start);
        let mut ring_nodes = Vec::with_capacity(k_len);
        let mut ring_psi = Vec::with_capacity(k_len);
        if k_len >= 2 {
            for k in 0..k_len {
                let u_idx = reg_start + k;
                let v_idx = reg_start + ((k + 1) % k_len);
                let su = ordered[u_idx];
                let sv = ordered[v_idx];
                ring_nodes.push(TtnNodeId(u_idx as u32));

                let dist_km = euclidean_distance_km(su.center, sv.center);
                let has_direct_road = roads.iter().any(|r| {
                    (r.from == su.id && r.to == sv.id) || (r.from == sv.id && r.to == su.id)
                });
                let road_boost = if has_direct_road { 0.18 } else { 0.0 };
                let strength =
                    (0.78 + road_boost - (dist_km / 450.0).clamp(0.0, 0.28)).clamp(0.45, 1.10);
                ring_psi.push(TtnEdgeCoupling::ring_trade_default(strength)?);
            }
        }

        Self::new(tree, ring_nodes, ring_psi)?.with_node_coords(coords)
    }

    /// Deterministic `1 Metro + 16 Regional` wheel fallback built from a `P19` `Xar<SurveyMacroCell>`
    /// prior when no [`RegionalWorld`] is attached (e.g., expedition worlds or standalone
    /// `FarcampWaveField::new(seed)`).
    pub fn from_survey_fallback(
        seed: u64,
        macro_priors: &Xar<SurveyMacroCell>,
        grid_dim: usize,
    ) -> Result<Self, ContractViolation> {
        let n = 1 + CHRISTALLER_DEFAULT_REGIONAL_HUBS;
        let mut parents = vec![0_i32; n];
        parents[0] = -1;
        let mut tiers = vec![1_u8; n];
        tiers[0] = 0;

        let mut coords = Vec::with_capacity(n);
        let cx = REGION_MIN_X + REGION_WIDTH / 2;
        let cy = REGION_MIN_Y + REGION_HEIGHT / 2;
        coords.push([cx, cy]);

        let rx = (REGION_WIDTH as f64) * 0.34;
        let ry = (REGION_HEIGHT as f64) * 0.34;
        for k in 0..CHRISTALLER_DEFAULT_REGIONAL_HUBS {
            let theta =
                (k as f64) * std::f64::consts::TAU / (CHRISTALLER_DEFAULT_REGIONAL_HUBS as f64);
            let px = (cx as f64 + rx * theta.cos()).round() as i32;
            let py = (cy as f64 + ry * theta.sin()).round() as i32;
            coords.push([px, py]);
        }

        let mut unary_phi = Vec::with_capacity(n);
        let mut edge_psi = Vec::with_capacity(n);
        let prosperity_slope: [f64; 4] = [0.70, 0.25, -0.35, -0.60];
        for (i, &[px, py]) in coords.iter().enumerate() {
            let cell = sample_macro_prior_at_point(macro_priors, grid_dim, Point::new(px, py));
            let br = cell.map_or(0.25, |c| f64::from(c.bid_rent_01));
            let arable = cell.map_or(0.50, |c| f64::from(c.arable_suitability_01));
            let base = if i == 0 {
                [0.35, 0.45, -0.25, -0.45]
            } else {
                [0.12, 0.32, -0.08, -0.22]
            };
            let driver = 0.55 * br + 0.45 * arable - 0.35;
            let mut h = [0.0_f64; 4];
            let mut h_max = f64::NEG_INFINITY;
            for s in 0..4 {
                let jitter = 0.08
                    * deterministic_normal_f64(seed ^ 0x4641_4c4c_4241_434b, i as u64, s as u64);
                h[s] = base[s] + driver * prosperity_slope[s] + jitter;
                if h[s] > h_max {
                    h_max = h[s];
                }
            }
            unary_phi.push([
                (h[0] - h_max).exp(),
                (h[1] - h_max).exp(),
                (h[2] - h_max).exp(),
                (h[3] - h_max).exp(),
            ]);
            if i == 0 {
                edge_psi.push(TtnEdgeCoupling::uniform());
            } else {
                edge_psi.push(TtnEdgeCoupling::christaller_default(1.12)?);
            }
        }

        let tree = ChristallerTtn::new(seed, parents, tiers, unary_phi, edge_psi)?;
        let ring_nodes: Vec<TtnNodeId> = (1..n).map(|i| TtnNodeId(i as u32)).collect();
        let ring_psi = vec![TtnEdgeCoupling::ring_trade_default(0.75)?; ring_nodes.len()];
        Self::new(tree, ring_nodes, ring_psi)?.with_node_coords(coords)
    }

    #[inline]
    pub fn node_count(&self) -> usize {
        self.tree.node_count()
    }

    #[inline]
    pub fn tree(&self) -> &ChristallerTtn {
        &self.tree
    }

    /// Extract a freshly re-contracted pure-tree [`ChristallerTtn`] (dropping the regional ring
    /// shortcuts) so callers can cleanly compare tree-only vs loopy hybrid-ring posteriors.
    pub fn to_tree_only(&self) -> Result<ChristallerTtn, ContractViolation> {
        let mut pure_tree = self.tree.clone();
        let _ = pure_tree.contract_full()?;
        Ok(pure_tree)
    }

    #[inline]
    pub fn ring_nodes(&self) -> &[u32] {
        &self.ring_nodes
    }

    #[inline]
    pub fn ring_couplings(&self) -> &[TtnEdgeCoupling] {
        &self.ring_psi
    }

    #[inline]
    pub fn exact_log_z(&self) -> f64 {
        self.exact_log_z
    }

    #[inline]
    pub fn marginal(&self, node: TtnNodeId) -> Option<[f64; ECOLOGICAL_REGIME_COUNT]> {
        self.tree.marginal(node)
    }

    #[inline]
    pub fn marginals(&self) -> &[[f64; ECOLOGICAL_REGIME_COUNT]] {
        self.tree.marginals()
    }

    #[inline]
    pub fn node_coords(&self) -> &[[i32; 2]] {
        &self.node_coords
    }

    /// Zero-allocation spatial lookup returning the nearest settlement [`TtnNodeId`] to `point`.
    pub fn nearest_node_for_point(&self, point: Point) -> Option<TtnNodeId> {
        if self.node_coords.is_empty() {
            return (self.node_count() > 0).then_some(self.tree.root());
        }
        let mut best_idx = 0_usize;
        let mut best_d2 = i128::MAX;
        for (i, &[x, y]) in self.node_coords.iter().enumerate() {
            let dx = i128::from(point.x) - i128::from(x);
            let dy = i128::from(point.y) - i128::from(y);
            let d2 = dx * dx + dy * dy;
            if d2 < best_d2 {
                best_d2 = d2;
                best_idx = i;
            }
        }
        Some(TtnNodeId(best_idx as u32))
    }

    /// Honest total resident memory footprint in bytes (tree + ring + optional spatial coords).
    pub fn memory_bytes(&self) -> usize {
        let extra_struct = size_of::<Self>().saturating_sub(size_of::<ChristallerTtn>());
        let ring_vecs = self.ring_nodes.capacity() * size_of::<u32>()
            + self.ring_psi.capacity() * size_of::<TtnEdgeCoupling>()
            + self.ring_pos.capacity() * size_of::<u16>()
            + self.node_coords.capacity() * size_of::<[i32; 2]>();
        extra_struct + self.tree.memory_bytes() + ring_vecs
    }

    /// Deterministic 64-bit `BLAKE3` digest over the tree, ring hubs, exact `log_z`, and all
    /// exact posteriors.
    pub fn blake3_digest_u64(&self) -> u64 {
        let mut h = blake3::Hasher::new();
        h.update(&self.magic);
        h.update(&self.schema_version.to_le_bytes());
        h.update(&self.tree.blake3_digest_u64().to_le_bytes());
        h.update(&(self.ring_nodes.len() as u64).to_le_bytes());
        for &hub in &self.ring_nodes {
            h.update(&hub.to_le_bytes());
        }
        let q64 = |v: f64| -> [u8; 8] {
            if v.is_finite() {
                (v * 1_000_000_000.0).round().to_bits().to_le_bytes()
            } else {
                v.to_bits().to_le_bytes()
            }
        };
        h.update(&q64(self.exact_log_z));
        let digest = h.finalize();
        let bytes = digest.as_bytes();
        u64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ])
    }

    pub fn posterior_summary(
        &self,
        node: TtnNodeId,
    ) -> Result<TtnPosteriorSummary, ContractViolation> {
        self.tree.posterior_summary(node)
    }

    pub fn arrival_rate_multiplier(&self, node: TtnNodeId) -> Result<f64, ContractViolation> {
        self.tree.arrival_rate_multiplier(node)
    }

    pub fn sample_inverse_cdf_regime(
        &self,
        node: TtnNodeId,
        u01: f64,
    ) -> Result<EcologicalRegime, ContractViolation> {
        self.tree.sample_inverse_cdf_regime(node, u01)
    }

    pub fn verify_marginal_conservation(&self, tolerance: f64) -> Result<f64, ContractViolation> {
        self.tree.verify_marginal_conservation(tolerance)
    }

    #[inline]
    fn is_wheel_node(&self, idx: usize) -> bool {
        idx == self.tree.root as usize || self.ring_pos[idx] != NO_RING_POS
    }

    /// Recompute eliminated effective potential `e_u` for a wheel node (`root` or ring hub `h_k`).
    /// For `root`, multiplies ONLY non-ring children's `up_msg` (ring hubs are contracted in Step 2).
    /// For a ring hub `h_k`, multiplies ALL children's `up_msg`.
    fn recompute_wheel_effective_phi(&mut self, u: usize) -> ([f64; 4], f64, bool) {
        let is_root = u == self.tree.root as usize;
        let mut e = self.tree.effective_phi(u);
        let mut local_log = 0.0_f64;
        let s0 = normalize4_with_scale(&mut e);
        if s0 <= 0.0 {
            let slot = self.tree.internal_slot[u];
            if slot != NO_INTERNAL_SLOT {
                self.tree.internal_belief_up[slot as usize] = [0.0; 4];
            }
            return ([0.0; 4], f64::NEG_INFINITY, false);
        }
        local_log += s0.ln();

        let start = self.tree.child_offsets[u] as usize;
        let end = self.tree.child_offsets[u + 1] as usize;
        for ci in start..end {
            let c = self.tree.child_indices[ci] as usize;
            if is_root && self.ring_pos[c] != NO_RING_POS {
                continue;
            }
            let uc = self.tree.up_msg[c];
            e[0] *= uc[0];
            e[1] *= uc[1];
            e[2] *= uc[2];
            e[3] *= uc[3];
            let s = normalize4_with_scale(&mut e);
            if s <= 0.0 {
                let slot = self.tree.internal_slot[u];
                if slot != NO_INTERNAL_SLOT {
                    self.tree.internal_belief_up[slot as usize] = [0.0; 4];
                }
                return ([0.0; 4], f64::NEG_INFINITY, false);
            }
            local_log += s.ln();
        }
        let slot = self.tree.internal_slot[u];
        if slot != NO_INTERNAL_SLOT {
            self.tree.internal_belief_up[slot as usize] = e;
        }
        (e, local_log, true)
    }

    #[inline]
    fn wheel_effective_phi(&self, u: usize) -> [f64; ECOLOGICAL_REGIME_COUNT] {
        let slot = self.tree.internal_slot[u];
        if slot != NO_INTERNAL_SLOT {
            self.tree.internal_belief_up[slot as usize]
        } else {
            let mut e = self.tree.effective_phi(u);
            normalize4_safe(&mut e);
            e
        }
    }

    /// Exact 16-lane `(s_root, s_hub0)` transfer-matrix contraction over the `(1 + K)`-node wheel.
    ///
    /// Uses stack storage for `K <= 32` (zero heap allocations!), returning `Some(log_z_wheel)`
    /// on success or `None` if evidence is contradictory (`Z == 0`).
    fn contract_wheel_exact(&mut self) -> Option<f64> {
        let k_len = self.ring_nodes.len();
        let root = self.tree.root as usize;
        let e_r = self.wheel_effective_phi(root);

        // Compute `w_reg[k][s_r][s_k] = e_k[s_k] * edge_psi[h_k][s_r][s_k]`.
        let mut stack_w = [[[0.0_f64; 4]; 4]; STACK_RING_MAX];
        let mut heap_w: Vec<[[f64; 4]; 4]> = Vec::new();
        let w_reg: &mut [[[f64; 4]; 4]] = if k_len <= STACK_RING_MAX {
            &mut stack_w[..k_len]
        } else {
            heap_w.resize(k_len, [[0.0_f64; 4]; 4]);
            &mut heap_w[..]
        };

        for (k, w_slot) in w_reg.iter_mut().enumerate().take(k_len) {
            let hub = self.ring_nodes[k] as usize;
            let e_k = self.wheel_effective_phi(hub);
            let psi = &self.tree.edge_psi[hub].weights;
            for (sr, row) in w_slot.iter_mut().enumerate() {
                for (sk, cell) in row.iter_mut().enumerate() {
                    *cell = e_k[sk] * psi[sr][sk];
                }
            }
        }

        // Forward messages `fwd[k][s_r][s_0][s_k]`.
        let mut stack_fwd = [[[[0.0_f64; 4]; 4]; 4]; STACK_RING_MAX];
        let mut heap_fwd: Vec<[[[f64; 4]; 4]; 4]> = Vec::new();
        let fwd: &mut [[[[f64; 4]; 4]; 4]] = if k_len <= STACK_RING_MAX {
            &mut stack_fwd[..k_len]
        } else {
            heap_fwd.resize(k_len, [[[0.0_f64; 4]; 4]; 4]);
            &mut heap_fwd[..]
        };

        let mut log_z_lane = [[f64::NEG_INFINITY; 4]; 4];
        let mut lane_alive = [[false; 4]; 4];

        // Initialize `k = 0`.
        for sr in 0..4 {
            for s0 in 0..4 {
                let f0 = e_r[sr] * w_reg[0][sr][s0];
                if f0 > 0.0 && f0.is_finite() {
                    lane_alive[sr][s0] = true;
                    log_z_lane[sr][s0] = f0.ln();
                    fwd[0][sr][s0][s0] = 1.0;
                }
            }
        }

        // Forward transfer sweep `k = 1..k_len` batched across all 16 `(sr, s0)` lanes via `ttn_simd`.
        let mut raw_next = [[[0.0_f64; 4]; 4]; 4];
        for k in 1..k_len {
            let rpsi = &self.ring_psi[k - 1].weights;
            crate::ttn_simd::ring_forward_step16(&fwd[k - 1], rpsi, &w_reg[k], &mut raw_next);
            for sr in 0..4 {
                for s0 in 0..4 {
                    if !lane_alive[sr][s0] {
                        continue;
                    }
                    let mut v = raw_next[sr][s0];
                    let sc = normalize4_with_scale(&mut v);
                    if sc > 0.0 {
                        log_z_lane[sr][s0] += sc.ln();
                        fwd[k][sr][s0] = v;
                    } else {
                        lane_alive[sr][s0] = false;
                        log_z_lane[sr][s0] = f64::NEG_INFINITY;
                        fwd[k][sr][s0] = [0.0; 4];
                    }
                }
            }
        }

        // Closing ring edge `k_len - 1 -> 0` fixed at `s0`.
        let close_psi = &self.ring_psi[k_len - 1].weights;
        let mut max_log_z = f64::NEG_INFINITY;
        for sr in 0..4 {
            for s0 in 0..4 {
                if !lane_alive[sr][s0] {
                    continue;
                }
                let last = fwd[k_len - 1][sr][s0];
                let z_close = last[0] * close_psi[0][s0]
                    + last[1] * close_psi[1][s0]
                    + last[2] * close_psi[2][s0]
                    + last[3] * close_psi[3][s0];
                if z_close > 0.0 && z_close.is_finite() {
                    let lz = log_z_lane[sr][s0] + z_close.ln();
                    log_z_lane[sr][s0] = lz;
                    if lz > max_log_z {
                        max_log_z = lz;
                    }
                } else {
                    lane_alive[sr][s0] = false;
                    log_z_lane[sr][s0] = f64::NEG_INFINITY;
                }
            }
        }

        if !max_log_z.is_finite() {
            return None;
        }

        // Exact log-sum-exp across the 16 `(s_r, s_0)` lanes.
        let mut p_lane = [[0.0_f64; 4]; 4];
        let mut z_sum = 0.0_f64;
        for sr in 0..4 {
            for s0 in 0..4 {
                if lane_alive[sr][s0] {
                    let w = (log_z_lane[sr][s0] - max_log_z).exp();
                    p_lane[sr][s0] = w;
                    z_sum += w;
                }
            }
        }
        if !(z_sum.is_finite() && z_sum > 0.0) {
            return None;
        }
        let log_z_wheel = max_log_z + z_sum.ln();
        let inv_z = 1.0 / z_sum;
        for row in &mut p_lane {
            for cell in row.iter_mut() {
                *cell *= inv_z;
            }
        }

        // Exact marginals for root and hub 0 directly from `p_lane`.
        let mut m_root = [0.0_f64; 4];
        let mut m_h0 = [0.0_f64; 4];
        for sr in 0..4 {
            for s0 in 0..4 {
                m_root[sr] += p_lane[sr][s0];
                m_h0[s0] += p_lane[sr][s0];
            }
        }
        normalize4_safe(&mut m_root);
        normalize4_safe(&mut m_h0);
        self.tree.marginals[root] = m_root;
        self.tree.marginals[self.ring_nodes[0] as usize] = m_h0;

        // Backward sweep `k = k_len - 1` down to `1` using O(1) stack state `bwd_cur`.
        let mut bwd_cur = [[[0.0_f64; 4]; 4]; 4];
        for sr in 0..4 {
            for s0 in 0..4 {
                if !lane_alive[sr][s0] {
                    continue;
                }
                let mut col = [
                    close_psi[0][s0],
                    close_psi[1][s0],
                    close_psi[2][s0],
                    close_psi[3][s0],
                ];
                normalize4_safe(&mut col);
                bwd_cur[sr][s0] = col;
            }
        }

        let mut raw_bwd = [[[0.0_f64; 4]; 4]; 4];
        for k in (1..k_len).rev() {
            if k < k_len - 1 {
                let rpsi = &self.ring_psi[k].weights;
                crate::ttn_simd::ring_backward_step16(&bwd_cur, rpsi, &w_reg[k + 1], &mut raw_bwd);
                for sr in 0..4 {
                    for s0 in 0..4 {
                        if !lane_alive[sr][s0] {
                            continue;
                        }
                        let mut b = raw_bwd[sr][s0];
                        let _ = normalize4_with_scale(&mut b);
                        bwd_cur[sr][s0] = b;
                    }
                }
            }

            let mut m_hk = [0.0_f64; 4];
            for sr in 0..4 {
                for s0 in 0..4 {
                    let pl = p_lane[sr][s0];
                    if pl <= 0.0 {
                        continue;
                    }
                    let fk = fwd[k][sr][s0];
                    let bk = bwd_cur[sr][s0];
                    let mut cond = [fk[0] * bk[0], fk[1] * bk[1], fk[2] * bk[2], fk[3] * bk[3]];
                    let sc = normalize4_with_scale(&mut cond);
                    if sc > 0.0 {
                        m_hk[0] += pl * cond[0];
                        m_hk[1] += pl * cond[1];
                        m_hk[2] += pl * cond[2];
                        m_hk[3] += pl * cond[3];
                    }
                }
            }
            normalize4_safe(&mut m_hk);
            self.tree.marginals[self.ring_nodes[k] as usize] = m_hk;
        }

        // Update zero-safe wheel environment `internal_down_msg` for root & ring hubs.
        for u in std::iter::once(root).chain(self.ring_nodes.iter().map(|&h| h as usize)) {
            let slot = self.tree.internal_slot[u];
            if slot != NO_INTERNAL_SLOT {
                let e_u = self.tree.internal_belief_up[slot as usize];
                let m_u = self.tree.marginals[u];
                let mut env = [0.0_f64; 4];
                for s in 0..4 {
                    env[s] = if e_u[s] > CAVITY_DIV_FLOOR {
                        m_u[s] / e_u[s]
                    } else {
                        m_u[s]
                    };
                }
                normalize4_safe(&mut env);
                self.tree.internal_down_msg[slot as usize] = env;
            }
        }

        Some(log_z_wheel)
    }

    /// Propagate exact downward messages from a wheel anchor (`root`'s non-ring children or a
    /// ring hub `h_k`'s entire subtree).
    fn propagate_down_from_wheel_anchor(
        &mut self,
        anchor: usize,
        force_subtree: bool,
        path_nodes: &[u32],
    ) -> usize {
        let is_root = anchor == self.tree.root as usize;
        let mut updated = 0_usize;
        let mut stack = [0_u32; 64];
        let mut sp = 0_usize;
        let mut overflow: Vec<u32> = Vec::new();

        // Seed direct non-wheel children of `anchor`.
        let start = self.tree.child_offsets[anchor] as usize;
        let end = self.tree.child_offsets[anchor + 1] as usize;
        for ci in start..end {
            let c = self.tree.child_indices[ci] as usize;
            if is_root && self.ring_pos[c] != NO_RING_POS {
                continue;
            }
            let cav = self.tree.compute_cavity_for_child(anchor, c);
            let mut d_msg = vec_mat_mul4(cav, &self.tree.edge_psi[c].weights);
            normalize4_safe(&mut d_msg);
            let c_slot = self.tree.internal_slot[c];
            let d_changed = if c_slot != NO_INTERNAL_SLOT {
                let old_d = self.tree.internal_down_msg[c_slot as usize];
                self.tree.internal_down_msg[c_slot as usize] = d_msg;
                max_abs_diff4(d_msg, old_d) > D_SEP_PRUNE_EPS
            } else {
                true
            };
            let bu = self.tree.belief_up_for(c);
            let mut new_m = [
                bu[0] * d_msg[0],
                bu[1] * d_msg[1],
                bu[2] * d_msg[2],
                bu[3] * d_msg[3],
            ];
            normalize4_safe(&mut new_m);
            let m_changed = max_abs_diff4(new_m, self.tree.marginals[c]) > D_SEP_PRUNE_EPS;
            self.tree.marginals[c] = new_m;
            updated += 1;

            if c_slot != NO_INTERNAL_SLOT
                && (force_subtree || d_changed || m_changed || path_nodes.contains(&(c as u32)))
            {
                if sp < stack.len() {
                    stack[sp] = c as u32;
                    sp += 1;
                } else {
                    overflow.push(c as u32);
                }
            }
        }

        while sp > 0 || !overflow.is_empty() {
            let p = if let Some(top) = overflow.pop() {
                top as usize
            } else {
                sp -= 1;
                stack[sp] as usize
            };
            let s = self.tree.child_offsets[p] as usize;
            let e = self.tree.child_offsets[p + 1] as usize;
            for ci in s..e {
                let c = self.tree.child_indices[ci] as usize;
                let cav = self.tree.compute_cavity_for_child(p, c);
                let mut d_msg = vec_mat_mul4(cav, &self.tree.edge_psi[c].weights);
                normalize4_safe(&mut d_msg);
                let c_slot = self.tree.internal_slot[c];
                let d_changed = if c_slot != NO_INTERNAL_SLOT {
                    let old_d = self.tree.internal_down_msg[c_slot as usize];
                    self.tree.internal_down_msg[c_slot as usize] = d_msg;
                    max_abs_diff4(d_msg, old_d) > D_SEP_PRUNE_EPS
                } else {
                    true
                };
                let bu = self.tree.belief_up_for(c);
                let mut new_m = [
                    bu[0] * d_msg[0],
                    bu[1] * d_msg[1],
                    bu[2] * d_msg[2],
                    bu[3] * d_msg[3],
                ];
                normalize4_safe(&mut new_m);
                let m_changed = max_abs_diff4(new_m, self.tree.marginals[c]) > D_SEP_PRUNE_EPS;
                self.tree.marginals[c] = new_m;
                updated += 1;

                if c_slot != NO_INTERNAL_SLOT
                    && (force_subtree || d_changed || m_changed || path_nodes.contains(&(c as u32)))
                {
                    if sp < stack.len() {
                        stack[sp] = c as u32;
                        sp += 1;
                    } else {
                        overflow.push(c as u32);
                    }
                }
            }
        }
        updated
    }

    /// Full exact contraction of the loopy Christaller tree + regional trade ring (`< 1 ms` in
    /// release Rust for 420 nodes + 16 hubs, zero allocations for `K <= 32`).
    pub fn contract_full(&mut self) -> Result<TtnCollapseStats, ContractViolation> {
        if self.ring_nodes.len() < 2 {
            let mut stats = self.tree.contract_full()?;
            self.exact_log_z = self.tree.exact_log_z;
            self.elim_log_z = self.tree.exact_log_z;
            stats.memory_bytes = self.memory_bytes();
            stats.blake3_digest_u64 = self.blake3_digest_u64();
            return Ok(stats);
        }

        let t0 = Instant::now();
        let n = self.tree.node_count();
        let root = self.tree.root as usize;

        // Step 1: Exact bottom-up tree elimination of all non-wheel leaves & towns onto the wheel.
        let mut elim_log_z = 0.0_f64;
        let mut alive = true;
        for idx in (0..n).rev() {
            let u = self.tree.topo_order[idx] as usize;
            if self.is_wheel_node(u) {
                continue;
            }
            let (local_log, ok) = self.tree.recompute_upward_node(u);
            self.tree.local_log_scale[u] = local_log;
            if ok {
                elim_log_z += local_log;
            } else {
                alive = false;
            }
        }

        for k in 0..self.ring_nodes.len() {
            let hub = self.ring_nodes[k] as usize;
            let (_, local_log, ok) = self.recompute_wheel_effective_phi(hub);
            self.tree.local_log_scale[hub] = local_log;
            if ok {
                elim_log_z += local_log;
            } else {
                alive = false;
            }
        }
        let (_, root_log, root_ok) = self.recompute_wheel_effective_phi(root);
        self.tree.local_log_scale[root] = root_log;
        if root_ok {
            elim_log_z += root_log;
        } else {
            alive = false;
        }

        self.elim_log_z = if alive && elim_log_z.is_finite() {
            elim_log_z
        } else {
            f64::NEG_INFINITY
        };

        // Step 2: Exact 16-lane transfer-matrix contraction of the (1 + K)-node wheel.
        let wheel_log_z = if self.elim_log_z.is_finite() {
            self.contract_wheel_exact()
        } else {
            None
        };

        let Some(lz_wheel) = wheel_log_z else {
            self.exact_log_z = f64::NEG_INFINITY;
            self.tree.exact_log_z = f64::NEG_INFINITY;
            for m in &mut self.tree.marginals {
                *m = [0.25; ECOLOGICAL_REGIME_COUNT];
            }
            let conservation_error = self.verify_marginal_conservation(1e-11)?;
            return Ok(TtnCollapseStats {
                memory_bytes: self.memory_bytes(),
                exact_log_z: self.exact_log_z,
                elapsed_us: t0.elapsed().as_secs_f64() * 1e6,
                conservation_error,
                nodes_updated: n,
                blake3_digest_u64: self.blake3_digest_u64(),
            });
        };

        self.exact_log_z = self.elim_log_z + lz_wheel;
        self.tree.exact_log_z = self.exact_log_z;

        // Step 3: Exact downward tree pass from root & all K ring hubs into Town/Village leaves.
        let _ = self.propagate_down_from_wheel_anchor(root, true, &[]);
        for k in 0..self.ring_nodes.len() {
            let hub = self.ring_nodes[k] as usize;
            let _ = self.propagate_down_from_wheel_anchor(hub, true, &[]);
        }

        let conservation_error = self.verify_marginal_conservation(1e-11)?;
        let elapsed_us = t0.elapsed().as_secs_f64() * 1e6;
        Ok(TtnCollapseStats {
            memory_bytes: self.memory_bytes(),
            exact_log_z: self.exact_log_z,
            elapsed_us,
            conservation_error,
            nodes_updated: n,
            blake3_digest_u64: self.blake3_digest_u64(),
        })
    }

    /// Inject observation `evidence` at `node` and perform incremental exact hybrid collapse:
    /// - Step 1 re-eliminates **ONLY** the path from `node` up to its wheel hub (1–3 nodes!).
    /// - Step 2 contracts the `(1 + K)`-node regional trade wheel exactly.
    /// - Step 3 propagates downward into affected Town/Village subtrees with exact pruning.
    pub fn observe_and_collapse_path(
        &mut self,
        node: TtnNodeId,
        evidence: TtnObservationEvidence,
    ) -> Result<TtnCollapseStats, ContractViolation> {
        if self.ring_nodes.len() < 2 {
            let mut stats = self.tree.observe_and_collapse_path(node, evidence)?;
            self.exact_log_z = self.tree.exact_log_z;
            self.elim_log_z = self.tree.exact_log_z;
            stats.memory_bytes = self.memory_bytes();
            stats.blake3_digest_u64 = self.blake3_digest_u64();
            return Ok(stats);
        }

        let idx = node.index();
        verify_requires(
            "req_hybrid_observe_node_bounds",
            idx < self.node_count(),
            "observation node out of bounds",
        )?;
        evidence.validate()?;

        let t0 = Instant::now();
        if evidence.is_unobserved() {
            self.tree.observations.remove(&node.0);
        } else {
            self.tree
                .observations
                .insert(node.0, evidence.likelihood_vector());
        }

        if !self.elim_log_z.is_finite() || !self.exact_log_z.is_finite() {
            return self.contract_full();
        }

        // Snapshot previous wheel marginals to prune untouched subtrees cleanly in Step 3.
        let root = self.tree.root as usize;
        let k_len = self.ring_nodes.len();
        let prev_root_m = self.tree.marginals[root];
        let mut stack_prev_hub = [[0.0_f64; 4]; STACK_RING_MAX];
        let mut heap_prev_hub: Vec<[f64; 4]> = Vec::new();
        let prev_hub_m: &mut [[f64; 4]] = if k_len <= STACK_RING_MAX {
            &mut stack_prev_hub[..k_len]
        } else {
            heap_prev_hub.resize(k_len, [0.0; 4]);
            &mut heap_prev_hub[..]
        };
        for (k, slot) in prev_hub_m.iter_mut().enumerate().take(k_len) {
            *slot = self.tree.marginals[self.ring_nodes[k] as usize];
        }

        // Incremental Step 1: climb ONLY from `idx` until reaching a wheel node (`root` or `h_k`).
        let mut path_buf = [u32::MAX; 64];
        let mut path_len = 0_usize;
        let mut cur = idx;
        let mut wheel_anchor = root;
        let mut path_alive = true;
        loop {
            if path_len < path_buf.len() {
                path_buf[path_len] = cur as u32;
                path_len += 1;
            }
            let old_local = self.tree.local_log_scale[cur];
            if self.is_wheel_node(cur) {
                let (_, new_local, ok) = self.recompute_wheel_effective_phi(cur);
                self.tree.local_log_scale[cur] = new_local;
                if !ok || !new_local.is_finite() {
                    path_alive = false;
                } else {
                    self.elim_log_z += new_local - old_local;
                }
                wheel_anchor = cur;
                break;
            } else {
                let (new_local, ok) = self.tree.recompute_upward_node(cur);
                self.tree.local_log_scale[cur] = new_local;
                if !ok || !new_local.is_finite() {
                    path_alive = false;
                    break;
                }
                self.elim_log_z += new_local - old_local;
                let p = self.tree.parents[cur];
                if p < 0 {
                    break;
                }
                cur = p as usize;
            }
        }

        if !path_alive || !self.elim_log_z.is_finite() {
            return self.contract_full();
        }

        // Exact Step 2: contract the (1 + K)-node regional trade wheel.
        let Some(lz_wheel) = self.contract_wheel_exact() else {
            return self.contract_full();
        };
        self.exact_log_z = self.elim_log_z + lz_wheel;
        self.tree.exact_log_z = self.exact_log_z;

        // Exact Step 3: downward propagation from wheel anchors whose marginal or subtree changed.
        let mut nodes_updated = 1 + k_len;
        let path_slice = &path_buf[..path_len];
        let root_changed = max_abs_diff4(self.tree.marginals[root], prev_root_m) > D_SEP_PRUNE_EPS;
        if root_changed || wheel_anchor == root {
            nodes_updated += self.propagate_down_from_wheel_anchor(root, false, path_slice);
        }
        for (k, prev_m) in prev_hub_m.iter().enumerate().take(k_len) {
            let hub = self.ring_nodes[k] as usize;
            let hub_changed = max_abs_diff4(self.tree.marginals[hub], *prev_m) > D_SEP_PRUNE_EPS;
            if hub_changed || wheel_anchor == hub {
                nodes_updated += self.propagate_down_from_wheel_anchor(hub, false, path_slice);
            }
        }

        let conservation_error = self.verify_marginal_conservation(1e-11)?;
        let elapsed_us = t0.elapsed().as_secs_f64() * 1e6;
        Ok(TtnCollapseStats {
            memory_bytes: self.memory_bytes(),
            exact_log_z: self.exact_log_z,
            elapsed_us,
            conservation_error,
            nodes_updated,
            blake3_digest_u64: self.blake3_digest_u64(),
        })
    }

    /// Clear all observations and re-contract the exact prior over the loopy wheel + tree.
    pub fn clear_observations(&mut self) -> Result<TtnCollapseStats, ContractViolation> {
        self.tree.observations.clear();
        self.contract_full()
    }
}

fn partition_settlements_by_tier(
    settlements: &[Settlement],
) -> (usize, Vec<usize>, Vec<usize>, Vec<usize>) {
    let metro_idx = settlements
        .iter()
        .enumerate()
        .filter(|(_, s)| s.kind == SettlementKind::Metro)
        .max_by_key(|(_, s)| (s.radius, std::cmp::Reverse(s.id)))
        .or_else(|| {
            settlements
                .iter()
                .enumerate()
                .max_by_key(|(_, s)| (s.kind, s.radius, std::cmp::Reverse(s.id)))
        })
        .map_or(0, |(idx, _)| idx);

    let mut regionals = Vec::new();
    let mut towns = Vec::new();
    let mut villages = Vec::new();
    for (idx, s) in settlements.iter().enumerate() {
        if idx == metro_idx {
            continue;
        }
        match s.kind {
            SettlementKind::Metro | SettlementKind::Regional => regionals.push(idx),
            SettlementKind::Town => towns.push(idx),
            SettlementKind::Village => villages.push(idx),
        }
    }
    (metro_idx, regionals, towns, villages)
}

fn nearest_ordered_index(
    ordered: &[Settlement],
    range: std::ops::Range<usize>,
    target: Point,
) -> usize {
    let mut best_idx = range.start;
    let mut best_key = (i128::MAX, u32::MAX);
    for idx in range {
        let s = ordered[idx];
        let dx = i128::from(s.center.x) - i128::from(target.x);
        let dy = i128::from(s.center.y) - i128::from(target.y);
        let key = (dx * dx + dy * dy, s.id);
        if key < best_key {
            best_key = key;
            best_idx = idx;
        }
    }
    best_idx
}

#[inline]
fn euclidean_distance_km(a: Point, b: Point) -> f64 {
    let dx = f64::from(a.x) - f64::from(b.x);
    let dy = f64::from(a.y) - f64::from(b.y);
    (dx * dx + dy * dy).sqrt() / 1_000.0
}

fn sample_macro_prior_at_point(
    macro_priors: &Xar<SurveyMacroCell>,
    grid_dim: usize,
    point: Point,
) -> Option<&SurveyMacroCell> {
    let count = macro_priors.len();
    if count == 0 {
        return None;
    }
    let dim = grid_dim.max(1);
    let nx = ((f64::from(point.x) - f64::from(REGION_MIN_X)) / f64::from(REGION_WIDTH))
        .clamp(0.0, 0.999_999);
    let ny = ((f64::from(point.y) - f64::from(REGION_MIN_Y)) / f64::from(REGION_HEIGHT))
        .clamp(0.0, 0.999_999);
    let gx = ((nx * dim as f64).floor() as usize).min(dim - 1);
    let gy = ((ny * dim as f64).floor() as usize).min(dim - 1);
    let idx = (gy * dim + gx).min(count - 1);
    macro_priors.get(idx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pseudo_survey::{OntologicalSurveySynthesizer, PseudoSurveyParams};

    /// Exact brute-force `4^10 = 1,048,576`-state oracle with Neumaier compensated summation for
    /// 53-bit `f64` ground truth on any 10-node tree or loopy graph.
    fn brute_force_n10_exact(
        tree: &ChristallerTtn,
        extra_edges: &[(usize, usize, TtnEdgeCoupling)],
        obs: Option<(usize, EcologicalRegime)>,
    ) -> ([[f64; 4]; 10], f64) {
        assert_eq!(tree.node_count(), 10);
        let mut log_phi = [[f64::NEG_INFINITY; 4]; 10];
        for (i, log_row) in log_phi.iter_mut().enumerate() {
            let mut phi = tree.unary_phi(TtnNodeId(i as u32)).expect("phi");
            if let Some((onode, ostate)) = obs
                && onode == i
            {
                let v = phi[ostate.index()];
                phi = [0.0; 4];
                phi[ostate.index()] = v;
            }
            for (dst, &v) in log_row.iter_mut().zip(phi.iter()) {
                if v > 0.0 {
                    *dst = v.ln();
                }
            }
        }

        let mut tree_edges = Vec::with_capacity(9);
        for c in 1..10 {
            let p = tree.parent_of(TtnNodeId(c as u32)).expect("parent").index();
            let psi = tree.edge_coupling(TtnNodeId(c as u32)).expect("psi");
            let mut lpsi = [[f64::NEG_INFINITY; 4]; 4];
            for (lrow, prow) in lpsi.iter_mut().zip(psi.weights.iter()) {
                for (dst, &w) in lrow.iter_mut().zip(prow.iter()) {
                    if w > 0.0 {
                        *dst = w.ln();
                    }
                }
            }
            tree_edges.push((p, c, lpsi));
        }

        let mut loop_edges = Vec::with_capacity(extra_edges.len());
        for (u, v, psi) in extra_edges {
            let mut lpsi = [[f64::NEG_INFINITY; 4]; 4];
            for (lrow, prow) in lpsi.iter_mut().zip(psi.weights.iter()) {
                for (dst, &w) in lrow.iter_mut().zip(prow.iter()) {
                    if w > 0.0 {
                        *dst = w.ln();
                    }
                }
            }
            loop_edges.push((*u, *v, lpsi));
        }

        let total_states: u32 = 1 << 20; // 4^10 = 1,048,576

        // Pass 1: find exact max log-weight without allocating an 8 MB buffer.
        let mut max_lp = f64::NEG_INFINITY;
        for cfg in 0..total_states {
            let mut lp = 0.0_f64;
            let mut digits = [0_usize; 10];
            let mut valid = true;
            for i in 0..10 {
                let d = ((cfg >> (2 * i)) & 3) as usize;
                digits[i] = d;
                let term = log_phi[i][d];
                if !term.is_finite() {
                    valid = false;
                    break;
                }
                lp += term;
            }
            if !valid {
                continue;
            }
            for &(p, c, ref lpsi) in &tree_edges {
                lp += lpsi[digits[p]][digits[c]];
            }
            for &(u, v, ref lpsi) in &loop_edges {
                lp += lpsi[digits[u]][digits[v]];
            }
            if lp > max_lp {
                max_lp = lp;
            }
        }

        // Pass 2: Neumaier compensated accumulation of Z and all 10x4 marginals.
        let mut z_sum = 0.0_f64;
        let mut z_comp = 0.0_f64;
        let mut m_sum = [[0.0_f64; 4]; 10];
        let mut m_comp = [[0.0_f64; 4]; 10];

        for cfg in 0..total_states {
            let mut lp = 0.0_f64;
            let mut digits = [0_usize; 10];
            let mut valid = true;
            for i in 0..10 {
                let d = ((cfg >> (2 * i)) & 3) as usize;
                digits[i] = d;
                let term = log_phi[i][d];
                if !term.is_finite() {
                    valid = false;
                    break;
                }
                lp += term;
            }
            if !valid {
                continue;
            }
            for &(p, c, ref lpsi) in &tree_edges {
                lp += lpsi[digits[p]][digits[c]];
            }
            for &(u, v, ref lpsi) in &loop_edges {
                lp += lpsi[digits[u]][digits[v]];
            }
            let w = (lp - max_lp).exp();

            let t = z_sum + w;
            if z_sum.abs() >= w.abs() {
                z_comp += (z_sum - t) + w;
            } else {
                z_comp += (w - t) + z_sum;
            }
            z_sum = t;

            for i in 0..10 {
                let d = digits[i];
                let s = m_sum[i][d];
                let tm = s + w;
                if s.abs() >= w.abs() {
                    m_comp[i][d] += (s - tm) + w;
                } else {
                    m_comp[i][d] += (w - tm) + s;
                }
                m_sum[i][d] = tm;
            }
        }

        let z_total = z_sum + z_comp;
        let log_z = max_lp + z_total.ln();
        let mut marginals = [[0.0_f64; 4]; 10];
        for i in 0..10 {
            for s in 0..4 {
                marginals[i][s] = (m_sum[i][s] + m_comp[i][s]) / z_total;
            }
        }
        (marginals, log_z)
    }

    fn max_and_mean_l1(
        got: &[[f64; 4]],
        expected: &[[f64; 4]],
        skip_node: Option<usize>,
    ) -> (f64, f64) {
        let mut max_l1 = 0.0_f64;
        let mut sum_l1 = 0.0_f64;
        let mut count = 0_usize;
        for (i, (g, e)) in got.iter().zip(expected.iter()).enumerate() {
            if skip_node == Some(i) {
                continue;
            }
            let l1 = (g[0] - e[0]).abs()
                + (g[1] - e[1]).abs()
                + (g[2] - e[2]).abs()
                + (g[3] - e[3]).abs();
            if l1 > max_l1 {
                max_l1 = l1;
            }
            sum_l1 += l1;
            count += 1;
        }
        (max_l1, sum_l1 / (count.max(1) as f64))
    }

    #[test]
    fn unit1_n10_tree_matches_exact_4_pow_10_brute_force_and_crushes_independent_marginals() {
        let survey =
            OntologicalSurveySynthesizer::synthesize(&PseudoSurveyParams::for_seed(573_114));
        let bid_rents: Vec<f64> = survey
            .spatial_field
            .cells
            .iter()
            .map(|c| f64::from(c.bid_rent_01))
            .collect();

        let mut ttn = ChristallerTtn::build_synthetic_christaller(573_114, 10, &bid_rents)
            .expect("build N=10 ChristallerTtn");

        // Unconditional marginals (used to build the independent-marginals baseline!).
        let (bf_uncond, bf_uncond_logz) = brute_force_n10_exact(&ttn, &[], None);
        let (uncond_max_l1, _) = max_and_mean_l1(ttn.marginals(), &bf_uncond, None);
        assert!(
            uncond_max_l1 < 1e-12,
            "unconditional N=10 TTN max L1 error {uncond_max_l1:e} exceeded 1e-12"
        );
        assert!(
            (ttn.exact_log_z() - bf_uncond_logz).abs() < 1e-11,
            "unconditional log_z error {:e} exceeded 1e-11",
            (ttn.exact_log_z() - bf_uncond_logz).abs()
        );

        // Hard observation: Regional #1 observed `Stressed` (matches #145 Exp 1a!).
        let obs_node = TtnNodeId(1);
        let obs_regime = EcologicalRegime::Stressed;
        let (bf_cond, bf_cond_logz) = brute_force_n10_exact(&ttn, &[], Some((1, obs_regime)));

        // Independent marginals baseline: clamps node 1, leaves all other nodes at prior marginals.
        let mut indep = bf_uncond;
        indep[1] = [0.0, 0.0, 0.0, 1.0];
        let (indep_max_l1, indep_mean_l1) = max_and_mean_l1(&indep, &bf_cond, Some(1));

        // 1. Incremental path collapse matches exact 4^10 brute force to < 1e-12!
        let path_stats = ttn
            .observe_and_collapse_path(obs_node, TtnObservationEvidence::hard(obs_regime))
            .expect("incremental path collapse");
        let (path_max_l1, path_mean_l1) = max_and_mean_l1(ttn.marginals(), &bf_cond, Some(1));
        let path_logz_err = (path_stats.exact_log_z - bf_cond_logz).abs();

        // 2. Full re-contraction matches exact 4^10 brute force to < 1e-12!
        let full_stats = ttn.contract_full().expect("full N=10 collapse");
        let (full_max_l1, full_mean_l1) = max_and_mean_l1(ttn.marginals(), &bf_cond, Some(1));
        let full_logz_err = (full_stats.exact_log_z - bf_cond_logz).abs();

        println!(
            "[P23 N=10 Tree] indep_mean_l1={indep_mean_l1:.6} indep_max_l1={indep_max_l1:.6} | \
             TTN_path max_l1={path_max_l1:.3e} mean_l1={path_mean_l1:.3e} logz_err={path_logz_err:.3e} | \
             TTN_full max_l1={full_max_l1:.3e} mean_l1={full_mean_l1:.3e} logz_err={full_logz_err:.3e}"
        );

        assert!(path_max_l1 < 1e-12, "path max L1 {path_max_l1:e} >= 1e-12");
        assert!(full_max_l1 < 1e-12, "full max L1 {full_max_l1:e} >= 1e-12");
        assert!(
            path_logz_err < 1e-11,
            "path logZ err {path_logz_err:e} >= 1e-11"
        );
        assert!(
            full_logz_err < 1e-11,
            "full logZ err {full_logz_err:e} >= 1e-11"
        );
        assert!(
            indep_mean_l1 / path_mean_l1.max(1e-16) >= 1e10,
            "TTN must beat independent marginals by >= 10^10x (got {:.2e}x)",
            indep_mean_l1 / path_mean_l1.max(1e-16)
        );
        assert!(path_stats.conservation_error < 1e-12);
    }

    #[test]
    fn unit2_n10_loopy_wheel_hybrid_ring_matches_exact_brute_force_while_tree_only_drops_loops() {
        let survey =
            OntologicalSurveySynthesizer::synthesize(&PseudoSurveyParams::for_seed(573_114));
        let bid_rents: Vec<f64> = survey
            .spatial_field
            .cells
            .iter()
            .map(|c| f64::from(c.bid_rent_01))
            .collect();

        let mut hybrid =
            HybridRingTtn::build_synthetic_christaller_ring(573_114, 10, &bid_rents, 0.90)
                .expect("build N=10 loopy wheel HybridRingTtn");
        let mut tree_only = hybrid.to_tree_only().expect("extract pure tree");

        // Extract the 3 regional shortcut ring edges (1->2, 2->3, 3->1) for brute-force ground truth.
        let rnodes = hybrid.ring_nodes();
        assert_eq!(rnodes, &[1, 2, 3]);
        let extra_edges: Vec<(usize, usize, TtnEdgeCoupling)> = (0..3)
            .map(|k| {
                (
                    rnodes[k] as usize,
                    rnodes[(k + 1) % 3] as usize,
                    hybrid.ring_couplings()[k],
                )
            })
            .collect();

        // Test 1: Hard observation on Regional hub #1 (`Stressed`).
        let (bf_cond, bf_logz) = brute_force_n10_exact(
            hybrid.tree(),
            &extra_edges,
            Some((1, EcologicalRegime::Stressed)),
        );

        let h_path = hybrid
            .observe_and_collapse_path(
                TtnNodeId(1),
                TtnObservationEvidence::hard(EcologicalRegime::Stressed),
            )
            .expect("hybrid path collapse");
        let (h_path_max_l1, h_path_mean_l1) =
            max_and_mean_l1(hybrid.marginals(), &bf_cond, Some(1));
        let h_path_logz_err = (h_path.exact_log_z - bf_logz).abs();

        let h_full = hybrid.contract_full().expect("hybrid full collapse");
        let (h_full_max_l1, _) = max_and_mean_l1(hybrid.marginals(), &bf_cond, Some(1));
        let h_full_logz_err = (h_full.exact_log_z - bf_logz).abs();

        // Honest negative control: tree-only TTN drops the 3 regional loop shortcuts and MUST show
        // substantial error (> 0.05 L1)!
        let _ = tree_only
            .observe_and_collapse_path(
                TtnNodeId(1),
                TtnObservationEvidence::hard(EcologicalRegime::Stressed),
            )
            .expect("tree-only collapse");
        let (tree_max_l1, tree_mean_l1) = max_and_mean_l1(tree_only.marginals(), &bf_cond, Some(1));

        println!(
            "[P23 N=10 Loopy Wheel (+3 shortcuts)] tree_only mean_l1={tree_mean_l1:.6} max_l1={tree_max_l1:.6} | \
             HybridRingTtn path max_l1={h_path_max_l1:.3e} mean_l1={h_path_mean_l1:.3e} logz_err={h_path_logz_err:.3e} | \
             full max_l1={h_full_max_l1:.3e} logz_err={h_full_logz_err:.3e}"
        );

        assert!(
            h_path_max_l1 < 1e-12,
            "HybridRingTtn path max L1 {h_path_max_l1:e} >= 1e-12"
        );
        assert!(
            h_full_max_l1 < 1e-12,
            "HybridRingTtn full max L1 {h_full_max_l1:e} >= 1e-12"
        );
        assert!(
            h_path_logz_err < 1e-11,
            "HybridRingTtn path logZ err {h_path_logz_err:e} >= 1e-11"
        );
        assert!(
            h_full_logz_err < 1e-11,
            "HybridRingTtn full logZ err {h_full_logz_err:e} >= 1e-11"
        );
        assert!(
            tree_mean_l1 > 0.05,
            "tree-only baseline should honestly exhibit >0.05 L1 loop error (got {tree_mean_l1:.4})"
        );

        // Test 2: Also verify leaf observation (Town #6 observed `Boom`) on the loopy wheel!
        let _ = hybrid.clear_observations().expect("clear");
        let (bf_leaf, bf_leaf_logz) = brute_force_n10_exact(
            hybrid.tree(),
            &extra_edges,
            Some((6, EcologicalRegime::Boom)),
        );
        let leaf_stats = hybrid
            .observe_and_collapse_path(
                TtnNodeId(6),
                TtnObservationEvidence::hard(EcologicalRegime::Boom),
            )
            .expect("hybrid leaf path collapse");
        let (leaf_max_l1, _) = max_and_mean_l1(hybrid.marginals(), &bf_leaf, Some(6));
        assert!(
            leaf_max_l1 < 1e-12,
            "HybridRingTtn leaf-observation max L1 {leaf_max_l1:e} >= 1e-12"
        );
        assert!(
            (leaf_stats.exact_log_z - bf_leaf_logz).abs() < 1e-11,
            "HybridRingTtn leaf-observation logZ err {:e} >= 1e-11",
            (leaf_stats.exact_log_z - bf_leaf_logz).abs()
        );
    }

    #[test]
    fn unit3_full_420_christaller_tree_and_16_hub_ring_memory_conservation_and_latency() {
        let survey =
            OntologicalSurveySynthesizer::synthesize(&PseudoSurveyParams::for_seed(573_114));
        let bid_rents: Vec<f64> = survey
            .spatial_field
            .cells
            .iter()
            .map(|c| f64::from(c.bid_rent_01))
            .collect();

        // 1. Pure 420-node ChristallerTtn (1 Metro / 16 Regional / 108 Town / 295 Village).
        let mut tree = ChristallerTtn::build_synthetic_christaller(573_114, 420, &bid_rents)
            .expect("build 420-node ChristallerTtn");
        assert_eq!(tree.node_count(), 420);
        let tree_mem = tree.memory_bytes();
        assert!(
            tree_mem < TTN_MAX_MEMORY_BUDGET_BYTES,
            "420-node ChristallerTtn RAM {tree_mem} B exceeded 128 KB budget"
        );

        let reps = 50_usize;
        let t_tree_full = Instant::now();
        let mut last_tree_full = tree.contract_full().expect("tree full");
        for _ in 1..reps {
            last_tree_full = tree.contract_full().expect("tree full rep");
        }
        let tree_full_avg_us = t_tree_full.elapsed().as_secs_f64() * 1e6 / (reps as f64);

        let village_node = TtnNodeId(310);
        let t_tree_path = Instant::now();
        let mut last_tree_path = tree
            .observe_and_collapse_path(
                village_node,
                TtnObservationEvidence::hard(EcologicalRegime::Stressed),
            )
            .expect("tree path");
        for r in 1..reps {
            let reg = EcologicalRegime::ALL[r % 4];
            last_tree_path = tree
                .observe_and_collapse_path(village_node, TtnObservationEvidence::hard(reg))
                .expect("tree path rep");
        }
        let tree_path_avg_us = t_tree_path.elapsed().as_secs_f64() * 1e6 / (reps as f64);

        // Verify incremental path collapse agrees with cold full contraction to < 1e-12 on all 420 nodes!
        let path_marginals = tree.marginals().to_vec();
        let path_logz = last_tree_path.exact_log_z;
        let cold_stats = tree.contract_full().expect("tree cold check");
        let (diff_max, _) = max_and_mean_l1(&path_marginals, tree.marginals(), None);
        assert!(
            diff_max < 1e-12,
            "420-node tree path vs full diff {diff_max:e} >= 1e-12"
        );
        assert!(
            (path_logz - cold_stats.exact_log_z).abs() < 1e-11,
            "420-node tree path vs full logZ diff {:e} >= 1e-11",
            (path_logz - cold_stats.exact_log_z).abs()
        );

        // 2. Full 420-node HybridRingTtn (+16 regional trade-ring shortcuts).
        let mut hybrid =
            HybridRingTtn::build_synthetic_christaller_ring(573_114, 420, &bid_rents, 0.80)
                .expect("build 420-node HybridRingTtn");
        assert_eq!(hybrid.node_count(), 420);
        assert_eq!(hybrid.ring_nodes().len(), 16);
        let hybrid_mem = hybrid.memory_bytes();
        assert!(
            hybrid_mem < TTN_MAX_MEMORY_BUDGET_BYTES,
            "420-node HybridRingTtn RAM {hybrid_mem} B exceeded 128 KB budget"
        );

        let t_hyb_full = Instant::now();
        let mut last_hyb_full = hybrid.contract_full().expect("hybrid full");
        for _ in 1..reps {
            last_hyb_full = hybrid.contract_full().expect("hybrid full rep");
        }
        let hyb_full_avg_us = t_hyb_full.elapsed().as_secs_f64() * 1e6 / (reps as f64);

        let t_hyb_path = Instant::now();
        let mut last_hyb_path = hybrid
            .observe_and_collapse_path(
                village_node,
                TtnObservationEvidence::hard(EcologicalRegime::Stressed),
            )
            .expect("hybrid path");
        for r in 1..reps {
            let reg = EcologicalRegime::ALL[r % 4];
            last_hyb_path = hybrid
                .observe_and_collapse_path(village_node, TtnObservationEvidence::hard(reg))
                .expect("hybrid path rep");
        }
        let hyb_path_avg_us = t_hyb_path.elapsed().as_secs_f64() * 1e6 / (reps as f64);

        // Verify incremental hybrid path collapse agrees with full hybrid contraction to < 1e-12!
        let h_path_marginals = hybrid.marginals().to_vec();
        let h_path_logz = last_hyb_path.exact_log_z;
        let h_cold = hybrid.contract_full().expect("hybrid cold check");
        let (h_diff_max, _) = max_and_mean_l1(&h_path_marginals, hybrid.marginals(), None);
        assert!(
            h_diff_max < 1e-12,
            "420-node hybrid path vs full diff {h_diff_max:e} >= 1e-12"
        );
        assert!(
            (h_path_logz - h_cold.exact_log_z).abs() < 1e-11,
            "420-node hybrid path vs full logZ diff {:e} >= 1e-11",
            (h_path_logz - h_cold.exact_log_z).abs()
        );

        // Verify finite normalized posteriors & exact conservation across all 420 nodes.
        assert!(last_tree_full.exact_log_z.is_finite());
        assert!(last_hyb_full.exact_log_z.is_finite());
        let cons_tree = tree
            .verify_marginal_conservation(1e-12)
            .expect("tree conservation");
        let cons_hyb = hybrid
            .verify_marginal_conservation(1e-12)
            .expect("hybrid conservation");
        assert!(cons_tree < 1e-12);
        assert!(cons_hyb < 1e-12);

        for i in 0..420 {
            let m = hybrid
                .marginal(TtnNodeId(i as u32))
                .expect("marginal present");
            let s = m[0] + m[1] + m[2] + m[3];
            assert!(
                m.iter().all(|v| v.is_finite() && *v >= 0.0) && (s - 1.0).abs() < 1e-12,
                "node {i} invalid posterior {m:?}"
            );
        }

        println!(
            "[P23 N=420 Christaller+16Hub] tree_ram={} B ({:.2} KB) hybrid_ram={} B ({:.2} KB) | \
             tree_full={:.2} us tree_path={:.2} us | hybrid_full={:.2} us hybrid_path={:.2} us | \
             logZ_tree={:.4} logZ_hybrid={:.4} cons_err={:.2e}",
            tree_mem,
            tree_mem as f64 / 1024.0,
            hybrid_mem,
            hybrid_mem as f64 / 1024.0,
            tree_full_avg_us,
            tree_path_avg_us,
            hyb_full_avg_us,
            hyb_path_avg_us,
            last_tree_full.exact_log_z,
            last_hyb_full.exact_log_z,
            cons_hyb
        );

        // In release builds, assert the strict latency gates (< 500 us full tree, < 50 us path,
        // < 1000 us full 16-hub hybrid ring)!
        if !cfg!(debug_assertions) {
            assert!(
                tree_full_avg_us < 500.0,
                "release 420-node ChristallerTtn full collapse {tree_full_avg_us:.2} us >= 500 us"
            );
            assert!(
                tree_path_avg_us < 50.0,
                "release 420-node ChristallerTtn path collapse {tree_path_avg_us:.2} us >= 50 us"
            );
            assert!(
                hyb_full_avg_us < 1000.0,
                "release 420-node HybridRingTtn full collapse {hyb_full_avg_us:.2} us >= 1000 us"
            );
        }
    }

    #[test]
    fn blake3_digest_serde_roundtrip_and_inverse_cdf_sampler_are_exact() {
        let mut hybrid =
            HybridRingTtn::build_synthetic_christaller_ring(42, 10, &[0.8, 0.5, 0.3, 0.15], 0.85)
                .expect("build hybrid");
        let digest_before = hybrid.blake3_digest_u64();

        let _ = hybrid
            .observe_and_collapse_path(
                TtnNodeId(2),
                TtnObservationEvidence::soft([0.95, 0.60, 0.20, 0.10]).expect("soft"),
            )
            .expect("soft observe");
        let digest_after = hybrid.blake3_digest_u64();
        assert_ne!(
            digest_before, digest_after,
            "BLAKE3 digest must reflect posterior change"
        );

        // Serde JSON round-trip preserves exact topology, marginals (< 1e-14), exact_log_z,
        // and bit-identical BLAKE3 state digest.
        let json = serde_json::to_string(&hybrid).expect("serialize HybridRingTtn");
        let mut decoded: HybridRingTtn =
            serde_json::from_str(&json).expect("deserialize HybridRingTtn");
        assert_eq!(decoded.node_count(), hybrid.node_count());
        assert_eq!(decoded.ring_nodes(), hybrid.ring_nodes());
        assert_eq!(decoded.blake3_digest_u64(), digest_after);
        assert!(
            (decoded.exact_log_z() - hybrid.exact_log_z()).abs() < 1e-13,
            "serde log_z drift {:e}",
            (decoded.exact_log_z() - hybrid.exact_log_z()).abs()
        );
        let (serde_max_l1, _) = max_and_mean_l1(decoded.marginals(), hybrid.marginals(), None);
        assert!(
            serde_max_l1 < 1e-14,
            "serde marginal drift {serde_max_l1:e}"
        );
        let recontracted = decoded.contract_full().expect("recontract decoded");
        assert_eq!(recontracted.blake3_digest_u64, digest_after);

        // Inverse-CDF sampler empirically matches exact conditional posterior probabilities.
        let target = TtnNodeId(0);
        let p_exact = hybrid.marginal(target).expect("root marginal");
        let samples = 4_000_usize;
        let mut counts = [0_usize; 4];
        for i in 0..samples {
            let u = (i as f64 + 0.5) / (samples as f64);
            let reg = hybrid
                .sample_inverse_cdf_regime(target, u)
                .expect("inverse-CDF sample");
            counts[reg.index()] += 1;
        }
        for s in 0..4 {
            let emp = counts[s] as f64 / samples as f64;
            assert!(
                (emp - p_exact[s]).abs() < 2e-3,
                "inverse-CDF frequency {emp:.5} drifted from exact marginal {:.5}",
                p_exact[s]
            );
        }

        // Entanglement directionality: observing Regional #1 Boom vs Stressed must increase vs
        // decrease neighboring Regional #2's conditional P21 arrival rate multiplier!
        let mut boom_net = hybrid.clone();
        let _ = boom_net.clear_observations().expect("clear");
        let _ = boom_net
            .observe_and_collapse_path(
                TtnNodeId(1),
                TtnObservationEvidence::hard(EcologicalRegime::Boom),
            )
            .expect("boom");
        let rate_when_boom = boom_net
            .arrival_rate_multiplier(TtnNodeId(2))
            .expect("rate");

        let mut stress_net = hybrid.clone();
        let _ = stress_net.clear_observations().expect("clear");
        let _ = stress_net
            .observe_and_collapse_path(
                TtnNodeId(1),
                TtnObservationEvidence::hard(EcologicalRegime::Stressed),
            )
            .expect("stressed");
        let rate_when_stressed = stress_net
            .arrival_rate_multiplier(TtnNodeId(2))
            .expect("rate");

        assert!(
            rate_when_boom > rate_when_stressed + 0.10,
            "regional trade ring must propagate ecological regime to neighbor arrival rate \
             (boom={rate_when_boom:.4} vs stressed={rate_when_stressed:.4})"
        );
    }

    #[test]
    fn hybrid_ring_ttn_builds_directly_from_real_regional_world_420_settlements() {
        let mut features = worldgen::regional::WorldFeatures::for_version(
            worldgen::regional::LEGACY_REGION_GENERATOR_VERSION,
        );
        features.pcg_v2 = true;
        features.urban_planning_v1 = true;
        let region = worldgen::regional::RegionalWorld::with_features(
            42,
            worldgen::regional::LEGACY_REGION_GENERATOR_VERSION,
            features,
        )
        .expect("in-memory RegionalWorld");
        let params = PseudoSurveyParams::inferred_from_regional_world(&region);
        let dataset = OntologicalSurveySynthesizer::synthesize(&params);

        let mut ttn = HybridRingTtn::from_regional_world(
            &region,
            &dataset.spatial_field.cells,
            dataset.spatial_field.width.max(1),
        )
        .expect("build HybridRingTtn from RegionalWorld");

        let settlements = region.atlas().settlements();
        assert_eq!(ttn.node_count(), settlements.len());
        assert_eq!(ttn.ring_nodes().len(), 16);
        assert!(
            ttn.memory_bytes() < TTN_MAX_MEMORY_BUDGET_BYTES,
            "real RegionalWorld HybridRingTtn RAM {} B >= 128 KB",
            ttn.memory_bytes()
        );
        assert!(ttn.verify_marginal_conservation(1e-12).expect("cons") < 1e-12);

        // Observe nearest settlement to spawn and confirm finite exact propagation.
        let nearest = ttn
            .nearest_node_for_point(region.spawn())
            .expect("nearest settlement");
        let stats = ttn
            .observe_and_collapse_path(
                nearest,
                TtnObservationEvidence::hard(EcologicalRegime::Boom),
            )
            .expect("observe nearest");
        assert!(stats.exact_log_z.is_finite());
        assert!(stats.conservation_error < 1e-12);
    }
}
