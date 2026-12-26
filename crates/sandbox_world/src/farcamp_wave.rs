//! `P21` *Farcamp* Reversible Wave Ecology — Reverse-PCG Wave-Function Fold-Up,
//! Closed-Form `O(1)` `dt` Catch-Up, Deterministic Inverse-CDF Poisson Event Clock,
//! and Conserved Cross-Cell Entanglement.
//!
//! # Critical Architectural Redline (Hybrid Simulation Boundary)
//! - Strictly models **non-citizen unobserved wilderness domains**:
//!   1. Wilderness fauna (`crate::fauna::AnimalAgent`, 12 species),
//!   2. Wild flora / forage regeneration biomass,
//!   3. Forensic continuum scars (exponential weathering matching `physics_kinetics::continuum_healing_alpha`),
//!   4. Pre-entry transient wilderness / caravan flow pressure.
//! - **NEVER** displaces, merges, or mutates named county citizens in `P7`
//!   [`crate::county_shards::CountyShardedAgentStore`] or `Sandbox::agents`.

#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use worldgen::region::{REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH};
use worldgen::regional::RegionalWorld;
use worldgen::{CHUNK_SIZE, ChunkCoord, Point};

use crate::fauna::{AnimalActivity, AnimalAgent, AnimalNeeds, AnimalSpecies};
use crate::pseudo_survey::{
    OntologicalSurveySynthesizer, PseudoSurveyDataset, PseudoSurveyParams, SURVEY_GRID_DIM,
    SurveyMacroCell, SurveyTransect,
};
use crate::tensor_network::{EcologicalRegime, HybridRingTtn, TtnNodeId, TtnObservationEvidence};
use crate::xar_contracts::{
    ContractAuditReport, ContractKind, ContractViolation, Xar, checked_conservation_balance,
    verify_ensures, verify_finite_range, verify_requires, wrapping_hash_combine64,
    wrapping_hash_mix64,
};

/// Canonical 8-byte magic tag for serialized *Farcamp* wave-ecology records.
pub const FARCAMP_WAVE_MAGIC: [u8; 8] = *b"SLWAVE01";
/// Current schema version of [`FarcampWaveField`].
pub const FARCAMP_WAVE_SCHEMA_VERSION: u32 = 1;
/// Exact number of tracked non-citizen fauna species (matches [`AnimalSpecies::ALL`]).
pub const FARCAMP_SPECIES_SLOTS: usize = 12;
/// Architectural compile-time sentinel asserting `P21` wave fold-up is strictly non-citizen.
pub const FARCAMP_NON_CITIZEN_ONLY: bool = true;

/// Characteristic intrinsic Verhulst growth rate for wild flora/forage (`~72 h` time constant).
pub const DEFAULT_FORAGE_GROWTH_RATE_PER_SEC: f64 = 1.0 / (72.0 * 3_600.0);
/// Characteristic intrinsic Verhulst growth rate for wilderness fauna herds (`~10 d` time constant).
pub const DEFAULT_FAUNA_GROWTH_RATE_PER_SEC: f64 = 1.0 / (240.0 * 3_600.0);
/// Characteristic exponential weathering rate for forensic track/scar energy (`~24 h` time constant).
pub const DEFAULT_SCAR_DECAY_RATE_PER_SEC: f64 = 1.0 / (24.0 * 3_600.0);
/// Characteristic relaxation rate for pre-entry wilderness/caravan flow pressure (`~12 h` time constant).
pub const DEFAULT_FLOW_RELAX_RATE_PER_SEC: f64 = 1.0 / (12.0 * 3_600.0);
/// Maximum discrete Poisson events materialized in a single catch-up call (prevents unbounded loops
/// on multi-year jumps while preserving deterministic event-clock progression).
pub const MAX_POISSON_EVENTS_PER_STEP: usize = 128;

/// Deterministic zero-based slot index (`0..12`) for each non-citizen [`AnimalSpecies`].
#[inline]
pub const fn species_slot_index(species: AnimalSpecies) -> usize {
    match species {
        AnimalSpecies::Deer => 0,
        AnimalSpecies::Fox => 1,
        AnimalSpecies::Hare => 2,
        AnimalSpecies::Grouse => 3,
        AnimalSpecies::Turkey => 4,
        AnimalSpecies::Raccoon => 5,
        AnimalSpecies::Mallard => 6,
        AnimalSpecies::Heron => 7,
        AnimalSpecies::Dog => 8,
        AnimalSpecies::Cat => 9,
        AnimalSpecies::Crow => 10,
        AnimalSpecies::Rodent => 11,
    }
}

/// Canonical per-animal biomass mass in kilograms for conserved ecological accounting.
#[inline]
pub const fn species_biomass_kg(species: AnimalSpecies) -> f64 {
    match species {
        AnimalSpecies::Deer => 68.0,
        AnimalSpecies::Fox => 6.5,
        AnimalSpecies::Hare => 3.2,
        AnimalSpecies::Grouse => 0.85,
        AnimalSpecies::Turkey => 7.4,
        AnimalSpecies::Raccoon => 7.8,
        AnimalSpecies::Mallard => 1.2,
        AnimalSpecies::Heron => 2.1,
        AnimalSpecies::Dog => 18.0,
        AnimalSpecies::Cat => 4.2,
        AnimalSpecies::Crow => 0.55,
        AnimalSpecies::Rodent => 0.25,
    }
}

/// Deterministic inverse-CDF Poisson inter-arrival interval:
/// `dt_next = -(1 / rate_per_sec) * ln(1 - u)`, where `u in (0, 1)` is hashed strictly via
/// [`wrapping_hash_combine64`] from `(seed, coord, event_seq)`.
pub fn next_poisson_event_dt(
    seed: u64,
    coord: ChunkCoord,
    event_seq: u64,
    rate_per_sec: f64,
) -> Result<f64, ContractViolation> {
    verify_requires(
        "req_poisson_rate_positive",
        rate_per_sec.is_finite() && rate_per_sec > 0.0,
        "Poisson arrival rate_per_sec must be finite and strictly positive",
    )?;
    let coord_word = ((coord.x as u32 as u64) << 32) | (coord.y as u32 as u64);
    let h0 = wrapping_hash_combine64(seed ^ 0x5741_5645_504f_4953, coord_word);
    let h1 = wrapping_hash_combine64(h0, event_seq.wrapping_add(1));
    // Map top 53 bits to open interval `(0.0, 1.0)` so `1.0 - u` is strictly in `(0.0, 1.0)`.
    let u = (((h1 >> 11) as f64) + 0.5) / ((1_u64 << 53) as f64);
    let one_minus_u = (1.0 - u).clamp(1e-15, 1.0 - 1e-15);
    let dt = -one_minus_u.ln() / rate_per_sec;
    verify_ensures(
        "ens_poisson_dt_positive_finite",
        dt.is_finite() && dt > 0.0,
        "inverse-CDF Poisson dt must be finite and strictly positive",
    )?;
    Ok(dt)
}

/// Exact closed-form `O(1)` Verhulst logistic solution of `dB/dt = r * B * (1 - B / K)`.
///
/// Satisfies the exact semigroup property `f(f(B, dt1), dt2) == f(B, dt1 + dt2)` and never creates
/// phantom mass from `initial <= 0.0`.
#[inline]
pub fn closed_form_verhulst(
    initial: f64,
    carrying_capacity: f64,
    rate_per_sec: f64,
    dt_secs: f64,
) -> f64 {
    if !initial.is_finite() || initial <= 0.0 {
        return 0.0;
    }
    if !carrying_capacity.is_finite() || carrying_capacity <= 0.0 {
        return 0.0;
    }
    if !dt_secs.is_finite() || dt_secs <= 0.0 || !rate_per_sec.is_finite() || rate_per_sec <= 0.0 {
        return initial;
    }
    let decay = (-rate_per_sec * dt_secs).exp();
    let denom = initial + (carrying_capacity - initial) * decay;
    if !denom.is_finite() || denom <= 1e-15 {
        carrying_capacity
    } else {
        ((carrying_capacity * initial) / denom).max(0.0)
    }
}

/// Exact closed-form `O(1)` exponential weathering decay `S(t + dt) = S(t) * exp(-lambda * dt)`.
///
/// Mirrors `physics_kinetics::continuum_healing_alpha` in `f64` with exact semigroup composition.
#[inline]
pub fn closed_form_exponential_decay(initial: f64, decay_rate_per_sec: f64, dt_secs: f64) -> f64 {
    if !initial.is_finite() || initial <= 0.0 {
        return 0.0;
    }
    if !dt_secs.is_finite()
        || dt_secs <= 0.0
        || !decay_rate_per_sec.is_finite()
        || decay_rate_per_sec <= 0.0
    {
        return initial;
    }
    (initial * (-decay_rate_per_sec * dt_secs).exp()).max(0.0)
}

/// Exact closed-form `O(1)` relaxation toward an equilibrium wilderness flow pressure:
/// `P(t + dt) = P_eq + (P_0 - P_eq) * exp(-gamma * dt)`.
#[inline]
pub fn closed_form_flow_relaxation(
    initial: f64,
    equilibrium: f64,
    rate_per_sec: f64,
    dt_secs: f64,
) -> f64 {
    if !initial.is_finite() || !equilibrium.is_finite() {
        return 0.0;
    }
    if !dt_secs.is_finite() || dt_secs <= 0.0 || !rate_per_sec.is_finite() || rate_per_sec <= 0.0 {
        return initial.max(0.0);
    }
    let decay = (-rate_per_sec * dt_secs).exp();
    (equilibrium.max(0.0) + (initial.max(0.0) - equilibrium.max(0.0)) * decay).max(0.0)
}

/// Category of deterministic non-citizen ecological event scheduled by the inverse-CDF clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaveEcologicalEventKind {
    WildlifeMigration,
    WeatherScarRecovery,
    ForageBloom,
    PreEntryCaravanArrival,
}

/// Single deterministic ecological event fired by a folded cell's Poisson clock.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WaveScheduledEvent {
    pub coord: ChunkCoord,
    pub seq: u64,
    pub trigger_time_secs: f64,
    pub kind: WaveEcologicalEventKind,
}

/// Conserved aggregate ecological budget across one chunk or an entire [`FarcampWaveField`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WaveAccountingTotals {
    pub fauna_biomass_kg: f64,
    pub forage_biomass_kg: f64,
    pub forensic_scar_energy: f64,
    pub pre_entry_flow_units: f64,
}

impl WaveAccountingTotals {
    #[inline]
    pub fn total_conserved_mass(&self) -> f64 {
        self.fauna_biomass_kg
            + self.forage_biomass_kg
            + self.forensic_scar_energy
            + self.pre_entry_flow_units
    }

    #[inline]
    pub fn add_assign(&mut self, other: &Self) {
        self.fauna_biomass_kg += other.fauna_biomass_kg;
        self.forage_biomass_kg += other.forage_biomass_kg;
        self.forensic_scar_energy += other.forensic_scar_energy;
        self.pre_entry_flow_units += other.pre_entry_flow_units;
    }
}

/// Non-negative signed inflow/outflow ledger emitted by closed-form `dt` catch-up so
/// [`checked_conservation_balance`] certifies exact zero-phantom-mass accounting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WaveAccountingDelta {
    pub fauna_growth_in_kg: f64,
    pub fauna_decay_out_kg: f64,
    pub forage_growth_in_kg: f64,
    pub forage_decay_out_kg: f64,
    pub scar_added_in: f64,
    pub scar_decayed_out: f64,
    pub flow_inflow: f64,
    pub flow_outflow: f64,
}

impl WaveAccountingDelta {
    #[inline]
    pub fn merge_assign(&mut self, other: &Self) {
        self.fauna_growth_in_kg += other.fauna_growth_in_kg;
        self.fauna_decay_out_kg += other.fauna_decay_out_kg;
        self.forage_growth_in_kg += other.forage_growth_in_kg;
        self.forage_decay_out_kg += other.forage_decay_out_kg;
        self.scar_added_in += other.scar_added_in;
        self.scar_decayed_out += other.scar_decayed_out;
        self.flow_inflow += other.flow_inflow;
        self.flow_outflow += other.flow_outflow;
    }

    #[inline]
    fn record_fauna_delta(&mut self, delta: f64) {
        if delta >= 0.0 {
            self.fauna_growth_in_kg += delta;
        } else {
            self.fauna_decay_out_kg += -delta;
        }
    }

    #[inline]
    fn record_forage_delta(&mut self, delta: f64) {
        if delta >= 0.0 {
            self.forage_growth_in_kg += delta;
        } else {
            self.forage_decay_out_kg += -delta;
        }
    }

    #[inline]
    fn record_scar_delta(&mut self, delta: f64) {
        if delta >= 0.0 {
            self.scar_added_in += delta;
        } else {
            self.scar_decayed_out += -delta;
        }
    }

    #[inline]
    fn record_flow_delta(&mut self, delta: f64) {
        if delta >= 0.0 {
            self.flow_inflow += delta;
        } else {
            self.flow_outflow += -delta;
        }
    }
}

/// Concrete non-citizen wilderness state of a single chunk prior to wave fold-up or immediately
/// after deterministic wave unfold.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WildernessChunkSnapshot {
    pub coord: ChunkCoord,
    /// Strictly non-citizen [`AnimalAgent`]s inside `coord` (NEVER named citizens).
    pub animals: Vec<AnimalAgent>,
    /// Residual sub-animal ecological biomass preserved across fold/unfold cycles (`>= 0.0`).
    pub fauna_biomass_residual_kg: f64,
    pub forage_biomass_kg: f64,
    pub forensic_scar_energy: f64,
    pub pre_entry_flow_units: f64,
    pub epoch_secs: f64,
}

impl WildernessChunkSnapshot {
    pub fn total_fauna_count(&self) -> u32 {
        self.animals.len() as u32
    }

    pub fn species_counts(&self) -> [u32; FARCAMP_SPECIES_SLOTS] {
        let mut counts = [0_u32; FARCAMP_SPECIES_SLOTS];
        for animal in &self.animals {
            let slot = species_slot_index(animal.species);
            counts[slot] = counts[slot].saturating_add(1);
        }
        counts
    }

    pub fn concrete_fauna_biomass_kg(&self) -> f64 {
        self.animals
            .iter()
            .map(|a| species_biomass_kg(a.species))
            .sum()
    }

    pub fn total_fauna_biomass_kg(&self) -> f64 {
        self.concrete_fauna_biomass_kg() + self.fauna_biomass_residual_kg.max(0.0)
    }

    pub fn accounting_totals(&self) -> WaveAccountingTotals {
        WaveAccountingTotals {
            fauna_biomass_kg: self.total_fauna_biomass_kg(),
            forage_biomass_kg: self.forage_biomass_kg.max(0.0),
            forensic_scar_energy: self.forensic_scar_energy.max(0.0),
            pre_entry_flow_units: self.pre_entry_flow_units.max(0.0),
        }
    }
}

/// Deterministic output returned when unfolding a folded [`WaveCellSummary`] back into a concrete
/// active chunk.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UnfoldedWildernessChunk {
    pub snapshot: WildernessChunkSnapshot,
    pub dt_elapsed_secs: f64,
    pub triggered_events: Vec<WaveScheduledEvent>,
    pub accounting_delta: WaveAccountingDelta,
    pub conservation_residual: f64,
}

/// Symmetric paired border transfer committed between two entangled folded chunks.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BorderMigrationFlux {
    pub from: ChunkCoord,
    pub to: ChunkCoord,
    pub species: AnimalSpecies,
    pub headcount_flux: f64,
    pub fauna_biomass_flux_kg: f64,
    pub forage_seed_flux_kg: f64,
    pub flow_pressure_flux: f64,
}

#[inline]
const fn default_is_folded_true() -> bool {
    true
}

/// Compact statistical wave summary of a folded non-citizen wilderness chunk anchored to a
/// regional `P19` [`SurveyMacroCell`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WaveCellSummary {
    pub coord: ChunkCoord,
    /// Index into [`FarcampWaveField::macro_priors`] (`Xar<SurveyMacroCell>`).
    pub macro_cell_index: usize,
    pub folded_epoch_secs: f64,
    pub last_updated_secs: f64,
    /// Continuous species headcount density (exact integer counts on fold when residual == 0).
    pub species_density: [f64; FARCAMP_SPECIES_SLOTS],
    pub species_carrying_capacity: [f64; FARCAMP_SPECIES_SLOTS],
    pub forage_biomass_kg: f64,
    pub forage_carrying_capacity_kg: f64,
    pub forensic_scar_energy: f64,
    pub pre_entry_flow_units: f64,
    pub pre_entry_flow_equilibrium: f64,
    pub poisson_rate_per_sec: f64,
    /// Unmodulated macro-habitat Poisson rate prior to `P23` [`HybridRingTtn`] posterior hazard
    /// modulation.
    #[serde(default)]
    pub base_poisson_rate_per_sec: f64,
    /// Nearest settlement [`TtnNodeId`] in [`FarcampWaveField::ecology_ttn`] governing this cell.
    #[serde(default)]
    pub ttn_node_id: u32,
    pub next_event_seq: u64,
    pub next_event_time_secs: f64,
    pub fold_count: u32,
    /// `true` while this chunk is folded in the wave field; set to `false` on consuming unfold
    /// so active resident chunks are never double-counted by closed-form sweeps or migrations.
    #[serde(default = "default_is_folded_true")]
    pub is_folded: bool,
    pub blake3_digest64: u64,
}

impl WaveCellSummary {
    /// Total continuous fauna biomass across all 12 non-citizen species (`kg`).
    pub fn total_fauna_biomass_kg(&self) -> f64 {
        AnimalSpecies::ALL
            .iter()
            .enumerate()
            .map(|(i, &sp)| self.species_density[i].max(0.0) * species_biomass_kg(sp))
            .sum()
    }

    /// Total integer concrete animals that would materialize on immediate unfold.
    pub fn total_concrete_fauna_count(&self) -> u32 {
        self.species_density
            .iter()
            .map(|&d| d.max(0.0).floor() as u32)
            .fold(0_u32, u32::saturating_add)
    }

    /// Snapshot of all four conserved accounting domains for this cell.
    pub fn accounting_totals(&self) -> WaveAccountingTotals {
        WaveAccountingTotals {
            fauna_biomass_kg: self.total_fauna_biomass_kg(),
            forage_biomass_kg: self.forage_biomass_kg.max(0.0),
            forensic_scar_energy: self.forensic_scar_energy.max(0.0),
            pre_entry_flow_units: self.pre_entry_flow_units.max(0.0),
        }
    }

    /// Deterministic 64-bit `BLAKE3` digest of this wave cell summary.
    pub fn compute_digest64(&self, seed: u64) -> u64 {
        let mut h = blake3::Hasher::new();
        h.update(&FARCAMP_WAVE_MAGIC);
        h.update(&seed.to_le_bytes());
        h.update(&self.coord.x.to_le_bytes());
        h.update(&self.coord.y.to_le_bytes());
        h.update(&(self.macro_cell_index as u64).to_le_bytes());
        let q64 = |v: f64| -> [u8; 8] { (v * 1_000_000.0).round().to_bits().to_le_bytes() };
        h.update(&q64(self.last_updated_secs));
        for &d in &self.species_density {
            h.update(&q64(d));
        }
        h.update(&q64(self.forage_biomass_kg));
        h.update(&q64(self.forensic_scar_energy));
        h.update(&q64(self.pre_entry_flow_units));
        h.update(&self.next_event_seq.to_le_bytes());
        h.update(&self.fold_count.to_le_bytes());
        let digest = h.finalize();
        let bytes = digest.as_bytes();
        u64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ])
    }

    /// Advance this dormant wilderness wave cell in `O(1)` closed form over arbitrary `dt_secs >= 0`.
    ///
    /// Computes exact analytical Verhulst logistic regeneration (fauna + forage), exponential scar
    /// decay, and flow relaxation, advances the inverse-CDF Poisson event clock, and verifies
    /// per-cell conservation via [`checked_conservation_balance`].
    pub fn advance_closed_form(
        &mut self,
        seed: u64,
        dt_secs: f64,
    ) -> Result<(WaveAccountingDelta, Vec<WaveScheduledEvent>), ContractViolation> {
        verify_requires(
            "req_wave_dt_non_negative_finite",
            dt_secs.is_finite() && dt_secs >= 0.0,
            "advance_closed_form dt_secs must be finite and non-negative",
        )?;

        let before = self.accounting_totals();
        let mut delta = WaveAccountingDelta::default();
        let mut events = Vec::new();
        if dt_secs == 0.0 {
            return Ok((delta, events));
        }

        // 1. Closed-form Verhulst logistic regeneration for wild flora / forage biomass.
        let next_forage = closed_form_verhulst(
            self.forage_biomass_kg,
            self.forage_carrying_capacity_kg,
            DEFAULT_FORAGE_GROWTH_RATE_PER_SEC,
            dt_secs,
        );
        delta.record_forage_delta(next_forage - self.forage_biomass_kg);
        self.forage_biomass_kg = next_forage;

        // 2. Closed-form Verhulst logistic catch-up for each non-citizen fauna species.
        let mut fauna_before_kg = 0.0_f64;
        let mut fauna_after_kg = 0.0_f64;
        for (idx, &sp) in AnimalSpecies::ALL.iter().enumerate() {
            let cur = self.species_density[idx].max(0.0);
            let cap = self.species_carrying_capacity[idx].max(0.0);
            let next = closed_form_verhulst(cur, cap, DEFAULT_FAUNA_GROWTH_RATE_PER_SEC, dt_secs);
            let mass = species_biomass_kg(sp);
            fauna_before_kg += cur * mass;
            fauna_after_kg += next * mass;
            self.species_density[idx] = next;
        }
        delta.record_fauna_delta(fauna_after_kg - fauna_before_kg);

        // 3. Closed-form exponential decay for forensic continuum scars.
        let next_scar = closed_form_exponential_decay(
            self.forensic_scar_energy,
            DEFAULT_SCAR_DECAY_RATE_PER_SEC,
            dt_secs,
        );
        delta.record_scar_delta(next_scar - self.forensic_scar_energy);
        self.forensic_scar_energy = next_scar;

        // 4. Closed-form exponential relaxation for pre-entry wilderness / caravan pressure.
        let next_flow = closed_form_flow_relaxation(
            self.pre_entry_flow_units,
            self.pre_entry_flow_equilibrium,
            DEFAULT_FLOW_RELAX_RATE_PER_SEC,
            dt_secs,
        );
        delta.record_flow_delta(next_flow - self.pre_entry_flow_units);
        self.pre_entry_flow_units = next_flow;

        // 5. Advance deterministic inverse-CDF Poisson event clock up to `target_epoch`.
        let target_epoch = self.last_updated_secs + dt_secs;
        let mut fired = 0_usize;
        while self.next_event_time_secs <= target_epoch && fired < MAX_POISSON_EVENTS_PER_STEP {
            let seq = self.next_event_seq;
            let kind = classify_poisson_event(seed, self.coord, seq);
            events.push(WaveScheduledEvent {
                coord: self.coord,
                seq,
                trigger_time_secs: self.next_event_time_secs,
                kind,
            });
            self.next_event_seq = self.next_event_seq.saturating_add(1);
            let step_dt = next_poisson_event_dt(
                seed,
                self.coord,
                self.next_event_seq,
                self.poisson_rate_per_sec,
            )?;
            self.next_event_time_secs += step_dt;
            fired += 1;
        }
        // If the jump was huge and hit the cap, fast-forward the next scheduled trigger cleanly
        // past `target_epoch` so the clock never stalls behind `last_updated_secs`.
        if self.next_event_time_secs <= target_epoch {
            self.next_event_seq = self.next_event_seq.saturating_add(1);
            let step_dt = next_poisson_event_dt(
                seed,
                self.coord,
                self.next_event_seq,
                self.poisson_rate_per_sec,
            )?;
            self.next_event_time_secs = target_epoch + step_dt;
        }

        self.last_updated_secs = target_epoch;
        self.blake3_digest64 = self.compute_digest64(seed);

        let after = self.accounting_totals();
        let _ = FarcampWaveField::verify_conservation_balance(
            "p21_cell_advance_closed_form",
            &before,
            &after,
            &delta,
            1e-7,
        )?;
        Ok((delta, events))
    }
}

/// Zero-realloc slab-backed *Farcamp* reversible wave-ecology field anchored to `P19`'s
/// `16 x 16` [`Xar<SurveyMacroCell>`] regional spatial prior.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FarcampWaveField {
    pub magic: [u8; 8],
    pub schema_version: u32,
    pub seed: u64,
    pub grid_dim: usize,
    /// `P19`/`P20` zero-realloc exponential slab array holding the regional macro-cell priors.
    pub macro_priors: Xar<SurveyMacroCell>,
    /// Zero-realloc exponential slab array holding folded wilderness [`WaveCellSummary`] slots.
    summaries: Xar<WaveCellSummary>,
    /// Active currently-folded chunks `(cx, cy) -> Xar slot`. Unfolded chunks are removed here so
    /// closed-form sweeps and border migrations never double-count active resident chunks.
    #[serde(skip)]
    chunk_index: BTreeMap<(i32, i32), usize>,
    /// Previously folded (now unfolded/active) chunk slots retained for zero-realloc slot reuse
    /// and monotonic `fold_count` / `next_event_seq` continuity upon subsequent re-fold.
    #[serde(skip)]
    unfolded_slots: BTreeMap<(i32, i32), usize>,
    /// `P23` Proven Win #1: Exact Christaller Tree Tensor Network + 16-Hub Regional Trade Ring
    /// propagating live ecological regime posteriors across entangled settlements.
    ecology_ttn: HybridRingTtn,
    pub cumulative_events_processed: u64,
    pub cumulative_migrations_applied: u64,
    pub cumulative_ttn_collapses: u64,
}

impl FarcampWaveField {
    /// Construct a deterministic wave-ecology field for `seed` backed by a synthesized
    /// `16 x 16` [`Xar<SurveyMacroCell>`] regional prior and a deterministic [`HybridRingTtn`].
    pub fn new(seed: u64) -> Self {
        let dataset = OntologicalSurveySynthesizer::synthesize(&PseudoSurveyParams::for_seed(seed));
        Self::from_survey(&dataset)
    }

    /// Construct a wave-ecology field anchored directly to a `P19` [`PseudoSurveyDataset`].
    pub fn from_survey(dataset: &PseudoSurveyDataset) -> Self {
        let grid_dim = dataset.spatial_field.width.max(1);
        let ecology_ttn =
            build_fallback_hybrid_ttn(dataset.params.seed, &dataset.spatial_field.cells, grid_dim);
        Self {
            magic: FARCAMP_WAVE_MAGIC,
            schema_version: FARCAMP_WAVE_SCHEMA_VERSION,
            seed: dataset.params.seed,
            grid_dim,
            macro_priors: dataset.spatial_field.cells.clone(),
            summaries: Xar::with_preallocated_slabs(64),
            chunk_index: BTreeMap::new(),
            unfolded_slots: BTreeMap::new(),
            ecology_ttn,
            cumulative_events_processed: 0,
            cumulative_migrations_applied: 0,
            cumulative_ttn_collapses: 0,
        }
    }

    /// Construct a live regional wave-ecology field whose [`HybridRingTtn`] is built directly from
    /// `region.atlas().settlements()` (the real `1 Metro -> 16 Regional -> 108 Town -> 295 Village`
    /// Christaller hierarchy + 16-hub regional trade ring) and `dataset`'s `P19` macro priors.
    pub fn from_regional_world(region: &RegionalWorld, dataset: &PseudoSurveyDataset) -> Self {
        let grid_dim = dataset.spatial_field.width.max(1);
        let ecology_ttn =
            HybridRingTtn::from_regional_world(region, &dataset.spatial_field.cells, grid_dim)
                .unwrap_or_else(|_| {
                    build_fallback_hybrid_ttn(region.seed(), &dataset.spatial_field.cells, grid_dim)
                });
        Self {
            magic: FARCAMP_WAVE_MAGIC,
            schema_version: FARCAMP_WAVE_SCHEMA_VERSION,
            seed: dataset.params.seed,
            grid_dim,
            macro_priors: dataset.spatial_field.cells.clone(),
            summaries: Xar::with_preallocated_slabs(64),
            chunk_index: BTreeMap::new(),
            unfolded_slots: BTreeMap::new(),
            ecology_ttn,
            cumulative_events_processed: 0,
            cumulative_migrations_applied: 0,
            cumulative_ttn_collapses: 0,
        }
    }

    /// Construct a wave-ecology field from an explicit [`Xar<SurveyMacroCell>`] prior grid.
    pub fn from_macro_cells(
        seed: u64,
        grid_dim: usize,
        macro_priors: Xar<SurveyMacroCell>,
    ) -> Result<Self, ContractViolation> {
        verify_requires(
            "req_farcamp_macro_priors_non_empty",
            grid_dim >= 1 && !macro_priors.is_empty(),
            "FarcampWaveField requires non-empty Xar<SurveyMacroCell> priors",
        )?;
        let ecology_ttn = build_fallback_hybrid_ttn(seed, &macro_priors, grid_dim);
        Ok(Self {
            magic: FARCAMP_WAVE_MAGIC,
            schema_version: FARCAMP_WAVE_SCHEMA_VERSION,
            seed,
            grid_dim,
            macro_priors,
            summaries: Xar::with_preallocated_slabs(64),
            chunk_index: BTreeMap::new(),
            unfolded_slots: BTreeMap::new(),
            ecology_ttn,
            cumulative_events_processed: 0,
            cumulative_migrations_applied: 0,
            cumulative_ttn_collapses: 0,
        })
    }

    /// Rebuild the transient `chunk_index` and `unfolded_slots` maps after deserialization.
    pub fn rebuild_index(&mut self) {
        self.chunk_index.clear();
        self.unfolded_slots.clear();
        for (idx, summary) in self.summaries.iter().enumerate() {
            let key = (summary.coord.x, summary.coord.y);
            if summary.is_folded {
                self.chunk_index.insert(key, idx);
            } else {
                self.unfolded_slots.insert(key, idx);
            }
        }
    }

    #[inline]
    pub fn macro_priors(&self) -> &Xar<SurveyMacroCell> {
        &self.macro_priors
    }

    #[inline]
    pub fn summaries(&self) -> &Xar<WaveCellSummary> {
        &self.summaries
    }

    #[inline]
    pub fn folded_chunk_count(&self) -> usize {
        self.chunk_index.len()
    }

    #[inline]
    pub fn summary_for(&self, coord: ChunkCoord) -> Option<&WaveCellSummary> {
        let &slot = self.chunk_index.get(&(coord.x, coord.y))?;
        self.summaries.get(slot)
    }

    /// Read-only access to the live `P23` regional [`HybridRingTtn`] attached to this wave field.
    #[inline]
    pub fn ecology_ttn(&self) -> &HybridRingTtn {
        &self.ecology_ttn
    }

    /// Mutable access to the live `P23` regional [`HybridRingTtn`] attached to this wave field.
    #[inline]
    pub fn ecology_ttn_mut(&mut self) -> &mut HybridRingTtn {
        &mut self.ecology_ttn
    }

    /// Resolve the nearest settlement [`TtnNodeId`] in `self.ecology_ttn` to `coord`'s world center.
    pub fn nearest_ttn_node_for_chunk(&self, coord: ChunkCoord) -> Option<TtnNodeId> {
        let origin = coord.origin();
        let center = Point::new(
            origin.x.saturating_add(CHUNK_SIZE / 2),
            origin.y.saturating_add(CHUNK_SIZE / 2),
        );
        self.ecology_ttn.nearest_node_for_point(center)
    }

    /// Query the exact conditional `P21` arrival hazard multiplier at `coord`'s nearest settlement.
    pub fn ttn_arrival_rate_multiplier_for_chunk(&self, coord: ChunkCoord) -> f64 {
        let Some(node) = self.nearest_ttn_node_for_chunk(coord) else {
            return 1.0;
        };
        self.ecology_ttn
            .arrival_rate_multiplier(node)
            .unwrap_or(1.0)
    }

    /// Inject an observed chunk's ecological state into the nearest settlement node of
    /// `self.ecology_ttn`, propagate exact conditional posteriors to entangled regional neighbors,
    /// and return `(node_id, arrival_rate_multiplier)`.
    fn observe_chunk_ecology_in_ttn(
        &mut self,
        coord: ChunkCoord,
        forage_biomass_kg: f64,
        forage_cap_kg: f64,
        fauna_biomass_kg: f64,
        species_cap: &[f64; FARCAMP_SPECIES_SLOTS],
        forensic_scar_energy: f64,
    ) -> Result<(TtnNodeId, f64), ContractViolation> {
        let Some(node) = self.nearest_ttn_node_for_chunk(coord) else {
            return Ok((TtnNodeId(0), 1.0));
        };
        let fauna_cap_kg: f64 = AnimalSpecies::ALL
            .iter()
            .enumerate()
            .map(|(i, &sp)| species_cap[i].max(0.0) * species_biomass_kg(sp))
            .sum::<f64>()
            .max(1.0);
        let forage_ratio = (forage_biomass_kg / forage_cap_kg.max(1.0)).clamp(0.0, 1.5);
        let fauna_ratio = (fauna_biomass_kg / fauna_cap_kg).clamp(0.0, 1.5);
        let scar_stress = (forensic_scar_energy / 40.0).clamp(0.0, 1.5);
        let (_regime, likelihood) =
            EcologicalRegime::infer_from_chunk_ratios(forage_ratio, fauna_ratio, scar_stress);
        let evidence = TtnObservationEvidence::soft(likelihood)?;
        let _stats = self.ecology_ttn.observe_and_collapse_path(node, evidence)?;
        self.cumulative_ttn_collapses = self.cumulative_ttn_collapses.saturating_add(1);
        let arrival_mult = self.ecology_ttn.arrival_rate_multiplier(node)?;
        Ok((node, arrival_mult))
    }

    /// Propagate updated exact conditional arrival hazard multipliers from `self.ecology_ttn` to
    /// all currently folded neighbor cells without allocating.
    fn refresh_folded_poisson_rates_from_ttn(&mut self) {
        let seed = self.seed;
        for &slot in self.chunk_index.values() {
            if let Some(summary) = self.summaries.get_mut(slot)
                && summary.is_folded
            {
                let base = if summary.base_poisson_rate_per_sec > 0.0 {
                    summary.base_poisson_rate_per_sec
                } else {
                    summary.poisson_rate_per_sec
                };
                let mult = self
                    .ecology_ttn
                    .arrival_rate_multiplier(TtnNodeId(summary.ttn_node_id))
                    .unwrap_or(1.0);
                let modulated = (base * mult).clamp(1.0 / (24.0 * 3_600.0), 1.0 / 900.0);
                if (summary.poisson_rate_per_sec - modulated).abs() > 1e-15 {
                    summary.poisson_rate_per_sec = modulated;
                    if let Ok(dt_next) = next_poisson_event_dt(
                        seed,
                        summary.coord,
                        summary.next_event_seq,
                        modulated,
                    ) {
                        summary.next_event_time_secs = summary.last_updated_secs + dt_next;
                    }
                    summary.blake3_digest64 = summary.compute_digest64(seed);
                }
            }
        }
    }

    /// Deterministic mapping from a world chunk coordinate into the regional
    /// `Xar<SurveyMacroCell>` grid index (`0..macro_priors.len()`).
    pub fn macro_cell_index_for_chunk(&self, coord: ChunkCoord) -> usize {
        let count = self.macro_priors.len();
        if count == 0 {
            return 0;
        }
        let dim = self.grid_dim.max(1);
        let origin = coord.origin();
        let cx = f64::from(origin.x) + f64::from(CHUNK_SIZE) * 0.5;
        let cy = f64::from(origin.y) + f64::from(CHUNK_SIZE) * 0.5;
        let nx = ((cx - f64::from(REGION_MIN_X)) / f64::from(REGION_WIDTH)).clamp(0.0, 0.999_999);
        let ny = ((cy - f64::from(REGION_MIN_Y)) / f64::from(REGION_HEIGHT)).clamp(0.0, 0.999_999);
        let gx = ((nx * dim as f64).floor() as usize).min(dim - 1);
        let gy = ((ny * dim as f64).floor() as usize).min(dim - 1);
        (gy * dim + gx).min(count - 1)
    }

    /// Reverse-PCG wave-function fold-up: collapse concrete non-citizen wilderness state inside
    /// `snapshot` into a compact [`WaveCellSummary`] stored in zero-realloc `Xar<WaveCellSummary>`,
    /// verifying exact mass/biomass/energy conservation via [`checked_conservation_balance`].
    pub fn fold_chunk_to_wave_summary(
        &mut self,
        snapshot: &WildernessChunkSnapshot,
    ) -> Result<WaveCellSummary, ContractViolation> {
        verify_finite_range(
            "req_fold_forage_kg",
            ContractKind::Requires,
            snapshot.forage_biomass_kg,
            0.0,
            1e9,
        )?;
        verify_finite_range(
            "req_fold_fauna_residual_kg",
            ContractKind::Requires,
            snapshot.fauna_biomass_residual_kg,
            0.0,
            1e9,
        )?;
        verify_finite_range(
            "req_fold_scar_energy",
            ContractKind::Requires,
            snapshot.forensic_scar_energy,
            0.0,
            1e9,
        )?;
        verify_finite_range(
            "req_fold_flow_units",
            ContractKind::Requires,
            snapshot.pre_entry_flow_units,
            0.0,
            1e9,
        )?;
        verify_requires(
            "req_fold_epoch_finite",
            snapshot.epoch_secs.is_finite() && snapshot.epoch_secs >= 0.0,
            "fold epoch_secs must be finite and non-negative",
        )?;

        let macro_idx = self.macro_cell_index_for_chunk(snapshot.coord);
        let macro_cell = self.macro_priors.get(macro_idx);
        let (species_cap, forage_cap_kg, flow_eq, base_poisson_rate) =
            habitat_parameters_from_macro(macro_cell);

        // Inject observed wilderness chunk ecology into nearest settlement's HybridRingTtn node,
        // propagate exact posteriors to entangled regional neighbors, and modulate P21's arrival
        // hazard rate from the exact conditional posterior.
        let (ttn_node, arrival_mult) = self.observe_chunk_ecology_in_ttn(
            snapshot.coord,
            snapshot.forage_biomass_kg,
            forage_cap_kg,
            snapshot.total_fauna_biomass_kg(),
            &species_cap,
            snapshot.forensic_scar_energy,
        )?;
        let poisson_rate =
            (base_poisson_rate * arrival_mult).clamp(1.0 / (24.0 * 3_600.0), 1.0 / 900.0);

        let mut species_density = [0.0_f64; FARCAMP_SPECIES_SLOTS];
        for animal in &snapshot.animals {
            let slot = species_slot_index(animal.species);
            species_density[slot] += 1.0;
        }
        // Re-absorb any sub-animal residual biomass into the lightest active species slot
        // (or Rodent slot 11 if no concrete animals remain) so total fauna biomass is exact.
        if snapshot.fauna_biomass_residual_kg > 0.0 {
            let target_slot = species_density
                .iter()
                .enumerate()
                .rev()
                .find(|&(_, &d)| d > 0.0)
                .map_or(FARCAMP_SPECIES_SLOTS - 1, |(i, _)| i);
            let unit_mass = species_biomass_kg(AnimalSpecies::ALL[target_slot]);
            species_density[target_slot] += snapshot.fauna_biomass_residual_kg / unit_mass;
        }

        let key = (snapshot.coord.x, snapshot.coord.y);
        let existing_slot = self
            .chunk_index
            .get(&key)
            .or_else(|| self.unfolded_slots.get(&key))
            .copied();
        let existing_summary = existing_slot.and_then(|slot| self.summaries.get(slot));
        let prev_fold_count = existing_summary.map_or(0, |existing| existing.fold_count);
        let next_event_seq = existing_summary.map_or(0, |existing| existing.next_event_seq);
        let first_dt =
            next_poisson_event_dt(self.seed, snapshot.coord, next_event_seq, poisson_rate)?;

        let mut summary = WaveCellSummary {
            coord: snapshot.coord,
            macro_cell_index: macro_idx,
            folded_epoch_secs: snapshot.epoch_secs,
            last_updated_secs: snapshot.epoch_secs,
            species_density,
            species_carrying_capacity: species_cap,
            forage_biomass_kg: snapshot.forage_biomass_kg,
            forage_carrying_capacity_kg: forage_cap_kg,
            forensic_scar_energy: snapshot.forensic_scar_energy,
            pre_entry_flow_units: snapshot.pre_entry_flow_units,
            pre_entry_flow_equilibrium: flow_eq,
            poisson_rate_per_sec: poisson_rate,
            base_poisson_rate_per_sec: base_poisson_rate,
            ttn_node_id: ttn_node.0,
            next_event_seq,
            next_event_time_secs: snapshot.epoch_secs + first_dt,
            fold_count: prev_fold_count.saturating_add(1),
            is_folded: true,
            blake3_digest64: 0,
        };
        summary.blake3_digest64 = summary.compute_digest64(self.seed);

        // Certify exact fold conservation (`snapshot` == `summary`) with zero phantom creation.
        let before = snapshot.accounting_totals();
        let after = summary.accounting_totals();
        let zero_delta = WaveAccountingDelta::default();
        let _ = Self::verify_conservation_balance(
            "p21_fold_chunk_conservation",
            &before,
            &after,
            &zero_delta,
            1e-9,
        )?;

        if let Some(slot) = existing_slot {
            if let Some(existing) = self.summaries.get_mut(slot) {
                *existing = summary.clone();
            }
            self.unfolded_slots.remove(&key);
            self.chunk_index.insert(key, slot);
        } else {
            let slot = self.summaries.try_push(summary.clone())?;
            self.chunk_index.insert(key, slot);
        }
        self.refresh_folded_poisson_rates_from_ttn();

        Ok(summary)
    }

    /// Advance a single folded chunk in `O(1)` closed form by `dt_secs`.
    pub fn advance_closed_form(
        &mut self,
        coord: ChunkCoord,
        dt_secs: f64,
    ) -> Result<(WaveAccountingDelta, Vec<WaveScheduledEvent>), ContractViolation> {
        let Some(&slot) = self.chunk_index.get(&(coord.x, coord.y)) else {
            return Err(ContractViolation::new(
                ContractKind::Requires,
                "req_wave_chunk_folded",
                format!(
                    "chunk ({}, {}) is not folded in FarcampWaveField",
                    coord.x, coord.y
                ),
            ));
        };
        let seed = self.seed;
        let Some(summary) = self.summaries.get_mut(slot) else {
            return Err(ContractViolation::new(
                ContractKind::Ensures,
                "ens_wave_slot_present",
                "chunk_index referenced an empty Xar slot",
            ));
        };
        let (delta, events) = summary.advance_closed_form(seed, dt_secs)?;
        self.cumulative_events_processed = self
            .cumulative_events_processed
            .saturating_add(events.len() as u64);
        Ok((delta, events))
    }

    /// Advance every currently folded wilderness cell in `O(folded_cells)` closed form (zero
    /// per-tick stepping). Active unfolded chunks are skipped and never double-counted.
    pub fn advance_all_closed_form(
        &mut self,
        dt_secs: f64,
    ) -> Result<(WaveAccountingDelta, Vec<WaveScheduledEvent>), ContractViolation> {
        verify_requires(
            "req_wave_all_dt_non_negative_finite",
            dt_secs.is_finite() && dt_secs >= 0.0,
            "advance_all_closed_form dt_secs must be finite and non-negative",
        )?;
        let before = self.total_accounting();
        let mut total_delta = WaveAccountingDelta::default();
        let mut all_events = Vec::new();
        let seed = self.seed;
        let active_slots: Vec<usize> = self.chunk_index.values().copied().collect();
        for slot in active_slots {
            if let Some(summary) = self.summaries.get_mut(slot)
                && summary.is_folded
            {
                let (delta, events) = summary.advance_closed_form(seed, dt_secs)?;
                total_delta.merge_assign(&delta);
                all_events.extend(events);
            }
        }
        all_events.sort_by(|a, b| {
            a.trigger_time_secs
                .total_cmp(&b.trigger_time_secs)
                .then_with(|| a.coord.cmp(&b.coord))
                .then_with(|| a.seq.cmp(&b.seq))
        });
        self.cumulative_events_processed = self
            .cumulative_events_processed
            .saturating_add(all_events.len() as u64);
        let after = self.total_accounting();
        let _ = Self::verify_conservation_balance(
            "p21_advance_all_closed_form",
            &before,
            &after,
            &total_delta,
            1e-6,
        )?;
        Ok((total_delta, all_events))
    }

    fn materialize_unfolded_summary<F>(
        seed: u64,
        base_summary: &WaveCellSummary,
        coord: ChunkCoord,
        target_epoch_secs: f64,
        next_animal_id: u32,
        is_tile_allowed: F,
    ) -> Result<(WaveCellSummary, UnfoldedWildernessChunk), ContractViolation>
    where
        F: Fn(AnimalSpecies, Point) -> bool,
    {
        verify_requires(
            "req_unfold_epoch_finite",
            target_epoch_secs.is_finite() && target_epoch_secs >= 0.0,
            "target_epoch_secs must be finite and non-negative",
        )?;

        let mut summary = base_summary.clone();
        let before_catchup = summary.accounting_totals();
        let dt_elapsed = (target_epoch_secs - summary.last_updated_secs).max(0.0);
        let (accounting_delta, triggered_events) = summary.advance_closed_form(seed, dt_elapsed)?;

        let origin = coord.origin();
        let epoch_tag = (summary.last_updated_secs * 100.0).round() as u64;
        let coord_word = ((coord.x as u32 as u64) << 32) | (coord.y as u32 as u64);
        let base_hash = wrapping_hash_combine64(
            wrapping_hash_combine64(seed ^ 0x554e_464f_4c44_3031, coord_word),
            epoch_tag,
        );

        let mut animals = Vec::with_capacity(summary.total_concrete_fauna_count() as usize);
        let mut cur_id = next_animal_id;
        let mut residual_kg = 0.0_f64;

        for (slot, &species) in AnimalSpecies::ALL.iter().enumerate() {
            let density = summary.species_density[slot].max(0.0);
            let whole = density.floor() as u32;
            let frac = (density - f64::from(whole)).max(0.0);
            residual_kg += frac * species_biomass_kg(species);

            for inst in 0..whole {
                let salt = ((slot as u64) << 32) | u64::from(inst);
                let h = wrapping_hash_combine64(base_hash, salt);
                let lx = (h % (CHUNK_SIZE as u64)) as i32;
                let ly = ((h >> 16) % (CHUNK_SIZE as u64)) as i32;
                let Some(pos) = find_valid_chunk_spawn(origin, lx, ly, species, &is_tile_allowed)
                else {
                    // Chunk has zero walkable/habitat-legal tiles for `species` (e.g., open water
                    // or solid building footprint): conserve biomass cleanly in residual_kg rather
                    // than spawning an illegal animal.
                    residual_kg += species_biomass_kg(species);
                    continue;
                };
                let facing = ((h >> 32) & 0x3) as u8;
                let hunger = (15 + ((h >> 36) % 45)) as u8;
                let thirst = (12 + ((h >> 44) % 40)) as u8;
                let activity = match (h >> 52) % 4 {
                    0 => AnimalActivity::Grazing,
                    1 => AnimalActivity::Foraging,
                    2 => AnimalActivity::Idle,
                    _ => AnimalActivity::Drinking,
                };
                animals.push(AnimalAgent {
                    id: cur_id,
                    species,
                    pos,
                    facing,
                    needs: AnimalNeeds {
                        hunger,
                        thirst,
                        fear: 0,
                    },
                    activity,
                    home_anchor: pos,
                    target: None,
                });
                cur_id = cur_id.saturating_add(1);
            }
        }

        let snapshot = WildernessChunkSnapshot {
            coord,
            animals,
            fauna_biomass_residual_kg: residual_kg,
            forage_biomass_kg: summary.forage_biomass_kg,
            forensic_scar_energy: summary.forensic_scar_energy,
            pre_entry_flow_units: summary.pre_entry_flow_units,
            epoch_secs: summary.last_updated_secs,
        };

        let after_unfold = snapshot.accounting_totals();
        let residual = Self::verify_conservation_balance(
            "p21_unfold_chunk_conservation",
            &before_catchup,
            &after_unfold,
            &accounting_delta,
            1e-7,
        )?;

        Ok((
            summary,
            UnfoldedWildernessChunk {
                snapshot,
                dt_elapsed_secs: dt_elapsed,
                triggered_events,
                accounting_delta,
                conservation_residual: residual,
            },
        ))
    }

    /// Non-consuming read-only preview materialization of a folded [`WaveCellSummary`] at
    /// `target_epoch_secs` (leaves the summary folded for read-only inspection/comparison).
    /// For live chunk streaming/activation, use [`Self::unfold_wilderness_chunk`] or
    /// [`Self::unfold_wilderness_chunk_with_filter`].
    pub fn unfold_wave_summary_to_chunk(
        &self,
        coord: ChunkCoord,
        target_epoch_secs: f64,
        next_animal_id: u32,
    ) -> Result<UnfoldedWildernessChunk, ContractViolation> {
        let Some(base_summary) = self.summary_for(coord) else {
            return Err(ContractViolation::new(
                ContractKind::Requires,
                "req_unfold_summary_present",
                format!(
                    "no folded WaveCellSummary for chunk ({}, {})",
                    coord.x, coord.y
                ),
            ));
        };
        let (_, unfolded) = Self::materialize_unfolded_summary(
            self.seed,
            base_summary,
            coord,
            target_epoch_secs,
            next_animal_id,
            |_, _| true,
        )?;
        Ok(unfolded)
    }

    /// Consuming live unfold: advances a folded wilderness chunk in `O(1)` closed form up to
    /// `target_epoch_secs`, materializes its non-citizen [`AnimalAgent`]s, and atomically removes
    /// `coord` from the folded wave set so active chunks are NEVER double-counted by
    /// [`Self::advance_all_closed_form`] or [`Self::resolve_entangled_border_migrations`].
    pub fn unfold_wilderness_chunk(
        &mut self,
        coord: ChunkCoord,
        target_epoch_secs: f64,
        next_animal_id: u32,
    ) -> Result<UnfoldedWildernessChunk, ContractViolation> {
        self.unfold_wilderness_chunk_with_filter(
            coord,
            target_epoch_secs,
            next_animal_id,
            |_, _| true,
        )
    }

    /// Consuming live unfold with a tile-walkability / habitat predicate `is_tile_allowed` that
    /// validates every materialized animal's spawn position against terrain walkability, water,
    /// and building footprints while removing `coord` from the active folded wave set.
    pub fn unfold_wilderness_chunk_with_filter<F>(
        &mut self,
        coord: ChunkCoord,
        target_epoch_secs: f64,
        next_animal_id: u32,
        is_tile_allowed: F,
    ) -> Result<UnfoldedWildernessChunk, ContractViolation>
    where
        F: Fn(AnimalSpecies, Point) -> bool,
    {
        let key = (coord.x, coord.y);
        let Some(&slot) = self.chunk_index.get(&key) else {
            return Err(ContractViolation::new(
                ContractKind::Requires,
                "req_unfold_summary_present",
                format!(
                    "no folded WaveCellSummary for chunk ({}, {})",
                    coord.x, coord.y
                ),
            ));
        };
        let Some(base_summary) = self.summaries.get(slot).cloned() else {
            return Err(ContractViolation::new(
                ContractKind::Ensures,
                "ens_unfold_slot_present",
                "chunk_index referenced an empty Xar slot",
            ));
        };

        let (mut updated_summary, unfolded) = Self::materialize_unfolded_summary(
            self.seed,
            &base_summary,
            coord,
            target_epoch_secs,
            next_animal_id,
            is_tile_allowed,
        )?;
        let species_cap = updated_summary.species_carrying_capacity;
        let forage_cap_kg = updated_summary.forage_carrying_capacity_kg;
        updated_summary.is_folded = false;
        updated_summary.blake3_digest64 = updated_summary.compute_digest64(self.seed);

        if let Some(dst) = self.summaries.get_mut(slot) {
            *dst = updated_summary;
        }
        self.chunk_index.remove(&key);
        self.unfolded_slots.insert(key, slot);
        self.cumulative_events_processed = self
            .cumulative_events_processed
            .saturating_add(unfolded.triggered_events.len() as u64);

        // Inject the newly unfolded chunk's observed ecological state into the nearest settlement's
        // HybridRingTtn node, propagate exact conditional posteriors to entangled regional
        // neighbors, and refresh folded neighbor Poisson arrival clocks.
        let _ = self.observe_chunk_ecology_in_ttn(
            coord,
            unfolded.snapshot.forage_biomass_kg,
            forage_cap_kg,
            unfolded.snapshot.total_fauna_biomass_kg(),
            &species_cap,
            unfolded.snapshot.forensic_scar_energy,
        )?;
        self.refresh_folded_poisson_rates_from_ttn();

        Ok(unfolded)
    }

    /// Apply a conserved symmetric border migration transfer of non-citizen fauna (`species`),
    /// coupled forage seed dispersal, and wilderness flow pressure from chunk `from` to chunk `to`,
    /// verified via [`checked_conservation_balance`] prior to commit.
    pub fn apply_border_migration(
        &mut self,
        from: ChunkCoord,
        to: ChunkCoord,
        species: AnimalSpecies,
        fraction_01: f64,
    ) -> Result<BorderMigrationFlux, ContractViolation> {
        verify_requires(
            "req_migration_distinct_chunks",
            from != to,
            "border migration requires distinct source and destination chunks",
        )?;
        verify_finite_range(
            "req_migration_fraction_01",
            ContractKind::Requires,
            fraction_01,
            0.0,
            1.0,
        )?;
        let Some(&from_slot) = self.chunk_index.get(&(from.x, from.y)) else {
            return Err(ContractViolation::new(
                ContractKind::Requires,
                "req_migration_from_exists",
                "source chunk is not folded in FarcampWaveField",
            ));
        };
        let Some(&to_slot) = self.chunk_index.get(&(to.x, to.y)) else {
            return Err(ContractViolation::new(
                ContractKind::Requires,
                "req_migration_to_exists",
                "destination chunk is not folded in FarcampWaveField",
            ));
        };

        let Some(from_orig) = self.summaries.get(from_slot).cloned() else {
            return Err(ContractViolation::new(
                ContractKind::Ensures,
                "ens_migration_from_slot",
                "missing source summary slot",
            ));
        };
        let Some(to_orig) = self.summaries.get(to_slot).cloned() else {
            return Err(ContractViolation::new(
                ContractKind::Ensures,
                "ens_migration_to_slot",
                "missing destination summary slot",
            ));
        };

        let mut pair_before = from_orig.accounting_totals();
        pair_before.add_assign(&to_orig.accounting_totals());

        let sp_slot = species_slot_index(species);
        let headcount_flux = (from_orig.species_density[sp_slot].max(0.0) * fraction_01).max(0.0);
        let fauna_biomass_flux_kg = headcount_flux * species_biomass_kg(species);
        let forage_seed_flux_kg =
            (from_orig.forage_biomass_kg.max(0.0) * fraction_01 * 0.15).max(0.0);
        let flow_pressure_flux =
            (from_orig.pre_entry_flow_units.max(0.0) * fraction_01 * 0.25).max(0.0);

        let mut from_next = from_orig;
        let mut to_next = to_orig;
        from_next.species_density[sp_slot] =
            (from_next.species_density[sp_slot] - headcount_flux).max(0.0);
        to_next.species_density[sp_slot] += headcount_flux;

        from_next.forage_biomass_kg = (from_next.forage_biomass_kg - forage_seed_flux_kg).max(0.0);
        to_next.forage_biomass_kg += forage_seed_flux_kg;

        from_next.pre_entry_flow_units =
            (from_next.pre_entry_flow_units - flow_pressure_flux).max(0.0);
        to_next.pre_entry_flow_units += flow_pressure_flux;

        from_next.blake3_digest64 = from_next.compute_digest64(self.seed);
        to_next.blake3_digest64 = to_next.compute_digest64(self.seed);

        let mut pair_after = from_next.accounting_totals();
        pair_after.add_assign(&to_next.accounting_totals());

        // Certify exact pairwise cross-cell conservation before committing either side.
        let _ = checked_conservation_balance(
            "p21_migration_fauna_pair",
            &[pair_before.fauna_biomass_kg],
            &[pair_after.fauna_biomass_kg],
            1e-9,
        )?;
        let _ = checked_conservation_balance(
            "p21_migration_forage_pair",
            &[pair_before.forage_biomass_kg],
            &[pair_after.forage_biomass_kg],
            1e-9,
        )?;
        let _ = checked_conservation_balance(
            "p21_migration_flow_pair",
            &[pair_before.pre_entry_flow_units],
            &[pair_after.pre_entry_flow_units],
            1e-9,
        )?;
        let _ = checked_conservation_balance(
            "p21_migration_scar_pair",
            &[pair_before.forensic_scar_energy],
            &[pair_after.forensic_scar_energy],
            1e-9,
        )?;

        if let Some(dst) = self.summaries.get_mut(from_slot) {
            *dst = from_next;
        }
        if let Some(dst) = self.summaries.get_mut(to_slot) {
            *dst = to_next;
        }
        self.cumulative_migrations_applied = self.cumulative_migrations_applied.saturating_add(1);

        Ok(BorderMigrationFlux {
            from,
            to,
            species,
            headcount_flux,
            fauna_biomass_flux_kg,
            forage_seed_flux_kg,
            flow_pressure_flux,
        })
    }

    /// Deterministically resolve entangled cardinal border migrations across all adjacent folded
    /// chunks over `dt_secs`, certifying zero global mass loss across the field.
    pub fn resolve_entangled_border_migrations(
        &mut self,
        dt_secs: f64,
    ) -> Result<Vec<BorderMigrationFlux>, ContractViolation> {
        verify_requires(
            "req_entangled_dt_non_negative_finite",
            dt_secs.is_finite() && dt_secs >= 0.0,
            "resolve_entangled_border_migrations dt_secs must be finite and non-negative",
        )?;
        if dt_secs == 0.0 || self.chunk_index.len() < 2 {
            return Ok(Vec::new());
        }

        let before = self.total_accounting();
        let coords: Vec<(i32, i32)> = self.chunk_index.keys().copied().collect();
        let rate_scale = (1.0 - (-dt_secs / (48.0 * 3_600.0)).exp()).clamp(0.0, 0.35);
        let migratory_species = [
            AnimalSpecies::Deer,
            AnimalSpecies::Fox,
            AnimalSpecies::Mallard,
        ];
        let mut fluxes = Vec::new();

        for (cx, cy) in coords {
            let a = ChunkCoord::new(cx, cy);
            for (nx, ny) in [(cx.saturating_add(1), cy), (cx, cy.saturating_add(1))] {
                if !self.chunk_index.contains_key(&(nx, ny)) {
                    continue;
                }
                let b = ChunkCoord::new(nx, ny);
                let score_a = self.habitat_attraction_score(a);
                let score_b = self.habitat_attraction_score(b);
                let (from, to) = if score_b >= score_a { (a, b) } else { (b, a) };
                let grad_boost = (score_b - score_a).abs().clamp(0.05, 0.50);
                let edge_hash = wrapping_hash_combine64(
                    self.seed ^ 0x4d49_4752_4154_4501,
                    ((from.x as u32 as u64) << 32) ^ (to.y as u32 as u64),
                );
                let species = migratory_species[(edge_hash as usize) % migratory_species.len()];
                let frac = (rate_scale * (0.4 + grad_boost)).clamp(0.0, 0.40);
                let flux = self.apply_border_migration(from, to, species, frac)?;
                fluxes.push(flux);
            }
        }

        let after = self.total_accounting();
        let zero_delta = WaveAccountingDelta::default();
        let _ = Self::verify_conservation_balance(
            "p21_entangled_border_migrations_total",
            &before,
            &after,
            &zero_delta,
            1e-7,
        )?;
        Ok(fluxes)
    }

    /// Aggregate conserved accounting totals across every currently folded wilderness chunk.
    pub fn total_accounting(&self) -> WaveAccountingTotals {
        let mut total = WaveAccountingTotals::default();
        for &slot in self.chunk_index.values() {
            if let Some(summary) = self.summaries.get(slot)
                && summary.is_folded
            {
                total.add_assign(&summary.accounting_totals());
            }
        }
        total
    }

    /// Exact cross-domain conservation verification via `P20`'s [`checked_conservation_balance`].
    pub fn verify_conservation_balance(
        gate_id: &str,
        before: &WaveAccountingTotals,
        after: &WaveAccountingTotals,
        delta: &WaveAccountingDelta,
        tolerance: f64,
    ) -> Result<f64, ContractViolation> {
        let r_fauna = checked_conservation_balance(
            &format!("{gate_id}_fauna"),
            &[before.fauna_biomass_kg, delta.fauna_growth_in_kg],
            &[after.fauna_biomass_kg, delta.fauna_decay_out_kg],
            tolerance,
        )?;
        let r_forage = checked_conservation_balance(
            &format!("{gate_id}_forage"),
            &[before.forage_biomass_kg, delta.forage_growth_in_kg],
            &[after.forage_biomass_kg, delta.forage_decay_out_kg],
            tolerance,
        )?;
        let r_scar = checked_conservation_balance(
            &format!("{gate_id}_scar"),
            &[before.forensic_scar_energy, delta.scar_added_in],
            &[after.forensic_scar_energy, delta.scar_decayed_out],
            tolerance,
        )?;
        let r_flow = checked_conservation_balance(
            &format!("{gate_id}_flow"),
            &[before.pre_entry_flow_units, delta.flow_inflow],
            &[after.pre_entry_flow_units, delta.flow_outflow],
            tolerance,
        )?;
        let total_res = checked_conservation_balance(
            gate_id,
            &[
                before.fauna_biomass_kg,
                before.forage_biomass_kg,
                before.forensic_scar_energy,
                before.pre_entry_flow_units,
                delta.fauna_growth_in_kg,
                delta.forage_growth_in_kg,
                delta.scar_added_in,
                delta.flow_inflow,
            ],
            &[
                after.fauna_biomass_kg,
                after.forage_biomass_kg,
                after.forensic_scar_energy,
                after.pre_entry_flow_units,
                delta.fauna_decay_out_kg,
                delta.forage_decay_out_kg,
                delta.scar_decayed_out,
                delta.flow_outflow,
            ],
            tolerance,
        )?;
        let _ = (r_fauna, r_forage, r_scar, r_flow);
        Ok(total_res)
    }

    /// Audit cross-cell field conservation against a baseline snapshot and accumulated delta,
    /// returning a structured [`ContractAuditReport`].
    pub fn verify_cross_cell_conservation(
        &self,
        before: &WaveAccountingTotals,
        delta: &WaveAccountingDelta,
        tolerance: f64,
    ) -> ContractAuditReport {
        let mut audit = ContractAuditReport::new("P21_farcamp_cross_cell_conservation");
        let after = self.total_accounting();
        audit.record_value(checked_conservation_balance(
            "cons_p21_fauna_biomass_kg",
            &[before.fauna_biomass_kg, delta.fauna_growth_in_kg],
            &[after.fauna_biomass_kg, delta.fauna_decay_out_kg],
            tolerance,
        ));
        audit.record_value(checked_conservation_balance(
            "cons_p21_forage_biomass_kg",
            &[before.forage_biomass_kg, delta.forage_growth_in_kg],
            &[after.forage_biomass_kg, delta.forage_decay_out_kg],
            tolerance,
        ));
        audit.record_value(checked_conservation_balance(
            "cons_p21_forensic_scar_energy",
            &[before.forensic_scar_energy, delta.scar_added_in],
            &[after.forensic_scar_energy, delta.scar_decayed_out],
            tolerance,
        ));
        audit.record_value(checked_conservation_balance(
            "cons_p21_pre_entry_flow_units",
            &[before.pre_entry_flow_units, delta.flow_inflow],
            &[after.pre_entry_flow_units, delta.flow_outflow],
            tolerance,
        ));
        audit.record_value(self.ecology_ttn.verify_marginal_conservation(1e-11));
        audit.record(verify_ensures(
            "ens_p21_non_citizen_domain_boundary",
            FARCAMP_NON_CITIZEN_ONLY && self.magic == FARCAMP_WAVE_MAGIC,
            "FarcampWaveField strictly governs non-citizen wilderness ecology",
        ));
        audit
    }

    fn habitat_attraction_score(&self, coord: ChunkCoord) -> f64 {
        let idx = self.macro_cell_index_for_chunk(coord);
        let static_score = self.macro_priors.get(idx).map_or(0.5, |cell| {
            let wildness = match cell.dominant_transect {
                SurveyTransect::T1Natural => 1.0,
                SurveyTransect::T2Rural => 0.85,
                SurveyTransect::T3SubUrban => 0.55,
                SurveyTransect::T4GeneralUrban => 0.30,
                SurveyTransect::T5UrbanCenter => 0.18,
                SurveyTransect::T6UrbanCore => 0.12,
            };
            (f64::from(cell.arable_suitability_01) * 0.45 + wildness * 0.55).clamp(0.05, 1.0)
        });
        let ttn_prosperity = self
            .nearest_ttn_node_for_chunk(coord)
            .and_then(|node| self.ecology_ttn.posterior_summary(node).ok())
            .map_or(0.60, |s| s.prosperity_score_01);
        (static_score * 0.70 + ttn_prosperity * 0.30).clamp(0.05, 1.0)
    }
}

fn build_fallback_hybrid_ttn(
    seed: u64,
    macro_priors: &Xar<SurveyMacroCell>,
    grid_dim: usize,
) -> HybridRingTtn {
    HybridRingTtn::from_survey_fallback(seed, macro_priors, grid_dim).unwrap_or_else(|_| {
        // Unreachable for valid non-empty inputs; fallback to minimal 2-node exact network.
        HybridRingTtn::build_synthetic_christaller_ring(seed, 10, &[0.5, 0.3], 0.75)
            .unwrap_or_else(|_| unreachable!("synthetic 10-node HybridRingTtn is always valid"))
    })
}

fn habitat_parameters_from_macro(
    macro_cell: Option<&SurveyMacroCell>,
) -> ([f64; FARCAMP_SPECIES_SLOTS], f64, f64, f64) {
    let (wildness, arable, urban_pressure) = match macro_cell {
        Some(cell) => {
            let wild = match cell.dominant_transect {
                SurveyTransect::T1Natural => 1.25_f64,
                SurveyTransect::T2Rural => 1.05,
                SurveyTransect::T3SubUrban => 0.65,
                SurveyTransect::T4GeneralUrban => 0.35,
                SurveyTransect::T5UrbanCenter => 0.22,
                SurveyTransect::T6UrbanCore => 0.15,
            };
            (
                wild,
                f64::from(cell.arable_suitability_01).clamp(0.10, 1.0),
                f64::from(cell.bid_rent_01).clamp(0.05, 1.0),
            )
        }
        None => (0.90, 0.50, 0.25),
    };

    // Baseline carrying capacities per 24x24 m wilderness chunk by species slot.
    let base_caps: [f64; FARCAMP_SPECIES_SLOTS] = [
        4.0,  // Deer
        2.5,  // Fox
        7.0,  // Hare
        6.0,  // Grouse
        4.5,  // Turkey
        4.0,  // Raccoon
        6.0,  // Mallard
        2.5,  // Heron
        2.0,  // Dog
        2.5,  // Cat
        8.0,  // Crow
        10.0, // Rodent
    ];
    let mut caps = [0.0_f64; FARCAMP_SPECIES_SLOTS];
    for (idx, &sp) in AnimalSpecies::ALL.iter().enumerate() {
        let scale = if sp.flees_vehicles_and_player() {
            wildness * (0.7 + 0.6 * arable)
        } else if sp.nocturnal_scavenger() {
            0.6 + 0.9 * urban_pressure
        } else if sp.water_loving() {
            0.5 + 0.8 * wildness
        } else {
            0.5 + 0.5 * urban_pressure + 0.3 * wildness
        };
        caps[idx] = (base_caps[idx] * scale).max(1.0);
    }

    let forage_cap_kg = (45.0 + 180.0 * arable * wildness).clamp(20.0, 450.0);
    let flow_eq = (4.0 + 28.0 * urban_pressure + 8.0 * arable).clamp(2.0, 64.0);
    // ~1 ecological event every 4-12 hours per folded chunk depending on activity gradient.
    let poisson_rate = ((1.0 / (8.0 * 3_600.0)) * (0.75 + 0.5 * wildness + 0.25 * urban_pressure))
        .clamp(1.0 / (24.0 * 3_600.0), 1.0 / 1_800.0);
    (caps, forage_cap_kg, flow_eq, poisson_rate)
}

fn find_valid_chunk_spawn<F>(
    origin: Point,
    start_lx: i32,
    start_ly: i32,
    species: AnimalSpecies,
    is_tile_allowed: &F,
) -> Option<Point>
where
    F: Fn(AnimalSpecies, Point) -> bool,
{
    let initial = Point::new(
        origin.x.saturating_add(start_lx),
        origin.y.saturating_add(start_ly),
    );
    if is_tile_allowed(species, initial) {
        return Some(initial);
    }
    // Deterministic expanding ring probe inside the 24x24 chunk so materialized fauna land on
    // walkable habitat-legal tiles without leaving the chunk bounds.
    for radius in 1..CHUNK_SIZE {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if dx.abs().max(dy.abs()) != radius {
                    continue;
                }
                let lx = start_lx + dx;
                let ly = start_ly + dy;
                if !(0..CHUNK_SIZE).contains(&lx) || !(0..CHUNK_SIZE).contains(&ly) {
                    continue;
                }
                let cand = Point::new(origin.x.saturating_add(lx), origin.y.saturating_add(ly));
                if is_tile_allowed(species, cand) {
                    return Some(cand);
                }
            }
        }
    }
    None
}

fn classify_poisson_event(seed: u64, coord: ChunkCoord, seq: u64) -> WaveEcologicalEventKind {
    let coord_word = ((coord.x as u32 as u64) << 32) | (coord.y as u32 as u64);
    let h = wrapping_hash_mix64(wrapping_hash_combine64(seed ^ 0x4556_4e54, coord_word) ^ seq);
    match h % 4 {
        0 => WaveEcologicalEventKind::WildlifeMigration,
        1 => WaveEcologicalEventKind::WeatherScarRecovery,
        2 => WaveEcologicalEventKind::ForageBloom,
        _ => WaveEcologicalEventKind::PreEntryCaravanArrival,
    }
}

/// Ensure the macro grid dimension constant matches [`SURVEY_GRID_DIM`].
pub const FARCAMP_DEFAULT_GRID_DIM: usize = SURVEY_GRID_DIM;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sandbox;

    fn sample_wilderness_snapshot(coord: ChunkCoord, epoch_secs: f64) -> WildernessChunkSnapshot {
        let origin = coord.origin();
        let animals = vec![
            AnimalAgent {
                id: 1,
                species: AnimalSpecies::Deer,
                pos: Point::new(origin.x + 3, origin.y + 4),
                facing: 1,
                needs: AnimalNeeds {
                    hunger: 30,
                    thirst: 20,
                    fear: 0,
                },
                activity: AnimalActivity::Grazing,
                home_anchor: Point::new(origin.x + 3, origin.y + 4),
                target: None,
            },
            AnimalAgent {
                id: 2,
                species: AnimalSpecies::Deer,
                pos: Point::new(origin.x + 8, origin.y + 9),
                facing: 2,
                needs: AnimalNeeds {
                    hunger: 25,
                    thirst: 15,
                    fear: 0,
                },
                activity: AnimalActivity::Idle,
                home_anchor: Point::new(origin.x + 8, origin.y + 9),
                target: None,
            },
            AnimalAgent {
                id: 3,
                species: AnimalSpecies::Fox,
                pos: Point::new(origin.x + 14, origin.y + 6),
                facing: 0,
                needs: AnimalNeeds {
                    hunger: 40,
                    thirst: 25,
                    fear: 0,
                },
                activity: AnimalActivity::Foraging,
                home_anchor: Point::new(origin.x + 14, origin.y + 6),
                target: None,
            },
            AnimalAgent {
                id: 4,
                species: AnimalSpecies::Mallard,
                pos: Point::new(origin.x + 18, origin.y + 19),
                facing: 3,
                needs: AnimalNeeds {
                    hunger: 20,
                    thirst: 10,
                    fear: 0,
                },
                activity: AnimalActivity::Drinking,
                home_anchor: Point::new(origin.x + 18, origin.y + 19),
                target: None,
            },
        ];
        WildernessChunkSnapshot {
            coord,
            animals,
            fauna_biomass_residual_kg: 0.0,
            forage_biomass_kg: 42.5,
            forensic_scar_energy: 18.0,
            pre_entry_flow_units: 7.5,
            epoch_secs,
        }
    }

    #[test]
    fn fold_unfold_roundtrip_preserves_exact_biomass_and_determinism() {
        let coord = ChunkCoord::new(5, -3);
        let snap = sample_wilderness_snapshot(coord, 1_000.0);
        let mut field_a = FarcampWaveField::new(42);
        let mut field_b = FarcampWaveField::new(42);

        let sum_a = field_a
            .fold_chunk_to_wave_summary(&snap)
            .expect("fold chunk A");
        let sum_b = field_b
            .fold_chunk_to_wave_summary(&snap)
            .expect("fold chunk B");
        assert_eq!(sum_a, sum_b);
        assert_eq!(
            field_a.macro_priors().len(),
            SURVEY_GRID_DIM * SURVEY_GRID_DIM
        );
        assert_eq!(field_a.folded_chunk_count(), 1);

        let unf_a = field_a
            .unfold_wave_summary_to_chunk(coord, 1_000.0, 100)
            .expect("immediate unfold A");
        let unf_b = field_b
            .unfold_wave_summary_to_chunk(coord, 1_000.0, 100)
            .expect("immediate unfold B");
        assert_eq!(unf_a, unf_b);
        assert_eq!(unf_a.snapshot.species_counts(), snap.species_counts());
        assert!(
            (unf_a.snapshot.total_fauna_biomass_kg() - snap.total_fauna_biomass_kg()).abs() < 1e-9
        );
        assert!((unf_a.snapshot.forage_biomass_kg - snap.forage_biomass_kg).abs() < 1e-9);
        assert!((unf_a.snapshot.forensic_scar_energy - snap.forensic_scar_energy).abs() < 1e-9);
        assert!((unf_a.snapshot.pre_entry_flow_units - snap.pre_entry_flow_units).abs() < 1e-9);
        assert!(unf_a.conservation_residual.abs() < 1e-9);

        let origin = coord.origin();
        for a in &unf_a.snapshot.animals {
            assert!(a.pos.x >= origin.x && a.pos.x < origin.x + CHUNK_SIZE);
            assert!(a.pos.y >= origin.y && a.pos.y < origin.y + CHUNK_SIZE);
        }
    }

    #[test]
    fn closed_form_72h_catchup_obeys_semigroup_and_conservation() {
        let coord = ChunkCoord::new(-4, 7);
        let snap = sample_wilderness_snapshot(coord, 0.0);
        let dt_72h = 72.0 * 3_600.0;

        // One-shot O(1) 72h jump.
        let mut field_one_shot = FarcampWaveField::new(573_114);
        field_one_shot
            .fold_chunk_to_wave_summary(&snap)
            .expect("fold one-shot");
        let before = field_one_shot.total_accounting();
        let (delta_one, events_one) = field_one_shot
            .advance_closed_form(coord, dt_72h)
            .expect("72h one-shot catch-up");

        // 72 sequential 1-hour steps must agree analytically with the single O(1) jump.
        let mut field_stepped = FarcampWaveField::new(573_114);
        field_stepped
            .fold_chunk_to_wave_summary(&snap)
            .expect("fold stepped");
        let mut events_stepped = Vec::new();
        for _ in 0..72 {
            let (_, ev) = field_stepped
                .advance_closed_form(coord, 3_600.0)
                .expect("1h step");
            events_stepped.extend(ev);
        }

        let s1 = field_one_shot.summary_for(coord).expect("one-shot summary");
        let s72 = field_stepped.summary_for(coord).expect("stepped summary");
        assert!((s1.forage_biomass_kg - s72.forage_biomass_kg).abs() < 1e-6);
        assert!((s1.total_fauna_biomass_kg() - s72.total_fauna_biomass_kg()).abs() < 1e-6);
        assert!((s1.forensic_scar_energy - s72.forensic_scar_energy).abs() < 1e-6);
        assert!((s1.pre_entry_flow_units - s72.pre_entry_flow_units).abs() < 1e-6);
        assert_eq!(events_one, events_stepped);
        assert!(
            !events_one.is_empty(),
            "72h absence should trigger Poisson ecological events"
        );
        assert!(
            s1.forensic_scar_energy < snap.forensic_scar_energy * 0.10,
            "72h weathering should decay >90% of initial scar energy"
        );

        let audit = field_one_shot.verify_cross_cell_conservation(&before, &delta_one, 1e-6);
        assert!(
            audit.is_clean(),
            "conservation violations: {:?}",
            audit.violations
        );
    }

    #[test]
    fn poisson_event_clock_is_deterministic_positive_and_validates_preconditions() {
        let coord = ChunkCoord::new(12, -9);
        let rate = 1.0 / 3_600.0;
        let dt_a = next_poisson_event_dt(99_173, coord, 0, rate).expect("valid rate");
        let dt_b = next_poisson_event_dt(99_173, coord, 0, rate).expect("valid rate repeat");
        assert_eq!(dt_a, dt_b);
        assert!(dt_a.is_finite() && dt_a > 0.0);

        let err = next_poisson_event_dt(99_173, coord, 0, 0.0).expect_err("zero rate must fail");
        assert_eq!(err.kind, ContractKind::Requires);
        let err_nan =
            next_poisson_event_dt(99_173, coord, 0, f64::NAN).expect_err("NaN rate must fail");
        assert_eq!(err_nan.kind, ContractKind::Requires);

        // Empirical mean over 512 draws should fall near 1/rate = 3600 s.
        let mut sum = 0.0_f64;
        for seq in 0..512_u64 {
            sum += next_poisson_event_dt(99_173, coord, seq, rate).expect("draw");
        }
        let mean = sum / 512.0;
        assert!(
            (2_400.0..=4_800.0).contains(&mean),
            "Poisson mean {mean:.1} s drifted far from expected 3600 s"
        );
    }

    #[test]
    fn cross_cell_border_migration_conserves_exact_biomass_forage_and_flow() {
        let mut field = FarcampWaveField::new(731);
        let c0 = ChunkCoord::new(0, 0);
        let c1 = ChunkCoord::new(1, 0);
        let c2 = ChunkCoord::new(0, 1);
        field
            .fold_chunk_to_wave_summary(&sample_wilderness_snapshot(c0, 0.0))
            .expect("fold c0");
        field
            .fold_chunk_to_wave_summary(&sample_wilderness_snapshot(c1, 0.0))
            .expect("fold c1");
        field
            .fold_chunk_to_wave_summary(&sample_wilderness_snapshot(c2, 0.0))
            .expect("fold c2");

        let before = field.total_accounting();
        let flux = field
            .apply_border_migration(c0, c1, AnimalSpecies::Deer, 0.25)
            .expect("direct border migration");
        assert!(flux.headcount_flux > 0.0);
        assert!(flux.fauna_biomass_flux_kg > 0.0);

        let entangled = field
            .resolve_entangled_border_migrations(24.0 * 3_600.0)
            .expect("entangled migrations");
        assert_eq!(entangled.len(), 2);

        let audit =
            field.verify_cross_cell_conservation(&before, &WaveAccountingDelta::default(), 1e-7);
        assert!(
            audit.is_clean(),
            "migration conservation failed: {:?}",
            audit.violations
        );
    }

    #[test]
    fn farcamp_wave_never_touches_named_citizens_in_county_shards() {
        let mut world = Sandbox::new(42);
        let store = world
            .ensure_county_shards_seeded(256)
            .expect("seed county shards");
        let residents_before = store.total_active_residents();
        let savings_before = store.total_county_savings_cents();
        assert_eq!(residents_before, 256);

        let coord = ChunkCoord::new(3, 2);
        let origin = coord.origin();
        world.spawn_animal(AnimalSpecies::Deer, Point::new(origin.x + 2, origin.y + 3));
        world.spawn_animal(AnimalSpecies::Fox, Point::new(origin.x + 6, origin.y + 8));
        assert_eq!(world.fauna_in_chunk(coord).len(), 2);

        let summary = world
            .fold_wilderness_chunk(coord, 12.0, 55.0, 8.0)
            .expect("fold wilderness chunk");
        assert_eq!(summary.total_concrete_fauna_count(), 2);
        assert!(world.fauna_in_chunk(coord).is_empty());

        let unfolded = world
            .unfold_wilderness_chunk(coord, summary.folded_epoch_secs + 72.0 * 3_600.0)
            .expect("unfold after 72h")
            .expect("chunk was folded");
        assert!(!unfolded.snapshot.animals.is_empty());
        assert_eq!(
            world.fauna_in_chunk(coord).len(),
            unfolded.snapshot.animals.len()
        );

        // Named citizens in P7 CountyShardedAgentStore must remain 100% untouched.
        let store_after = world.county_shards().expect("county shards still attached");
        assert_eq!(store_after.total_active_residents(), residents_before);
        assert_eq!(store_after.total_county_savings_cents(), savings_before);

        // Consuming unfold removed `coord` from the folded wave set (no double-counting!).
        assert!(
            world
                .farcamp_wave()
                .expect("farcamp_wave present")
                .summary_for(coord)
                .is_none()
        );
    }

    #[test]
    fn unfold_wilderness_chunk_removes_active_chunk_and_prevents_double_counting() {
        let mut field = FarcampWaveField::new(731);
        let c0 = ChunkCoord::new(2, 3);
        let c1 = ChunkCoord::new(3, 3);
        field
            .fold_chunk_to_wave_summary(&sample_wilderness_snapshot(c0, 0.0))
            .expect("fold c0");
        field
            .fold_chunk_to_wave_summary(&sample_wilderness_snapshot(c1, 0.0))
            .expect("fold c1");
        assert_eq!(field.folded_chunk_count(), 2);
        let initial_slots = field.summaries().len();

        // Consuming unfold removes c0 from the active folded wave set.
        let unfolded = field
            .unfold_wilderness_chunk(c0, 3_600.0, 200)
            .expect("consuming unfold c0");
        assert_eq!(field.folded_chunk_count(), 1);
        assert!(field.summary_for(c0).is_none());
        assert!(field.summary_for(c1).is_some());
        assert!(unfolded.conservation_residual.abs() < 1e-7);

        // Advance all & border migrations must ONLY touch remaining folded chunk c1 (0 migrations,
        // zero double-counting of active c0).
        let before = field.total_accounting();
        let c1_only_before = field
            .summary_for(c1)
            .expect("c1 still folded")
            .accounting_totals();
        assert!(
            (before.total_conserved_mass() - c1_only_before.total_conserved_mass()).abs() < 1e-9
        );

        let (delta, events) = field
            .advance_all_closed_form(24.0 * 3_600.0)
            .expect("advance folded chunks");
        assert!(events.iter().all(|e| e.coord == c1));
        let audit = field.verify_cross_cell_conservation(&before, &delta, 1e-6);
        assert!(audit.is_clean(), "violations: {:?}", audit.violations);

        let migrations = field
            .resolve_entangled_border_migrations(24.0 * 3_600.0)
            .expect("entangled migrations with single folded chunk");
        assert!(
            migrations.is_empty(),
            "unfolded c0 must not participate in border migrations"
        );

        // Re-folding c0 reuses its Xar slab slot and increments fold_count to 2.
        let refolded = field
            .fold_chunk_to_wave_summary(&unfolded.snapshot)
            .expect("refold c0");
        assert_eq!(refolded.fold_count, 2);
        assert_eq!(field.folded_chunk_count(), 2);
        assert_eq!(field.summaries().len(), initial_slots);
    }

    #[test]
    fn unfold_validates_walkable_spawn_positions_and_regional_sandbox_auto_inits() {
        let mut field = FarcampWaveField::new(42);
        let coord = ChunkCoord::new(4, -2);
        let origin = coord.origin();
        field
            .fold_chunk_to_wave_summary(&sample_wilderness_snapshot(coord, 0.0))
            .expect("fold coord");

        // Restrict allowed tiles to a single safe meadow strip `x == origin.x + 17`.
        let unfolded = field
            .unfold_wilderness_chunk_with_filter(coord, 0.0, 50, |_, pt| {
                pt.x == origin.x + 17 && pt.y >= origin.y + 5 && pt.y < origin.y + 15
            })
            .expect("filtered unfold");
        assert_eq!(unfolded.snapshot.animals.len(), 4);
        for animal in &unfolded.snapshot.animals {
            assert_eq!(animal.pos.x, origin.x + 17);
            assert!((origin.y + 5..origin.y + 15).contains(&animal.pos.y));
        }
        assert!(unfolded.conservation_residual.abs() < 1e-9);

        // When zero tiles are legal (e.g., 100% solid building/water), zero illegal animals spawn
        // and 100% of fauna biomass is conserved in `fauna_biomass_residual_kg`.
        let blocked_coord = ChunkCoord::new(6, -2);
        let snap = sample_wilderness_snapshot(blocked_coord, 0.0);
        let expected_mass = snap.total_fauna_biomass_kg();
        field
            .fold_chunk_to_wave_summary(&snap)
            .expect("fold blocked");
        let blocked_unfold = field
            .unfold_wilderness_chunk_with_filter(blocked_coord, 0.0, 90, |_, _| false)
            .expect("blocked unfold conserves mass");
        assert!(blocked_unfold.snapshot.animals.is_empty());
        assert!((blocked_unfold.snapshot.fauna_biomass_residual_kg - expected_mass).abs() < 1e-9);
        assert!(blocked_unfold.conservation_residual.abs() < 1e-9);

        // Live Sandbox unfold validates every spawned animal against walkability / buildings / water.
        let mut world = Sandbox::new(42);
        let c = ChunkCoord::new(1, 1);
        let o = c.origin();
        world.spawn_animal(AnimalSpecies::Deer, Point::new(o.x + 4, o.y + 4));
        world.spawn_animal(AnimalSpecies::Raccoon, Point::new(o.x + 8, o.y + 8));
        world
            .fold_wilderness_chunk(c, 5.0, 40.0, 3.0)
            .expect("fold sandbox chunk");
        let res = world
            .unfold_wilderness_chunk(c, 7_200.0)
            .expect("unfold sandbox chunk")
            .expect("was folded");
        assert!(
            world
                .farcamp_wave()
                .expect("field attached")
                .summary_for(c)
                .is_none()
        );
        for animal in &res.snapshot.animals {
            assert!(
                world.is_fauna_species_tile_allowed(animal.species, animal.pos),
                "unfolded {:?} landed on disallowed tile {:?}",
                animal.species,
                animal.pos
            );
            if !animal.species.water_loving() {
                assert!(
                    world.is_walkable(animal.pos),
                    "unfolded land {:?} landed on non-walkable tile {:?}",
                    animal.species,
                    animal.pos
                );
            }
        }
    }

    #[test]
    fn live_regional_sandbox_auto_inits_farcamp_and_steps_periodic_cadence() {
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
        .expect("in-memory regional world");
        let spawn = region.spawn();
        let mut world = Sandbox::from_region_at(region, spawn).expect("regional sandbox");

        // Live regional Sandbox creation auto-initializes P21 FarcampWaveField with real
        // 420-settlement HybridRingTtn built directly from RegionalWorld::atlas().settlements().
        assert!(
            world.farcamp_wave().is_some(),
            "regional Sandbox must auto-initialize farcamp_wave"
        );
        let ttn = world
            .regional_ecology_ttn()
            .expect("live regional HybridRingTtn must be attached");
        assert!(ttn.node_count() >= 17);
        assert_eq!(ttn.ring_nodes().len(), 16);
        assert!(
            ttn.memory_bytes() < crate::tensor_network::TTN_MAX_MEMORY_BUDGET_BYTES,
            "live regional HybridRingTtn RAM {} B exceeded 128 KB",
            ttn.memory_bytes()
        );

        // Stream chunks, fold two adjacent wilderness chunks, and advance periodic regional cadence.
        let _ = world.update_stream(16);
        let c0 = ChunkCoord::new(world.player().chunk().x + 8, world.player().chunk().y + 8);
        let c1 = ChunkCoord::new(c0.x + 1, c0.y);
        let o0 = c0.origin();
        let o1 = c1.origin();
        world.spawn_animal(AnimalSpecies::Deer, Point::new(o0.x + 6, o0.y + 6));
        world.spawn_animal(AnimalSpecies::Deer, Point::new(o1.x + 6, o1.y + 6));
        let collapses_before = world
            .farcamp_wave()
            .expect("field")
            .cumulative_ttn_collapses;
        world
            .fold_wilderness_chunk(c0, 8.0, 50.0, 6.0)
            .expect("fold c0");
        world
            .fold_wilderness_chunk(c1, 8.0, 50.0, 6.0)
            .expect("fold c1");
        assert_eq!(world.farcamp_wave().expect("field").folded_chunk_count(), 2);
        assert!(
            world
                .farcamp_wave()
                .expect("field")
                .cumulative_ttn_collapses
                >= collapses_before + 2,
            "folding wilderness chunks must inject ecological observations into live HybridRingTtn"
        );

        let before_migs = world
            .farcamp_wave()
            .expect("field")
            .cumulative_migrations_applied;
        let before_t = world
            .farcamp_wave()
            .expect("field")
            .summary_for(c0)
            .expect("c0 folded")
            .last_updated_secs;
        world.step_farcamp_wave_if_due(120);
        let after_migs = world
            .farcamp_wave()
            .expect("field")
            .cumulative_migrations_applied;
        let after_t = world
            .farcamp_wave()
            .expect("field")
            .summary_for(c0)
            .expect("c0 folded")
            .last_updated_secs;
        assert!(
            after_t > before_t,
            "periodic cadence must advance folded chunks in closed form"
        );
        assert!(
            after_migs > before_migs,
            "periodic cadence must resolve entangled border migrations across adjacent folded chunks"
        );
    }

    #[test]
    fn live_ttn_fold_unfold_modulates_p21_arrival_clock_and_propagates_to_neighbors() {
        let mut features = worldgen::regional::WorldFeatures::for_version(
            worldgen::regional::LEGACY_REGION_GENERATOR_VERSION,
        );
        features.pcg_v2 = true;
        features.urban_planning_v1 = true;
        let region = worldgen::regional::RegionalWorld::with_features(
            573_114,
            worldgen::regional::LEGACY_REGION_GENERATOR_VERSION,
            features,
        )
        .expect("regional world");
        let params = PseudoSurveyParams::inferred_from_regional_world(&region);
        let dataset = OntologicalSurveySynthesizer::synthesize(&params);

        let mut boom_field = FarcampWaveField::from_regional_world(&region, &dataset);
        let mut stress_field = FarcampWaveField::from_regional_world(&region, &dataset);
        assert_eq!(
            boom_field.ecology_ttn().node_count(),
            region.atlas().settlements().len()
        );

        // Pick a chunk near Regional hub #1 and a second chunk near neighboring Regional hub #2.
        let hub1 = boom_field.ecology_ttn().ring_nodes()[0] as usize;
        let hub2 = boom_field.ecology_ttn().ring_nodes()[1] as usize;
        let p1 = boom_field.ecology_ttn().node_coords()[hub1];
        let p2 = boom_field.ecology_ttn().node_coords()[hub2];
        let c1 = Point::new(p1[0], p1[1]).chunk();
        let c2 = Point::new(p2[0], p2[1]).chunk();

        // Fold healthy baseline chunk at neighbor hub #2 first in both fields.
        let base_c2 = sample_wilderness_snapshot(c2, 0.0);
        let _ = boom_field
            .fold_chunk_to_wave_summary(&base_c2)
            .expect("fold c2 boom");
        let _ = stress_field
            .fold_chunk_to_wave_summary(&base_c2)
            .expect("fold c2 stress");

        // Now fold a lush booming chunk at hub #1 in `boom_field` vs a heavily scarred depleted
        // chunk at hub #1 in `stress_field`.
        let mut lush_c1 = sample_wilderness_snapshot(c1, 0.0);
        lush_c1.forage_biomass_kg = 320.0;
        lush_c1.forensic_scar_energy = 0.2;

        let mut scarred_c1 = WildernessChunkSnapshot {
            coord: c1,
            animals: Vec::new(),
            fauna_biomass_residual_kg: 0.0,
            forage_biomass_kg: 2.0,
            forensic_scar_energy: 65.0,
            pre_entry_flow_units: 2.0,
            epoch_secs: 0.0,
        };

        let sum_boom = boom_field
            .fold_chunk_to_wave_summary(&lush_c1)
            .expect("fold lush c1");
        let sum_stress = stress_field
            .fold_chunk_to_wave_summary(&scarred_c1)
            .expect("fold scarred c1");

        // Local P21 arrival clock at hub #1 is strictly faster in Boom than Stressed!
        assert!(
            sum_boom.poisson_rate_per_sec > sum_stress.poisson_rate_per_sec,
            "local TTN posterior must modulate P21 Poisson arrival rate ({:.3e} vs {:.3e})",
            sum_boom.poisson_rate_per_sec,
            sum_stress.poisson_rate_per_sec
        );

        // Entangled regional ring neighbor hub #2 ALSO reflects the updated conditional hazard!
        let neighbor_boom = boom_field.summary_for(c2).expect("c2 in boom");
        let neighbor_stress = stress_field.summary_for(c2).expect("c2 in stress");
        assert!(
            neighbor_boom.poisson_rate_per_sec > neighbor_stress.poisson_rate_per_sec,
            "entangled regional ring neighbor must inherit TTN arrival clock shift ({:.3e} vs {:.3e})",
            neighbor_boom.poisson_rate_per_sec,
            neighbor_stress.poisson_rate_per_sec
        );

        // Consuming unfold also injects observation back into TTN cleanly & conserves mass.
        let before_unfold_collapses = boom_field.cumulative_ttn_collapses;
        let unfolded = boom_field
            .unfold_wilderness_chunk(c1, 3_600.0, 500)
            .expect("unfold c1");
        assert!(unfolded.conservation_residual.abs() < 1e-7);
        assert_eq!(
            boom_field.cumulative_ttn_collapses,
            before_unfold_collapses + 1
        );
        scarred_c1.forage_biomass_kg = 2.0;
        let _ = scarred_c1;
    }
}
