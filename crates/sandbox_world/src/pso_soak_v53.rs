//! `v53` Priority `1` (`T6`): Driver-Update PSO Invalidation Spec & Long-Haul Session Soak.
//!
//! - [`PsoDriverCacheKey`] binds every persisted binary pipeline-state blob to the exact GPU
//!   `vendor_id` / `device_id`, OS driver build hash, graphics backend tag, and the BLAKE3 digest of
//!   the shader source tree.
//! - [`validate_or_invalidate_driver_pso_manifest`] is a deterministic state machine proving that a
//!   driver/OS update, device swap, backend switch, shader edit, or corrupt manifest automatically
//!   discards every stale blob (`0` stale-blob reuse) and bumps a clean rebuild counter.
//! - [`simulate_long_haul_session_soak`] runs `>= 14,400` accelerated session ticks (`4 h`
//!   equivalent desktop session) verifying `0` entity / ledger drift, bounded memory, and
//!   state-exact `SLSAVE01` checkpoint round-trips.

#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use serde::{Deserialize, Serialize};

use crate::Sandbox;
use crate::agents::FLAG_ALIVE;
use crate::gameplay_loop::MAX_DAILY_LEDGER_ENTRIES;

/// Graphics backend tags persisted in [`PsoDriverCacheKey::backend_tag`].
pub const PSO_BACKEND_DX12: u8 = 1;
pub const PSO_BACKEND_VULKAN: u8 = 2;
pub const PSO_BACKEND_METAL: u8 = 3;
/// Manifest format version.
pub const PSO_MANIFEST_VERSION: u32 = 1;

/// Exact driver / device / backend / shader-tree identity for persisted PSO binary blobs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PsoDriverCacheKey {
    pub vendor_id: u32,
    pub device_id: u32,
    pub driver_build_hash: u64,
    pub backend_tag: u8,
    pub shader_tree_blake3: [u8; 32],
}

impl PsoDriverCacheKey {
    /// Canonical BLAKE3 digest of the little-endian key encoding.
    pub fn digest(&self) -> [u8; 32] {
        let mut h = blake3::Hasher::new();
        h.update(b"PSOKEY01");
        h.update(&self.vendor_id.to_le_bytes());
        h.update(&self.device_id.to_le_bytes());
        h.update(&self.driver_build_hash.to_le_bytes());
        h.update(&[self.backend_tag]);
        h.update(&self.shader_tree_blake3);
        *h.finalize().as_bytes()
    }

    /// Deterministic BLAKE3 of a shader source tree from `(relative_path, source)` pairs.
    pub fn hash_shader_tree(sources: &[(&str, &str)]) -> [u8; 32] {
        let mut sorted: Vec<&(&str, &str)> = sources.iter().collect();
        sorted.sort_by(|a, b| a.0.cmp(b.0));
        let mut h = blake3::Hasher::new();
        for (path, src) in sorted {
            h.update(path.as_bytes());
            h.update(&[0]);
            h.update(src.as_bytes());
            h.update(&[0]);
        }
        *h.finalize().as_bytes()
    }
}

/// One persisted binary pipeline blob entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsoBlobManifestEntry {
    pub pipeline_label: String,
    pub key_digest: [u8; 32],
    pub blob_blake3: [u8; 32],
    pub blob_len: u32,
}

/// Persisted PSO warm-cache manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsoDriverManifest {
    pub manifest_version: u32,
    pub key: PsoDriverCacheKey,
    pub key_digest: [u8; 32],
    pub entries: Vec<PsoBlobManifestEntry>,
    pub rebuild_counter: u32,
}

/// Validation verdict of [`validate_or_invalidate_driver_pso_manifest`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PsoManifestValidation {
    ColdBuildNoManifest,
    WarmHitReused,
    InvalidatedDriverUpdate,
    InvalidatedDeviceChange,
    InvalidatedBackendChange,
    InvalidatedShaderTreeChange,
    InvalidatedCorruptManifest,
}

impl PsoManifestValidation {
    pub const fn is_invalidation(self) -> bool {
        !matches!(self, Self::ColdBuildNoManifest | Self::WarmHitReused)
    }
}

/// Outcome of validating a stored manifest against the live driver key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsoInvalidationOutcome {
    pub validation: PsoManifestValidation,
    pub reused_blobs: usize,
    pub stale_blobs_discarded: usize,
    pub rebuilt_blobs: usize,
    /// Always `0`: no blob compiled under a different key is ever reused.
    pub stale_blob_reuse: usize,
    pub rebuild_counter: u32,
    pub manifest: PsoDriverManifest,
}

/// Deterministic stand-in for a driver PSO compile (blob identity bound to key digest + label).
fn compile_blob(key_digest: &[u8; 32], label: &str) -> PsoBlobManifestEntry {
    let mut h = blake3::Hasher::new();
    h.update(b"PSOBLOB1");
    h.update(key_digest);
    h.update(label.as_bytes());
    let blob = *h.finalize().as_bytes();
    PsoBlobManifestEntry {
        pipeline_label: label.to_string(),
        key_digest: *key_digest,
        blob_blake3: blob,
        blob_len: 4_096 + (u32::from(blob[0]) << 4),
    }
}

/// Validate a stored PSO manifest against the live driver key, reusing blobs only on an exact
/// key match and otherwise discarding every stale blob and rebuilding cleanly.
pub fn validate_or_invalidate_driver_pso_manifest(
    stored: Option<&PsoDriverManifest>,
    live: &PsoDriverCacheKey,
    pipeline_labels: &[&str],
) -> PsoInvalidationOutcome {
    let live_digest = live.digest();
    let rebuild_all = |validation: PsoManifestValidation, prev_counter: u32, stale: usize| {
        let entries: Vec<PsoBlobManifestEntry> = pipeline_labels
            .iter()
            .map(|l| compile_blob(&live_digest, l))
            .collect();
        let counter = if validation.is_invalidation() {
            prev_counter.saturating_add(1)
        } else {
            prev_counter
        };
        PsoInvalidationOutcome {
            validation,
            reused_blobs: 0,
            stale_blobs_discarded: stale,
            rebuilt_blobs: entries.len(),
            stale_blob_reuse: 0,
            rebuild_counter: counter,
            manifest: PsoDriverManifest {
                manifest_version: PSO_MANIFEST_VERSION,
                key: *live,
                key_digest: live_digest,
                entries,
                rebuild_counter: counter,
            },
        }
    };
    let Some(m) = stored else {
        return rebuild_all(PsoManifestValidation::ColdBuildNoManifest, 0, 0);
    };
    let stale = m.entries.len();
    let corrupt = m.manifest_version != PSO_MANIFEST_VERSION
        || m.key_digest != m.key.digest()
        || m.entries.iter().any(|e| {
            e.key_digest != m.key_digest
                || compile_blob(&m.key_digest, &e.pipeline_label).blob_blake3 != e.blob_blake3
        });
    if corrupt {
        return rebuild_all(
            PsoManifestValidation::InvalidatedCorruptManifest,
            m.rebuild_counter,
            stale,
        );
    }
    let verdict = if m.key.vendor_id != live.vendor_id || m.key.device_id != live.device_id {
        Some(PsoManifestValidation::InvalidatedDeviceChange)
    } else if m.key.backend_tag != live.backend_tag {
        Some(PsoManifestValidation::InvalidatedBackendChange)
    } else if m.key.driver_build_hash != live.driver_build_hash {
        Some(PsoManifestValidation::InvalidatedDriverUpdate)
    } else if m.key.shader_tree_blake3 != live.shader_tree_blake3 {
        Some(PsoManifestValidation::InvalidatedShaderTreeChange)
    } else {
        None
    };
    if let Some(v) = verdict {
        return rebuild_all(v, m.rebuild_counter, stale);
    }
    // Exact key match: reuse every valid blob, compile only missing labels.
    let mut entries = Vec::with_capacity(pipeline_labels.len());
    let mut reused = 0_usize;
    let mut rebuilt = 0_usize;
    for label in pipeline_labels {
        if let Some(e) = m.entries.iter().find(|e| e.pipeline_label == *label) {
            entries.push(e.clone());
            reused += 1;
        } else {
            entries.push(compile_blob(&live_digest, label));
            rebuilt += 1;
        }
    }
    let stale_reuse = entries
        .iter()
        .filter(|e| e.key_digest != live_digest)
        .count();
    PsoInvalidationOutcome {
        validation: PsoManifestValidation::WarmHitReused,
        reused_blobs: reused,
        stale_blobs_discarded: 0,
        rebuilt_blobs: rebuilt,
        stale_blob_reuse: stale_reuse,
        rebuild_counter: m.rebuild_counter,
        manifest: PsoDriverManifest {
            manifest_version: PSO_MANIFEST_VERSION,
            key: *live,
            key_digest: live_digest,
            entries,
            rebuild_counter: m.rebuild_counter,
        },
    }
}

/// Telemetry of the scripted cold -> warm -> driver update -> ... invalidation sequence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PsoDriverInvalidationTelemetry {
    pub transitions: Vec<PsoManifestValidation>,
    pub total_stale_blob_reuse: usize,
    pub total_stale_discarded: usize,
    pub final_rebuild_counter: u32,
    pub warm_hits_reused_all: bool,
    pub passed: bool,
}

/// Run the deterministic `cold -> warm -> OS driver update -> warm -> shader edit -> device swap ->
/// backend switch -> corrupt manifest -> warm` invalidation script.
pub fn simulate_driver_update_pso_invalidation_sequence() -> PsoDriverInvalidationTelemetry {
    let labels = [
        "pbr_forward_opaque",
        "pbr_forward_alpha_mask",
        "sku_atlas_instanced",
        "xpbd_cloth_skinned",
        "puddle_planar_reflection",
        "snow_drift_displacement",
    ];
    let tree_v1 = PsoDriverCacheKey::hash_shader_tree(&[
        ("pbr.wgsl", "fn fs_main() {}"),
        ("cloth.wgsl", "fn cs_cloth() {}"),
    ]);
    let tree_v2 = PsoDriverCacheKey::hash_shader_tree(&[
        ("pbr.wgsl", "fn fs_main() { /* puddle F0 = 0.02 */ }"),
        ("cloth.wgsl", "fn cs_cloth() {}"),
    ]);
    let rtx4090_old = PsoDriverCacheKey {
        vendor_id: 0x10DE,
        device_id: 0x2684,
        driver_build_hash: 0x5655_2e31_3830_0001,
        backend_tag: PSO_BACKEND_VULKAN,
        shader_tree_blake3: tree_v1,
    };
    let rtx4090_new_driver = PsoDriverCacheKey {
        driver_build_hash: 0x5655_2e31_3830_0002,
        ..rtx4090_old
    };
    let rtx4090_new_shaders = PsoDriverCacheKey {
        shader_tree_blake3: tree_v2,
        ..rtx4090_new_driver
    };
    let radeon_8060s = PsoDriverCacheKey {
        vendor_id: 0x1002,
        device_id: 0x1586,
        backend_tag: PSO_BACKEND_DX12,
        ..rtx4090_new_shaders
    };
    let radeon_vulkan = PsoDriverCacheKey {
        backend_tag: PSO_BACKEND_VULKAN,
        ..radeon_8060s
    };
    let script = [
        rtx4090_old,
        rtx4090_old,
        rtx4090_new_driver,
        rtx4090_new_driver,
        rtx4090_new_shaders,
        radeon_8060s,
        radeon_vulkan,
    ];
    let mut stored: Option<PsoDriverManifest> = None;
    let mut transitions = Vec::new();
    let mut stale_reuse = 0_usize;
    let mut stale_discarded = 0_usize;
    let mut warm_ok = true;
    for key in script {
        let out = validate_or_invalidate_driver_pso_manifest(stored.as_ref(), &key, &labels);
        stale_reuse += out.stale_blob_reuse;
        stale_discarded += out.stale_blobs_discarded;
        if out.validation == PsoManifestValidation::WarmHitReused
            && out.reused_blobs != labels.len()
        {
            warm_ok = false;
        }
        transitions.push(out.validation);
        stored = Some(out.manifest);
    }
    // Corrupt a blob hash on disk -> must be detected and rebuilt, then warm again.
    if let Some(m) = stored.as_mut()
        && let Some(e) = m.entries.first_mut()
    {
        e.blob_blake3[0] ^= 0xFF;
    }
    let live = radeon_vulkan;
    for _ in 0..2 {
        let out = validate_or_invalidate_driver_pso_manifest(stored.as_ref(), &live, &labels);
        stale_reuse += out.stale_blob_reuse;
        stale_discarded += out.stale_blobs_discarded;
        if out.validation == PsoManifestValidation::WarmHitReused
            && out.reused_blobs != labels.len()
        {
            warm_ok = false;
        }
        transitions.push(out.validation);
        stored = Some(out.manifest);
    }
    use PsoManifestValidation as V;
    let expected = [
        V::ColdBuildNoManifest,
        V::WarmHitReused,
        V::InvalidatedDriverUpdate,
        V::WarmHitReused,
        V::InvalidatedShaderTreeChange,
        V::InvalidatedDeviceChange,
        V::InvalidatedBackendChange,
        V::InvalidatedCorruptManifest,
        V::WarmHitReused,
    ];
    let final_counter = stored.as_ref().map_or(0, |m| m.rebuild_counter);
    let passed = transitions == expected && stale_reuse == 0 && final_counter == 5 && warm_ok;
    PsoDriverInvalidationTelemetry {
        transitions,
        total_stale_blob_reuse: stale_reuse,
        total_stale_discarded: stale_discarded,
        final_rebuild_counter: final_counter,
        warm_hits_reused_all: warm_ok,
        passed,
    }
}

/// Minimum accelerated ticks for a `4 h` equivalent desktop session (`1 tick = 1 s`).
pub const LONG_HAUL_MIN_TICKS: u64 = 14_400;

/// Long-haul continuous session soak verification report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LongHaulSessionSoakReport {
    pub seed: u64,
    pub accelerated_ticks: u64,
    pub equivalent_session_hours: f64,
    pub checkpoints: usize,
    pub checkpoint_state_digest_matches: usize,
    pub checkpoint_reserialized_bytes_identical: usize,
    pub slsave01_checkpoints_exact: bool,
    pub alive_agents_start: usize,
    pub alive_agents_end: usize,
    pub entity_drift: i64,
    pub cent_ledger_drift: i64,
    pub item_conservation_exact: bool,
    pub initial_save_bytes: usize,
    pub max_save_bytes: usize,
    pub final_save_bytes: usize,
    pub ledger_entries_bounded: bool,
    pub memory_stable: bool,
    pub wall_ms: f64,
    pub passed: bool,
}

fn alive_agents(world: &Sandbox) -> usize {
    world
        .agents
        .kinematics()
        .iter()
        .filter(|k| (k.flags & FLAG_ALIVE) != 0)
        .count()
}

fn canonical_state_digest(world: &Sandbox) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    if let Ok(js) = serde_json::to_vec(world.gameplay_loop()) {
        h.update(&js);
    }
    let acc = &world.economy().accounts;
    for (k, v) in &acc.balances {
        h.update(format!("{k:?}={v};").as_bytes());
    }
    h.update(&acc.total_cents_issued.to_le_bytes());
    for (item, qty) in world.economy().spoilage.current_site_totals() {
        h.update(format!("{item:?}={qty};").as_bytes());
    }
    h.update(&(alive_agents(world) as u64).to_le_bytes());
    *h.finalize().as_bytes()
}

/// Run a deterministic `>= 14,400`-tick accelerated (`4 h` equivalent) continuous session soak.
pub fn simulate_long_haul_session_soak(
    seed: u64,
    accelerated_ticks: u64,
) -> LongHaulSessionSoakReport {
    let t0 = std::time::Instant::now();
    let ticks = accelerated_ticks.max(LONG_HAUL_MIN_TICKS);
    let mut world = Sandbox::new(seed);
    world.populate_regional_living_world(48);
    let shop = world.ensure_playable_town_loop_seeded();
    world.seed_expanded_market_stock(shop);

    let alive_start = alive_agents(&world);
    let cents_gap_start =
        world.economy().accounts.sum_all_balances() - world.economy().accounts.total_cents_issued;
    let initial_bytes = world.to_binary().map_or(0, |b| b.len());
    let mut max_bytes = initial_bytes;
    let mut final_bytes = initial_bytes;
    let mut checkpoints = 0_usize;
    let mut digest_matches = 0_usize;
    let mut bytes_identical = 0_usize;
    let mut item_ok = true;
    let mut ledger_bounded = true;

    const STEP: u64 = 60;
    const CHECKPOINT_EVERY: u64 = 3_600;
    let mut elapsed = 0_u64;
    while elapsed < ticks {
        world.step_economy_ticks(STEP);
        elapsed += STEP;
        if world.economy().spoilage.check_item_conservation().is_err() {
            item_ok = false;
        }
        if world.gameplay_loop().ledger.len() > MAX_DAILY_LEDGER_ENTRIES {
            ledger_bounded = false;
        }
        if elapsed.is_multiple_of(CHECKPOINT_EVERY) {
            checkpoints += 1;
            if let Ok(bytes) = world.to_binary() {
                max_bytes = max_bytes.max(bytes.len());
                final_bytes = bytes.len();
                if let Ok(mut reloaded) = Sandbox::from_binary(&bytes) {
                    // Tier-2 agent blocks restore lazily; materialize them for a full-state audit.
                    let _ = reloaded.materialize_all_lazy_chunks();
                    if canonical_state_digest(&reloaded) == canonical_state_digest(&world) {
                        digest_matches += 1;
                    } else {
                        let gl = reloaded.gameplay_loop() == world.gameplay_loop();
                        let acc = reloaded.economy().accounts.balances
                            == world.economy().accounts.balances;
                        let sp = reloaded.economy().spoilage.current_site_totals()
                            == world.economy().spoilage.current_site_totals();
                        let al = alive_agents(&reloaded) == alive_agents(&world);
                        println!("V53_SOAK_MISMATCH gl={gl} acc={acc} sp={sp} alive={al}");
                    }
                    if reloaded.to_binary().is_ok_and(|b2| b2 == bytes) {
                        bytes_identical += 1;
                    }
                } else {
                    println!("V53_SOAK_RELOAD_FAILED");
                }
            }
        }
    }
    let alive_end = alive_agents(&world);
    let cents_gap_end =
        world.economy().accounts.sum_all_balances() - world.economy().accounts.total_cents_issued;
    let entity_drift = alive_end as i64 - alive_start as i64;
    let cent_drift = cents_gap_end - cents_gap_start;
    let memory_stable = max_bytes <= initial_bytes + initial_bytes / 2 + 256 * 1024;
    let slsave_exact = checkpoints >= 4 && digest_matches == checkpoints;
    let passed = ticks >= LONG_HAUL_MIN_TICKS
        && slsave_exact
        && entity_drift == 0
        && cent_drift == 0
        && item_ok
        && ledger_bounded
        && memory_stable;
    LongHaulSessionSoakReport {
        seed,
        accelerated_ticks: elapsed,
        equivalent_session_hours: elapsed as f64 / 3_600.0,
        checkpoints,
        checkpoint_state_digest_matches: digest_matches,
        checkpoint_reserialized_bytes_identical: bytes_identical,
        slsave01_checkpoints_exact: slsave_exact,
        alive_agents_start: alive_start,
        alive_agents_end: alive_end,
        entity_drift,
        cent_ledger_drift: cent_drift,
        item_conservation_exact: item_ok,
        initial_save_bytes: initial_bytes,
        max_save_bytes: max_bytes,
        final_save_bytes: final_bytes,
        ledger_entries_bounded: ledger_bounded,
        memory_stable,
        wall_ms: t0.elapsed().as_secs_f64() * 1_000.0,
        passed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v53_driver_update_pso_invalidation_state_machine_zero_stale_reuse() {
        let t = simulate_driver_update_pso_invalidation_sequence();
        assert!(t.passed, "{t:#?}");
        assert_eq!(t.total_stale_blob_reuse, 0);
        assert_eq!(t.final_rebuild_counter, 5);
    }

    #[test]
    fn v53_long_haul_4h_equivalent_session_soak_zero_drift_and_exact_checkpoints() {
        let rep = simulate_long_haul_session_soak(42, LONG_HAUL_MIN_TICKS);
        println!("V53_LONG_HAUL_SOAK {rep:?}");
        assert!(rep.passed, "{rep:#?}");
        assert!(rep.accelerated_ticks >= 14_400);
        assert!((rep.equivalent_session_hours - 4.0).abs() < 1e-9);
    }
}
