//! `Q-014` First-Class Sharded County `AgentStore` Soak & `SLSAVE01` Sharded Persistence
//! (`v51` Option 3b).
//!
//! Scales deterministic resident simulation & persistence past single-store (`65,536`) and
//! single-blob (`MAX_BINARY_SAVE_BYTES = 64 MiB`) limits to `>= 102,400` active county residents:
//! - Partitions the regional county across `16` (`4x4`) spatial [`CountyAgentShard`]s, each
//!   backed by a Structure-of-Arrays [`AgentStore`] + zero-heap 32-byte [`CompactShardResidentProfile`]
//!   (`~135 B/resident <= 304 B/resident` cohort density ceiling).
//! - Deterministic Rayon multi-shard parallel stepping (`step_parallel_tick`): full per-tick
//!   kinematic/routine/needs stepping on near-focus shards + staggered analytical catch-up on
//!   outer Tier-2 county shards (`dirty`-only tracking).
//! - Genuine `SLSAVE01`-framed per-shard deflate binary persistence (`<= MAX_BINARY_SAVE_BYTES = 64 MiB`
//!   per shard) with inner global metadata BLAKE3, sorted `16x16` block table with per-block BLAKE3,
//!   outer 32-byte whole-shard BLAKE3, and Merkle/root `SLSHRD01` county manifest digest.
//! - Preserves 100% tamper quarantine & rejection on corrupt magic, schema mismatch, header/metadata
//!   disagreement (even with repaired outer checksum), corrupt block/outer BLAKE3, duplicate block
//!   coordinates, duplicate `stable_id`, truncated payloads, or oversized `> 64 MiB` single blobs.

#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use flate2::{
    Compress, Compression, FlushCompress, Status, read::DeflateDecoder, write::DeflateEncoder,
};
use rayon::prelude::*;
use rustc_hash::FxHashSet;
use serde::{Deserialize, Serialize};
use worldgen::Point;

use crate::agents::{
    AgentId, AgentKinematic, AgentStore, AgentWarm, FLAG_ALIVE, FLAG_HOUSEHOLD, MAX_SIM_AGENTS,
};
use crate::coupled_life_cohort::CompactLifeAgent;
use crate::nav::CrowdStepStats;
use crate::needs::{ConditionFlags, NeedsPacked};
use crate::save::{SAVE_SCHEMA_VERSION, SaveError};
use crate::save_binary::{
    BINARY_FORMAT_VERSION, BINARY_SAVE_MAGIC, MAX_BINARY_CHUNKS, MAX_BINARY_SAVE_BYTES,
    MAX_BLOCK_UNCOMPRESSED_BYTES, SAVE_BLOCK_SIZE,
};
use crate::tiers::{Crowd4000FastPath, SimTier};

/// Default county shard grid dimensions (`4 x 4 = 16` spatial county shards).
pub const DEFAULT_COUNTY_SHARDS_X: usize = 4;
pub const DEFAULT_COUNTY_SHARDS_Y: usize = 4;
pub const DEFAULT_COUNTY_SHARD_COUNT: usize = DEFAULT_COUNTY_SHARDS_X * DEFAULT_COUNTY_SHARDS_Y;
/// Canonical `Q-014` soak population (`102,400` deterministic active residents = `16 * 6,400`).
pub const DEFAULT_SOAK_RESIDENTS: usize = 102_400;
/// Spatial width/height of each county shard sector in metres (`16 km`).
pub const COUNTY_SECTOR_SPAN_M: i32 = 16_384;
/// Staggered analytical cadence for outer Tier-2 county shards (`ticks`).
pub const TIER2_SHARD_CADENCE_TICKS: u64 = 8;
/// Hard per-resident cohort memory density ceiling (`304 B/resident`).
pub const MAX_COHORT_BYTES_PER_RESIDENT: usize = 304;
/// Magic header for the sharded `SLSAVE01` county manifest (`SLSHRD01`).
pub const SHARDED_MANIFEST_MAGIC: [u8; 8] = *b"SLSHRD01";

const _: () = assert!(std::mem::size_of::<CompactLifeAgent>() <= MAX_COHORT_BYTES_PER_RESIDENT);

static SHARD_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Packed binary record size per resident inside a `16x16` `SLSAVE01` shard chunk block (`102 B`):
/// `slot (4) + AgentKinematic (32) + AgentWarm (24) + NeedsPacked (8) + ConditionFlags (2) + Profile (32)`.
const PACKED_RESIDENT_RECORD_BYTES: usize = 102;

/// Zero-based spatial county shard identifier (`0..shard_count`).
#[derive(
    Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize,
)]
pub struct CountyShardId(pub u16);

/// Zero-heap 32-byte per-resident biological, economic, and schedule anchor stored alongside
/// [`AgentStore`] SoA slices in each [`CountyAgentShard`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct CompactShardResidentProfile {
    pub dna_seed: u64,
    pub home_x: i32,
    pub home_y: i32,
    pub work_x: i32,
    pub work_y: i32,
    pub savings_cents: i32,
    pub conatus_q15: u16,
    pub sleep_debt_q8: u16,
}

const _: () = assert!(std::mem::size_of::<CompactShardResidentProfile>() == 32);

/// Inner `global_blake3`-authenticated shard header metadata stored inside each shard's `SLSAVE01`
/// compressed global block. Mirrors `GlobalBinarySnapshot` header cross-checking so outer header
/// tampering is caught even if an attacker recomputes the trailing 32-byte BLAKE3.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct ShardGlobalHeaderMeta {
    shard_id: u16,
    shard_count: u16,
    grid_coord: (i32, i32),
    sector_center: (i32, i32),
    seed: u64,
    generator_version: u32,
    saved_tick: u64,
    active_residents: u32,
    total_slots: u32,
}

/// Per-shard entry in the county `SLSHRD01` manifest.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ShardManifestEntry {
    pub shard_id: CountyShardId,
    pub grid_coord: (i32, i32),
    pub saved_tick: u64,
    pub resident_count: u32,
    pub byte_len: u32,
    pub shard_blake3: [u8; 32],
}

/// Verified county manifest binding all `SLSAVE01` shard blobs under both a linear root digest
/// and a deterministic binary BLAKE3 Merkle tree root (`merkle_root_blake3`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ShardedSlsave01Manifest {
    pub magic: [u8; 8],
    pub schema_version: u32,
    pub generator_version: u32,
    pub seed: u64,
    pub county_tick: u64,
    pub total_residents: u32,
    pub shard_count: u16,
    pub entries: Vec<ShardManifestEntry>,
    pub county_root_blake3: [u8; 32],
    #[serde(default)]
    pub merkle_root_blake3: [u8; 32],
}

/// Cryptographic summary returned by [`verify_sharded_merkle_integrity`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ShardedMerkleIntegrityReport {
    pub shard_count: u16,
    pub total_residents: u32,
    pub merkle_root_blake3: [u8; 32],
    pub county_root_blake3: [u8; 32],
    pub verified_shards: usize,
}

/// Receipt emitted by [`CountyShardedAgentStore::migrate_resident_between_shards`] proving exact
/// identity (`stable_id`, `AgentId`), funds (`savings_cents`), and spatial continuity.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ResidentMigrationReceipt {
    pub stable_id: u64,
    pub from_shard: CountyShardId,
    pub to_shard: CountyShardId,
    pub from_agent_id: AgentId,
    pub to_agent_id: AgentId,
    pub savings_cents: i32,
    pub old_pos: Point,
    pub new_pos: Point,
}

fn merkle_leaf_blake3(e: &ShardManifestEntry) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(b"SLSHRD01:LEAF:v1");
    h.update(&e.shard_id.0.to_le_bytes());
    h.update(&e.grid_coord.0.to_le_bytes());
    h.update(&e.grid_coord.1.to_le_bytes());
    h.update(&e.saved_tick.to_le_bytes());
    h.update(&e.resident_count.to_le_bytes());
    h.update(&e.byte_len.to_le_bytes());
    h.update(&e.shard_blake3);
    *h.finalize().as_bytes()
}

fn merkle_parent_blake3(left: &[u8; 32], right: &[u8; 32]) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(b"SLSHRD01:NODE:v1");
    h.update(left);
    h.update(right);
    *h.finalize().as_bytes()
}

impl ShardedSlsave01Manifest {
    /// Deterministic domain-separated binary BLAKE3 Merkle root over all shard manifest entries.
    pub fn compute_merkle_root_blake3(&self) -> [u8; 32] {
        if self.entries.is_empty() {
            return *blake3::hash(b"SLSHRD01:EMPTY:v1").as_bytes();
        }
        let mut level: Vec<[u8; 32]> = self.entries.iter().map(merkle_leaf_blake3).collect();
        while level.len() > 1 {
            let mut next = Vec::with_capacity(level.len().div_ceil(2));
            let mut i = 0;
            while i < level.len() {
                let left = &level[i];
                let right = if i + 1 < level.len() {
                    &level[i + 1]
                } else {
                    left
                };
                next.push(merkle_parent_blake3(left, right));
                i += 2;
            }
            level = next;
        }
        level[0]
    }

    pub fn compute_root_blake3(&self) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&self.magic);
        hasher.update(&self.schema_version.to_le_bytes());
        hasher.update(&self.generator_version.to_le_bytes());
        hasher.update(&self.seed.to_le_bytes());
        hasher.update(&self.county_tick.to_le_bytes());
        hasher.update(&self.total_residents.to_le_bytes());
        hasher.update(&self.shard_count.to_le_bytes());
        for e in &self.entries {
            hasher.update(&e.shard_id.0.to_le_bytes());
            hasher.update(&e.grid_coord.0.to_le_bytes());
            hasher.update(&e.grid_coord.1.to_le_bytes());
            hasher.update(&e.saved_tick.to_le_bytes());
            hasher.update(&e.resident_count.to_le_bytes());
            hasher.update(&e.byte_len.to_le_bytes());
            hasher.update(&e.shard_blake3);
        }
        *hasher.finalize().as_bytes()
    }
}

/// Complete sharded `SLSAVE01` county save bundle (`manifest` + per-shard `SLSAVE01` binary blobs,
/// each strictly `<= MAX_BINARY_SAVE_BYTES = 64 MiB`).
#[derive(Clone, Debug)]
pub struct ShardedSlsave01Bundle {
    pub manifest: ShardedSlsave01Manifest,
    pub shard_blobs: Vec<Arc<Vec<u8>>>,
}

/// JSON- and `SLSAVE01`-embeddable verified snapshot of a [`CountyShardedAgentStore`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CountyShardsSnapshot {
    pub manifest: ShardedSlsave01Manifest,
    #[serde(default)]
    pub shard_blobs_b64: Vec<String>,
}

impl CountyShardsSnapshot {
    pub fn from_store(store: &CountyShardedAgentStore, parallel: bool) -> Result<Self, SaveError> {
        let bundle = store.to_sharded_slsave01_readonly(parallel)?;
        let shard_blobs_b64 = bundle
            .shard_blobs
            .iter()
            .map(|blob| encode_base64(blob.as_slice()))
            .collect();
        Ok(Self {
            manifest: bundle.manifest,
            shard_blobs_b64,
        })
    }

    pub fn into_store(self) -> Result<CountyShardedAgentStore, SaveError> {
        let mut shard_blobs = Vec::with_capacity(self.shard_blobs_b64.len());
        for b64 in &self.shard_blobs_b64 {
            let raw = decode_base64(b64)?;
            shard_blobs.push(Arc::new(raw));
        }
        CountyShardedAgentStore::from_sharded_slsave01(&ShardedSlsave01Bundle {
            manifest: self.manifest,
            shard_blobs,
        })
    }
}

impl ShardedSlsave01Bundle {
    pub fn total_compressed_bytes(&self) -> usize {
        self.shard_blobs.iter().map(|b| b.len()).sum()
    }

    pub fn max_shard_bytes(&self) -> usize {
        self.shard_blobs.iter().map(|b| b.len()).max().unwrap_or(0)
    }

    /// Verify per-shard BLAKE3 digests, `SLSAVE01` headers, and the global binary Merkle root.
    pub fn verify_merkle_integrity(&self) -> Result<ShardedMerkleIntegrityReport, SaveError> {
        verify_sharded_merkle_integrity(self)
    }
}

/// Deterministic cryptographic `BLAKE3` per-shard + global binary Merkle tree verification over
/// a complete `SLSHRD01` sharded county save bundle.
pub fn verify_sharded_merkle_integrity(
    bundle: &ShardedSlsave01Bundle,
) -> Result<ShardedMerkleIntegrityReport, SaveError> {
    let m = &bundle.manifest;
    if m.magic != SHARDED_MANIFEST_MAGIC {
        return Err(SaveError::Binary(
            "invalid sharded county manifest magic".into(),
        ));
    }
    if m.schema_version != SAVE_SCHEMA_VERSION {
        return Err(SaveError::UnsupportedSchema(m.schema_version));
    }
    let shard_count = usize::from(m.shard_count);
    if shard_count == 0
        || shard_count > 64
        || m.entries.len() != shard_count
        || bundle.shard_blobs.len() != shard_count
    {
        return Err(SaveError::Binary(
            "inconsistent county shard manifest count".into(),
        ));
    }
    if m.compute_root_blake3() != m.county_root_blake3 {
        return Err(SaveError::CorruptChecksum);
    }

    let mut total_residents = 0_u32;
    for (idx, entry) in m.entries.iter().enumerate() {
        if usize::from(entry.shard_id.0) != idx {
            return Err(SaveError::Binary(
                "non-canonical or duplicate county shard id".into(),
            ));
        }
        if entry.saved_tick > m.county_tick {
            return Err(SaveError::Binary(
                "shard saved_tick ahead of county_tick".into(),
            ));
        }
        let blob = bundle.shard_blobs[idx].as_slice();
        if blob.len() < 80 + 32
            || blob.len() > MAX_BINARY_SAVE_BYTES
            || blob.len() != entry.byte_len as usize
        {
            return Err(SaveError::Binary(
                "shard blob size mismatch or exceeds 64 MiB limit".into(),
            ));
        }
        if &blob[..8] != BINARY_SAVE_MAGIC.as_slice() {
            return Err(SaveError::Binary(
                "invalid SLSAVE01 magic in county shard".into(),
            ));
        }
        total_residents = total_residents.saturating_add(entry.resident_count);
    }
    if total_residents != m.total_residents {
        return Err(SaveError::Binary(
            "manifest resident sum disagrees with total_residents".into(),
        ));
    }

    // Verify every shard blob's trailing 32-byte BLAKE3 matches both payload hash and manifest entry.
    m.entries
        .par_iter()
        .zip(bundle.shard_blobs.par_iter())
        .try_for_each(|(entry, blob)| -> Result<(), SaveError> {
            let bytes = blob.as_slice();
            let (payload, trailing_hash) = bytes.split_at(bytes.len() - 32);
            if blake3::hash(payload).as_bytes() != trailing_hash
                || trailing_hash != entry.shard_blake3
            {
                return Err(SaveError::CorruptChecksum);
            }
            Ok(())
        })?;

    let computed_merkle = m.compute_merkle_root_blake3();
    if computed_merkle != m.merkle_root_blake3 {
        return Err(SaveError::CorruptChecksum);
    }

    Ok(ShardedMerkleIntegrityReport {
        shard_count: m.shard_count,
        total_residents,
        merkle_root_blake3: computed_merkle,
        county_root_blake3: m.county_root_blake3,
        verified_shards: shard_count,
    })
}

/// Telemetry emitted by one multi-shard parallel county tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CountyParallelTickStats {
    pub tick: u64,
    pub total_active_residents: usize,
    pub dirty_shards: usize,
    pub focus_shards_stepped: usize,
    pub tier2_cadence_shards_stepped: usize,
    pub residents_stepped_this_tick: usize,
    pub step_ms: f64,
}

/// Combined step + dirty-shard `SLSAVE01` persistence metrics for `Q-014` verification.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CountyStepAndSaveMetrics {
    pub tick: u64,
    pub total_residents: usize,
    pub bytes_per_resident: f64,
    pub compact_life_agent_pod_bytes: usize,
    pub dirty_shards_serialized: usize,
    pub step_ms: f64,
    pub dirty_save_ms: f64,
    pub combined_step_and_save_ms: f64,
    pub tier0_crowd_4000_ms: f64,
    pub max_shard_blob_bytes: usize,
    pub total_bundle_bytes: usize,
}

/// One spatial county shard owning up to `MAX_SIM_AGENTS` (`65,536`) residents in SoA layout.
#[derive(Clone, Debug)]
pub struct CountyAgentShard {
    pub shard_id: CountyShardId,
    pub grid_coord: (i32, i32),
    pub sector_center: Point,
    pub agents: AgentStore,
    pub profiles: Vec<CompactShardResidentProfile>,
    pub crowd_fast_path: Crowd4000FastPath,
    pub dirty: bool,
    pub last_saved_tick: u64,
    cached_slsave01: Option<Arc<Vec<u8>>>,
    cached_blake3: [u8; 32],
    active_slot_scratch: Vec<usize>,
}

impl CountyAgentShard {
    pub fn with_capacity(
        shard_id: CountyShardId,
        grid_coord: (i32, i32),
        sector_center: Point,
        cap: usize,
    ) -> Self {
        let clamped = cap.min(MAX_SIM_AGENTS);
        Self {
            shard_id,
            grid_coord,
            sector_center,
            agents: AgentStore::with_capacity(clamped),
            profiles: Vec::with_capacity(clamped),
            crowd_fast_path: Crowd4000FastPath::with_capacity(clamped.min(4_096)),
            dirty: true,
            last_saved_tick: 0,
            cached_slsave01: None,
            cached_blake3: [0_u8; 32],
            active_slot_scratch: Vec::with_capacity(clamped.min(4_096)),
        }
    }

    /// Total allocated heap bytes across `AgentStore` SoA slices (`kinematics`, `warm`, `needs`,
    /// `conditions`, `stable_to_slot`, `spatial`, cold maps) + `profiles`.
    pub fn resident_memory_bytes(&self) -> usize {
        self.agents.memory_bytes()
            + self.agents.needs.capacity() * std::mem::size_of::<NeedsPacked>()
            + self.agents.conditions.capacity() * std::mem::size_of::<ConditionFlags>()
            + self.profiles.capacity() * std::mem::size_of::<CompactShardResidentProfile>()
    }
}

/// First-class `100,000+` resident sharded county simulation & `SLSAVE01` persistence store.
#[derive(Clone, Debug)]
pub struct CountyShardedAgentStore {
    seed: u64,
    generator_version: u32,
    tick: u64,
    shards: Vec<CountyAgentShard>,
}

impl CountyShardedAgentStore {
    /// Deterministically populate `total_residents` (e.g. `102,400+`) across `16` (`4x4`) spatial
    /// county shards with unique `stable_id`s, distinct home/work routines, and calibrated needs.
    pub fn new_seeded_county(
        seed: u64,
        generator_version: u32,
        total_residents: usize,
    ) -> Result<Self, SaveError> {
        Self::new_seeded_with_shard_grid(
            seed,
            generator_version,
            total_residents,
            DEFAULT_COUNTY_SHARDS_X,
            DEFAULT_COUNTY_SHARDS_Y,
        )
    }

    pub fn new_seeded_with_shard_grid(
        seed: u64,
        generator_version: u32,
        total_residents: usize,
        shards_x: usize,
        shards_y: usize,
    ) -> Result<Self, SaveError> {
        let shard_count = shards_x.saturating_mul(shards_y);
        if shard_count == 0 || shard_count > 64 {
            return Err(SaveError::Binary(
                "invalid county shard grid dimensions".into(),
            ));
        }
        let max_total = shard_count.saturating_mul(MAX_SIM_AGENTS);
        if total_residents == 0 || total_residents > max_total {
            return Err(SaveError::Binary(
                "total county residents outside supported shard capacity".into(),
            ));
        }

        let base_per_shard = total_residents / shard_count;
        let remainder = total_residents % shard_count;
        let half_gx = (shards_x as i32) / 2;
        let half_gy = (shards_y as i32) / 2;

        struct ShardSpawnSpec {
            id: u16,
            grid_coord: (i32, i32),
            center: Point,
            count: usize,
            global_start: usize,
        }

        let specs: Vec<ShardSpawnSpec> = (0..shard_count)
            .map(|s_idx| {
                let gx = (s_idx % shards_x) as i32 - half_gx;
                let gy = (s_idx / shards_x) as i32 - half_gy;
                let center = Point::new(
                    gx * COUNTY_SECTOR_SPAN_M + COUNTY_SECTOR_SPAN_M / 2,
                    gy * COUNTY_SECTOR_SPAN_M + COUNTY_SECTOR_SPAN_M / 2,
                );
                let count = base_per_shard + usize::from(s_idx < remainder);
                let global_start = s_idx * base_per_shard + s_idx.min(remainder);
                ShardSpawnSpec {
                    id: s_idx as u16,
                    grid_coord: (gx, gy),
                    center,
                    count,
                    global_start,
                }
            })
            .collect();

        let shards: Result<Vec<CountyAgentShard>, SaveError> = specs
            .into_par_iter()
            .map(
                |ShardSpawnSpec {
                     id: s_id,
                     grid_coord,
                     center,
                     count,
                     global_start,
                 }| {
                    let mut shard = CountyAgentShard::with_capacity(
                        CountyShardId(s_id),
                        grid_coord,
                        center,
                        count,
                    );
                    for local_i in 0..count {
                        let global_id = (global_start + local_i) as u64 + 1;
                        let h0 = splitmix64(seed ^ global_id.wrapping_mul(0x9E37_79B9_7F4A_7C15));
                        let h1 = splitmix64(h0 ^ 0xBF58_476D_1CE4_E5B9);

                        // Spread residents across walkable street/plaza blocks inside the shard sector;
                        // cluster the first 4,096 residents of shard (0,0) inside a dense 240x240 m civic
                        // downtown district so `--crowd 4000` Tier-0 fast-path runs realistic steering!
                        let (hx, hy, wx, wy) = if local_i < 4_096 && grid_coord == (0, 0) {
                            let col = (local_i % 80) as i32;
                            let row = (local_i / 80) as i32;
                            let px = center.x - 160 + col * 3;
                            let py = center.y - 120 + row * 3;
                            let gx = px + if (local_i & 1) == 0 { 96 } else { -96 };
                            let gy = py + if (local_i & 2) == 0 { 72 } else { -72 };
                            (px, py, gx, gy)
                        } else {
                            // Distribute county residents across 4 town/village settlements per sector
                            // (85% dense town blocks, 15% outer rural homesteads).
                            let hub_idx = (h0 & 3) as i32;
                            let hub_cx = center.x + if (hub_idx & 1) == 0 { -3_200 } else { 3_200 };
                            let hub_cy = center.y + if (hub_idx & 2) == 0 { -3_200 } else { 3_200 };
                            let is_rural = ((h0 >> 4) % 20) < 3;
                            let half_box = if is_rural { 2_400_i32 } else { 192_i32 };
                            let span_u = (half_box * 2) as u64;
                            let px = hub_cx - half_box + (((h0 >> 8) % span_u) as i32);
                            let py = hub_cy - half_box + (((h0 >> 22) % span_u) as i32);
                            let dx = (((h1 % 161) as i32) - 80).clamp(-120, 120);
                            let dy = ((((h1 >> 12) % 161) as i32) - 80).clamp(-120, 120);
                            (px, py, px + dx, py + dy)
                        };

                        let tier = if local_i < 4_096 && grid_coord == (0, 0) {
                            SimTier::Tier0 as u8
                        } else if grid_coord == (0, 0) {
                            SimTier::Tier1 as u8
                        } else {
                            SimTier::Tier2 as u8
                        };
                        let hunger = (10 + (h0 >> 40) % 35) as u8;
                        let fatigue = (8 + (h0 >> 48) % 30) as u8;
                        let age_years = (18 + (h1 >> 32) % 62) as u8;
                        let temperament = ((h1 >> 40) & 0xFF) as u8;

                        let aid = shard
                            .agents
                            .spawn(
                                AgentKinematic {
                                    pos_x: hx,
                                    pos_y: hy,
                                    sub_x: 0,
                                    sub_y: 0,
                                    vel_x: 0,
                                    vel_y: 0,
                                    goal_x: wx,
                                    goal_y: wy,
                                    level: 0,
                                    facing: ((h0 >> 36) & 3) as u8,
                                    tier,
                                    activity: ((h1 >> 28) & 7) as u8,
                                    blocked_ticks: 0,
                                    hold: 0,
                                    flags: FLAG_ALIVE | FLAG_HOUSEHOLD,
                                },
                                AgentWarm {
                                    stable_id: global_id,
                                    hunger,
                                    fatigue,
                                    temperament,
                                    age_years,
                                    carrying: 0,
                                    flags: 0,
                                    meals: ((h1 >> 48) & 7) as u32,
                                    jobs: ((h1 >> 52) & 15) as u32,
                                },
                            )
                            .map_err(|e| SaveError::Binary(e.to_string()))?;

                        let mut needs = shard.agents.needs_of(aid);
                        needs.thirst = (12 + ((h1 >> 20) % 24)) as u8;
                        needs.warmth = 50;
                        needs.hygiene = (82 + ((h0 >> 56) % 18)) as u8;
                        needs.health = 96;
                        needs.stress = (8 + ((h1 >> 56) % 20)) as u8;
                        needs.morale = (68 + ((h0 >> 32) % 26)) as u8;
                        shard.agents.set_needs(aid, needs);

                        shard.profiles.push(CompactShardResidentProfile {
                            dna_seed: h0 ^ h1.rotate_left(17),
                            home_x: hx,
                            home_y: hy,
                            work_x: wx,
                            work_y: wy,
                            savings_cents: 45_000 + ((h1 & 0xFFFF) as i32) * 5,
                            conatus_q15: (19_000 + ((h0 >> 16) & 0x1FFF) as u16).min(32_767),
                            sleep_debt_q8: ((h1 >> 16) & 0x01FF) as u16,
                        });
                    }
                    Ok(shard)
                },
            )
            .collect();

        Ok(Self {
            seed,
            generator_version,
            tick: 0,
            shards: shards?,
        })
    }

    #[inline]
    pub fn seed(&self) -> u64 {
        self.seed
    }

    #[inline]
    pub fn generator_version(&self) -> u32 {
        self.generator_version
    }

    #[inline]
    pub fn tick(&self) -> u64 {
        self.tick
    }

    #[inline]
    pub fn shard_count(&self) -> usize {
        self.shards.len()
    }

    #[inline]
    pub fn shards(&self) -> &[CountyAgentShard] {
        &self.shards
    }

    pub fn shard(&self, id: CountyShardId) -> Option<&CountyAgentShard> {
        self.shards.iter().find(|s| s.shard_id == id)
    }

    pub fn total_active_residents(&self) -> usize {
        self.shards.iter().map(|s| s.agents.len()).sum()
    }

    /// Exact conserved sum of `savings_cents` across every alive resident in all county shards.
    pub fn total_county_savings_cents(&self) -> i64 {
        let mut total = 0_i64;
        for shard in &self.shards {
            for (idx, k) in shard.agents.kinematics.iter().enumerate() {
                if (k.flags & FLAG_ALIVE) != 0
                    && let Some(p) = shard.profiles.get(idx)
                {
                    total += i64::from(p.savings_cents);
                }
            }
        }
        total
    }

    /// Locate an alive resident by globally unique `stable_id` across all county shards.
    pub fn find_resident_by_stable_id(&self, stable_id: u64) -> Option<(CountyShardId, AgentId)> {
        if stable_id == 0 {
            return None;
        }
        for shard in &self.shards {
            if let Some(id) = shard.agents.slot_for_stable_id(stable_id)
                && shard.agents.is_alive(id)
            {
                return Some((shard.shard_id, id));
            }
        }
        None
    }

    /// Deterministically resolve the owning spatial [`CountyShardId`] nearest to world `pos`.
    pub fn shard_id_for_world_point(&self, pos: Point) -> CountyShardId {
        self.shards
            .iter()
            .min_by_key(|s| {
                let dx = i64::from(s.sector_center.x - pos.x);
                let dy = i64::from(s.sector_center.y - pos.y);
                (dx * dx + dy * dy, s.shard_id.0)
            })
            .map_or(CountyShardId(0), |s| s.shard_id)
    }

    /// Continuous cross-shard resident migration transferring one resident (`stable_id`) atomically
    /// from `from_shard` to `to_shard` at `arrival_pos`.
    ///
    /// Preserves exact `stable_id`, funds (`savings_cents`), physiological needs, conditions,
    /// cold inventories/DNA/relations, and total county population across all `102,400+` residents
    /// with zero duplication or leakage.
    pub fn migrate_resident_between_shards(
        &mut self,
        stable_id: u64,
        from_shard: CountyShardId,
        to_shard: CountyShardId,
        arrival_pos: Point,
    ) -> Result<ResidentMigrationReceipt, SaveError> {
        if stable_id == 0 {
            return Err(SaveError::Binary(
                "cannot migrate resident with zero stable_id".into(),
            ));
        }
        if !arrival_pos.in_bounds() {
            return Err(SaveError::Binary(
                "migration arrival_pos out of world bounds".into(),
            ));
        }
        let from_idx = self
            .shards
            .iter()
            .position(|s| s.shard_id == from_shard)
            .ok_or_else(|| SaveError::Binary("source county shard not found".into()))?;
        let to_idx = self
            .shards
            .iter()
            .position(|s| s.shard_id == to_shard)
            .ok_or_else(|| SaveError::Binary("destination county shard not found".into()))?;

        if from_idx == to_idx {
            let shard = &mut self.shards[from_idx];
            let aid = shard
                .agents
                .slot_for_stable_id(stable_id)
                .filter(|&id| shard.agents.is_alive(id))
                .ok_or_else(|| {
                    SaveError::Binary("resident stable_id not alive in source shard".into())
                })?;
            let slot = aid.0 as usize;
            let old_pos = Point::new(
                shard.agents.kinematics[slot].pos_x,
                shard.agents.kinematics[slot].pos_y,
            );
            shard.agents.kinematics[slot].pos_x = arrival_pos.x;
            shard.agents.kinematics[slot].pos_y = arrival_pos.y;
            let savings_cents = shard.profiles.get(slot).map_or(0, |p| p.savings_cents);
            shard.dirty = true;
            shard.cached_slsave01 = None;
            return Ok(ResidentMigrationReceipt {
                stable_id,
                from_shard,
                to_shard,
                from_agent_id: aid,
                to_agent_id: aid,
                savings_cents,
                old_pos,
                new_pos: arrival_pos,
            });
        }

        let (src, dst) = if from_idx < to_idx {
            let (left, right) = self.shards.split_at_mut(to_idx);
            (&mut left[from_idx], &mut right[0])
        } else {
            let (left, right) = self.shards.split_at_mut(from_idx);
            (&mut right[0], &mut left[to_idx])
        };

        let src_id = src
            .agents
            .slot_for_stable_id(stable_id)
            .filter(|&id| src.agents.is_alive(id))
            .ok_or_else(|| {
                SaveError::Binary("resident stable_id not alive in source shard".into())
            })?;
        if dst.agents.slot_for_stable_id(stable_id).is_some() {
            return Err(SaveError::Binary(
                "destination shard already contains resident stable_id".into(),
            ));
        }

        let src_slot = src_id.0 as usize;
        let mut kinematic = src.agents.kinematics[src_slot];
        let old_pos = Point::new(kinematic.pos_x, kinematic.pos_y);
        kinematic.pos_x = arrival_pos.x;
        kinematic.pos_y = arrival_pos.y;
        kinematic.flags |= FLAG_ALIVE;

        let warm = src.agents.warm[src_slot];
        let needs = src.agents.needs_of(src_id);
        let conditions = src.agents.conditions_of(src_id);
        let profile = src.profiles.get(src_slot).copied().unwrap_or_default();

        // Spawn on destination shard first so any capacity error leaves source intact.
        let dst_id = dst
            .agents
            .spawn(kinematic, warm)
            .map_err(|e| SaveError::Binary(e.to_string()))?;
        dst.agents.set_needs(dst_id, needs);
        dst.agents.set_conditions(dst_id, conditions);

        let dst_slot = dst_id.0 as usize;
        if dst.profiles.len() < dst.agents.slot_len() {
            dst.profiles.resize(
                dst.agents.slot_len(),
                CompactShardResidentProfile::default(),
            );
        }
        dst.profiles[dst_slot] = profile;

        // Transfer all optional cold per-agent maps cleanly before despawning source slot.
        if let Some(path) = src.agents.paths.remove(&src_id) {
            dst.agents.paths.insert(dst_id, path);
        }
        if let Some(bag) = src.agents.bags.remove(&src_id) {
            dst.agents.bags.insert(dst_id, bag);
        }
        if let Some(order) = src.agents.work_orders.remove(&src_id) {
            dst.agents.work_orders.insert(dst_id, order);
        }
        if let Some(mem) = src.agents.memories.remove(&src_id) {
            dst.agents.memories.insert(dst_id, mem);
        }
        if let Some(rel) = src.agents.relations.remove(&src_id) {
            dst.agents.relations.insert(dst_id, rel);
        }
        if let Some(dna) = src.agents.dnas.remove(&src_id) {
            dst.agents.dnas.insert(dst_id, dna);
        }
        if let Some(restored_dna) = src.agents.restored_stable_dnas.remove(&stable_id) {
            dst.agents
                .restored_stable_dnas
                .insert(stable_id, restored_dna);
        }

        let _ = src.agents.despawn(src_id);
        if let Some(slot_prof) = src.profiles.get_mut(src_slot) {
            *slot_prof = CompactShardResidentProfile::default();
        }
        src.dirty = true;
        src.cached_slsave01 = None;
        dst.dirty = true;
        dst.cached_slsave01 = None;

        Ok(ResidentMigrationReceipt {
            stable_id,
            from_shard,
            to_shard,
            from_agent_id: src_id,
            to_agent_id: dst_id,
            savings_cents: profile.savings_cents,
            old_pos,
            new_pos: arrival_pos,
        })
    }

    /// Convenience wrapper migrating a resident addressed by shard-local [`AgentId`].
    pub fn migrate_agent_id_between_shards(
        &mut self,
        from_shard: CountyShardId,
        agent_id: AgentId,
        to_shard: CountyShardId,
        arrival_pos: Point,
    ) -> Result<ResidentMigrationReceipt, SaveError> {
        let stable_id = self
            .shard(from_shard)
            .and_then(|s| s.agents.get_warm(agent_id))
            .map(|w| w.stable_id)
            .ok_or_else(|| {
                SaveError::Binary("resident AgentId not alive in source shard".into())
            })?;
        self.migrate_resident_between_shards(stable_id, from_shard, to_shard, arrival_pos)
    }

    /// Deterministically hand off all alive residents whose world position has crossed into another
    /// spatial county shard, sorted by `stable_id`.
    pub fn migrate_border_crossing_residents(
        &mut self,
    ) -> Result<Vec<ResidentMigrationReceipt>, SaveError> {
        let mut pending: Vec<(u64, CountyShardId, CountyShardId, Point)> = Vec::new();
        for shard in &self.shards {
            for (idx, k) in shard.agents.kinematics.iter().enumerate() {
                if (k.flags & FLAG_ALIVE) == 0 {
                    continue;
                }
                let pos = Point::new(k.pos_x, k.pos_y);
                let target_shard = self.shard_id_for_world_point(pos);
                if target_shard != shard.shard_id {
                    let stable_id = shard.agents.warm[idx].stable_id;
                    if stable_id != 0 {
                        pending.push((stable_id, shard.shard_id, target_shard, pos));
                    }
                }
            }
        }
        pending.sort_unstable_by_key(|&(sid, _, _, _)| sid);
        let mut receipts = Vec::with_capacity(pending.len());
        for (sid, from_s, to_s, pos) in pending {
            receipts.push(self.migrate_resident_between_shards(sid, from_s, to_s, pos)?);
        }
        Ok(receipts)
    }

    /// Total heap memory allocated across all county shards' `AgentStore`s + `CompactShardResidentProfile`s.
    pub fn resident_memory_bytes_total(&self) -> usize {
        self.shards
            .iter()
            .map(CountyAgentShard::resident_memory_bytes)
            .sum()
    }

    /// Measured resident cohort memory density in bytes/resident (`<= 304 B/resident`).
    pub fn bytes_per_resident(&self) -> f64 {
        let n = self.total_active_residents().max(1);
        self.resident_memory_bytes_total() as f64 / n as f64
    }

    /// Deterministic whole-county cryptographic BLAKE3 digest across `seed`, `generator_version`,
    /// `tick`, and every alive resident's SoA + cohort profile state across all shards.
    pub fn state_blake3_digest(&self) -> [u8; 32] {
        let shard_digests: Vec<[u8; 32]> = self
            .shards
            .par_iter()
            .map(compute_shard_live_state_blake3)
            .collect();
        let mut root = blake3::Hasher::new();
        root.update(&self.seed.to_le_bytes());
        root.update(&self.generator_version.to_le_bytes());
        root.update(&self.tick.to_le_bytes());
        for d in &shard_digests {
            root.update(d);
        }
        *root.finalize().as_bytes()
    }

    /// Advance one deterministic multi-shard Rayon parallel simulation tick across all `100,000+`
    /// county residents:
    /// - Near-focus county shards (`<= 12 km` of `focus`) step active kinematics, physiological
    ///   needs, and O(active) `2 m` spatial hashes every tick (`dirty = true`).
    /// - Outer Tier-2 county shards execute analytical schedule & physiological catch-up on a
    ///   staggered `TIER2_SHARD_CADENCE_TICKS` cadence, leaving clean shards untouched (`dirty = false`)
    ///   between cadence ticks so dirty-shard `SLSAVE01` checkpoints avoid redundant recompression.
    pub fn step_parallel_tick(&mut self, focus: Point) -> CountyParallelTickStats {
        let t0 = Instant::now();
        self.tick = self.tick.saturating_add(1);
        let tick_now = self.tick;
        let focus_radius_sq = i64::from(COUNTY_SECTOR_SPAN_M * 3 / 4).pow(2);

        let per_shard: Vec<(usize, bool, bool, usize)> = self
            .shards
            .par_iter_mut()
            .map(|shard| {
                let dx = i64::from(shard.sector_center.x - focus.x);
                let dy = i64::from(shard.sector_center.y - focus.y);
                let is_focus_shard = dx * dx + dy * dy <= focus_radius_sq;
                let is_tier2_cadence = !is_focus_shard
                    && (tick_now + u64::from(shard.shard_id.0))
                        .is_multiple_of(TIER2_SHARD_CADENCE_TICKS);

                let alive = shard.agents.len();
                if is_focus_shard {
                    step_focus_shard_deterministic(shard, tick_now);
                    (alive, true, false, alive)
                } else if is_tier2_cadence {
                    step_tier2_analytical_shard_deterministic(shard, tick_now);
                    (alive, false, true, alive)
                } else {
                    (alive, false, false, 0)
                }
            })
            .collect();

        let mut total_active = 0_usize;
        let mut focus_stepped = 0_usize;
        let mut tier2_stepped = 0_usize;
        let mut residents_stepped = 0_usize;
        for (alive, f_step, t2_step, r_step) in per_shard {
            total_active += alive;
            focus_stepped += usize::from(f_step);
            tier2_stepped += usize::from(t2_step);
            residents_stepped += r_step;
        }
        let dirty_shards = self
            .shards
            .iter()
            .filter(|s| s.dirty || s.cached_slsave01.is_none())
            .count();

        CountyParallelTickStats {
            tick: tick_now,
            total_active_residents: total_active,
            dirty_shards,
            focus_shards_stepped: focus_stepped,
            tier2_cadence_shards_stepped: tier2_stepped,
            residents_stepped_this_tick: residents_stepped,
            step_ms: t0.elapsed().as_secs_f64() * 1000.0,
        }
    }

    /// Execute one zero-heap-churn `4,000`-agent Tier-0 crowd steering & `2 m` spatial rebuild frame
    /// (`<= 0.15 ms/frame` in `--release`) on the nearest county shard to `focus`.
    pub fn step_focus_tier0_crowd_4000(&mut self, focus: Point) -> (CrowdStepStats, f64) {
        let Some(shard) = self.shards.iter_mut().min_by_key(|s| {
            let dx = i64::from(s.sector_center.x - focus.x);
            let dy = i64::from(s.sector_center.y - focus.y);
            (dx * dx + dy * dy, s.shard_id.0)
        }) else {
            return (CrowdStepStats::default(), 0.0);
        };
        let t0 = Instant::now();
        let stats = shard
            .crowd_fast_path
            .step_tier0_frame(&mut shard.agents, 4_000);
        let dt_ms = t0.elapsed().as_secs_f64() * 1000.0;
        shard.dirty = true;
        shard.cached_slsave01 = None;
        (stats, dt_ms)
    }

    /// Incrementally serialize all dirty (or uncached) county shards in parallel into genuine
    /// `SLSAVE01` binary blobs (`<= MAX_BINARY_SAVE_BYTES = 64 MiB` each), reusing verified
    /// immutable `Arc<Vec<u8>>` blobs for clean outer shards.
    pub fn serialize_dirty_shards_slsave01(
        &mut self,
    ) -> Result<(ShardedSlsave01Bundle, f64, usize), SaveError> {
        let t0 = Instant::now();
        let seed = self.seed;
        let gen_ver = self.generator_version;
        let county_tick = self.tick;
        let shard_count = self.shards.len() as u16;

        let dirty_encoded = self
            .shards
            .iter()
            .filter(|s| s.dirty || s.cached_slsave01.is_none())
            .count();

        self.shards
            .par_iter_mut()
            .try_for_each(|shard| -> Result<(), SaveError> {
                if shard.dirty || shard.cached_slsave01.is_none() {
                    let bytes =
                        encode_shard_slsave01(shard, shard_count, seed, gen_ver, county_tick)?;
                    if bytes.len() > MAX_BINARY_SAVE_BYTES {
                        return Err(SaveError::Binary(
                            "county shard SLSAVE01 blob exceeds 64 MiB limit".into(),
                        ));
                    }
                    let tail = bytes
                        .get(bytes.len().saturating_sub(32)..)
                        .filter(|s| s.len() == 32)
                        .ok_or_else(|| {
                            SaveError::Binary("truncated county shard SLSAVE01 checksum".into())
                        })?;
                    let mut hash = [0_u8; 32];
                    hash.copy_from_slice(tail);
                    shard.last_saved_tick = county_tick;
                    shard.cached_blake3 = hash;
                    shard.cached_slsave01 = Some(Arc::new(bytes));
                    shard.dirty = false;
                }
                Ok(())
            })?;

        let mut entries = Vec::with_capacity(self.shards.len());
        let mut shard_blobs = Vec::with_capacity(self.shards.len());
        let mut total_residents = 0_u32;

        for shard in &self.shards {
            let blob = shard
                .cached_slsave01
                .as_ref()
                .ok_or_else(|| SaveError::Binary("missing cached shard SLSAVE01 blob".into()))?;
            let rc = shard.agents.len() as u32;
            total_residents = total_residents.saturating_add(rc);
            entries.push(ShardManifestEntry {
                shard_id: shard.shard_id,
                grid_coord: shard.grid_coord,
                saved_tick: shard.last_saved_tick,
                resident_count: rc,
                byte_len: blob.len() as u32,
                shard_blake3: shard.cached_blake3,
            });
            shard_blobs.push(Arc::clone(blob));
        }

        let mut manifest = ShardedSlsave01Manifest {
            magic: SHARDED_MANIFEST_MAGIC,
            schema_version: SAVE_SCHEMA_VERSION,
            generator_version: gen_ver,
            seed,
            county_tick,
            total_residents,
            shard_count,
            entries,
            county_root_blake3: [0_u8; 32],
            merkle_root_blake3: [0_u8; 32],
        };
        manifest.county_root_blake3 = manifest.compute_root_blake3();
        manifest.merkle_root_blake3 = manifest.compute_merkle_root_blake3();

        let save_ms = t0.elapsed().as_secs_f64() * 1000.0;
        Ok((
            ShardedSlsave01Bundle {
                manifest,
                shard_blobs,
            },
            save_ms,
            dirty_encoded,
        ))
    }

    /// Convenience combined step + dirty-shard `SLSAVE01` checkpoint helper returning full `Q-014`
    /// latency & memory density telemetry (`< 30.0 ms`, `<= 304 B/resident`).
    pub fn step_and_save_dirty_slsave01(
        &mut self,
        focus: Point,
    ) -> Result<(ShardedSlsave01Bundle, CountyStepAndSaveMetrics), SaveError> {
        let (_, crowd_ms) = self.step_focus_tier0_crowd_4000(focus);
        let tick_stats = self.step_parallel_tick(focus);
        let (bundle, save_ms, dirty_encoded) = self.serialize_dirty_shards_slsave01()?;
        let metrics = CountyStepAndSaveMetrics {
            tick: self.tick,
            total_residents: self.total_active_residents(),
            bytes_per_resident: self.bytes_per_resident(),
            compact_life_agent_pod_bytes: std::mem::size_of::<CompactLifeAgent>(),
            dirty_shards_serialized: dirty_encoded,
            step_ms: tick_stats.step_ms,
            dirty_save_ms: save_ms,
            combined_step_and_save_ms: tick_stats.step_ms + save_ms,
            tier0_crowd_4000_ms: crowd_ms,
            max_shard_blob_bytes: bundle.max_shard_bytes(),
            total_bundle_bytes: bundle.total_compressed_bytes(),
        };
        Ok((bundle, metrics))
    }

    /// Cold load & full tamper-quarantine verification of a sharded `SLSAVE01` county bundle.
    pub fn from_sharded_slsave01(bundle: &ShardedSlsave01Bundle) -> Result<Self, SaveError> {
        let m = &bundle.manifest;
        if m.magic != SHARDED_MANIFEST_MAGIC {
            return Err(SaveError::Binary(
                "invalid sharded county manifest magic".into(),
            ));
        }
        if m.schema_version != SAVE_SCHEMA_VERSION {
            return Err(SaveError::UnsupportedSchema(m.schema_version));
        }
        let shard_count = usize::from(m.shard_count);
        if shard_count == 0
            || shard_count > 64
            || m.entries.len() != shard_count
            || bundle.shard_blobs.len() != shard_count
        {
            return Err(SaveError::Binary(
                "inconsistent county shard manifest count".into(),
            ));
        }
        if m.compute_root_blake3() != m.county_root_blake3 {
            return Err(SaveError::CorruptChecksum);
        }
        if m.merkle_root_blake3 != [0_u8; 32]
            && m.compute_merkle_root_blake3() != m.merkle_root_blake3
        {
            return Err(SaveError::CorruptChecksum);
        }

        // Verify shard IDs are strictly sequential 0..shard_count with no duplicates or gaps.
        for (idx, entry) in m.entries.iter().enumerate() {
            if usize::from(entry.shard_id.0) != idx {
                return Err(SaveError::Binary(
                    "non-canonical or duplicate county shard id".into(),
                ));
            }
            if entry.saved_tick > m.county_tick {
                return Err(SaveError::Binary(
                    "shard saved_tick ahead of county_tick".into(),
                ));
            }
            if entry.byte_len as usize > MAX_BINARY_SAVE_BYTES
                || bundle.shard_blobs[idx].len() != entry.byte_len as usize
            {
                return Err(SaveError::Binary(
                    "shard blob size mismatch or exceeds 64 MiB limit".into(),
                ));
            }
        }

        // Decode & validate every shard SLSAVE01 binary blob in parallel.
        let decoded_shards: Result<Vec<(CountyAgentShard, Vec<u64>)>, SaveError> = m
            .entries
            .par_iter()
            .zip(bundle.shard_blobs.par_iter())
            .map(|(entry, blob)| decode_shard_slsave01(blob, entry, m))
            .collect();

        let pairs = decoded_shards?;
        let mut total_residents = 0_u32;
        let mut global_stable_ids =
            FxHashSet::with_capacity_and_hasher(m.total_residents as usize, Default::default());
        let mut shards = Vec::with_capacity(shard_count);

        for (shard, stable_ids) in pairs {
            total_residents = total_residents.saturating_add(shard.agents.len() as u32);
            for sid in stable_ids {
                if !global_stable_ids.insert(sid) {
                    return Err(SaveError::Binary(
                        "duplicate resident stable_id across county shards".into(),
                    ));
                }
            }
            shards.push(shard);
        }

        if total_residents != m.total_residents {
            return Err(SaveError::Binary(
                "decoded county resident total disagrees with manifest".into(),
            ));
        }

        Ok(Self {
            seed: m.seed,
            generator_version: m.generator_version,
            tick: m.county_tick,
            shards,
        })
    }

    /// Atomic write-temp-fsync-rename of the sharded `SLSAVE01` bundle to `dir`
    /// (`manifest.slshrd` + `shard_XX.slsave`, every file strictly `<= 64 MiB`).
    pub fn save_bundle_to_dir(&mut self, dir: &Path) -> Result<usize, SaveError> {
        let (bundle, _, _) = self.serialize_dirty_shards_slsave01()?;
        fs::create_dir_all(dir).map_err(|e| SaveError::Io(e.to_string()))?;
        let mut written = 0_usize;
        for (entry, blob) in bundle
            .manifest
            .entries
            .iter()
            .zip(bundle.shard_blobs.iter())
        {
            let shard_path = dir.join(format!("shard_{:02}.slsave", entry.shard_id.0));
            atomic_write_bounded(&shard_path, blob)?;
            written += blob.len();
        }
        let manifest_bytes = serde_json::to_vec(&bundle.manifest)?;
        let manifest_path = dir.join("manifest.slshrd");
        atomic_write_bounded(&manifest_path, &manifest_bytes)?;
        written += manifest_bytes.len();
        Ok(written)
    }

    /// Immutable `SLSAVE01` bundle serialization (`&self`, respecting `parallel` so serial frame
    /// saves never wake the global Rayon pool).
    pub fn to_sharded_slsave01_readonly(
        &self,
        parallel: bool,
    ) -> Result<ShardedSlsave01Bundle, SaveError> {
        let seed = self.seed;
        let gen_ver = self.generator_version;
        let county_tick = self.tick;
        let shard_count = self.shards.len() as u16;

        type EncodedCountyShard = (Arc<Vec<u8>>, [u8; 32], u64);

        let encode_one = |shard: &CountyAgentShard| -> Result<EncodedCountyShard, SaveError> {
            if !shard.dirty
                && let Some(blob) = shard.cached_slsave01.as_ref()
            {
                return Ok((Arc::clone(blob), shard.cached_blake3, shard.last_saved_tick));
            }
            let bytes = encode_shard_slsave01(shard, shard_count, seed, gen_ver, county_tick)?;
            if bytes.len() > MAX_BINARY_SAVE_BYTES {
                return Err(SaveError::Binary(
                    "county shard SLSAVE01 blob exceeds 64 MiB limit".into(),
                ));
            }
            let tail = bytes
                .get(bytes.len().saturating_sub(32)..)
                .filter(|s| s.len() == 32)
                .ok_or_else(|| {
                    SaveError::Binary("truncated county shard SLSAVE01 checksum".into())
                })?;
            let mut hash = [0_u8; 32];
            hash.copy_from_slice(tail);
            Ok((Arc::new(bytes), hash, county_tick))
        };

        let encoded: Vec<EncodedCountyShard> = if parallel && self.shards.len() > 1 {
            self.shards
                .par_iter()
                .map(encode_one)
                .collect::<Result<_, _>>()?
        } else {
            self.shards
                .iter()
                .map(encode_one)
                .collect::<Result<_, _>>()?
        };

        let mut entries = Vec::with_capacity(self.shards.len());
        let mut shard_blobs = Vec::with_capacity(self.shards.len());
        let mut total_residents = 0_u32;

        for (shard, (blob, hash, saved_tick)) in self.shards.iter().zip(encoded) {
            let rc = shard.agents.len() as u32;
            total_residents = total_residents.saturating_add(rc);
            entries.push(ShardManifestEntry {
                shard_id: shard.shard_id,
                grid_coord: shard.grid_coord,
                saved_tick,
                resident_count: rc,
                byte_len: blob.len() as u32,
                shard_blake3: hash,
            });
            shard_blobs.push(blob);
        }

        let mut manifest = ShardedSlsave01Manifest {
            magic: SHARDED_MANIFEST_MAGIC,
            schema_version: SAVE_SCHEMA_VERSION,
            generator_version: gen_ver,
            seed,
            county_tick,
            total_residents,
            shard_count,
            entries,
            county_root_blake3: [0_u8; 32],
            merkle_root_blake3: [0_u8; 32],
        };
        manifest.county_root_blake3 = manifest.compute_root_blake3();
        manifest.merkle_root_blake3 = manifest.compute_merkle_root_blake3();

        Ok(ShardedSlsave01Bundle {
            manifest,
            shard_blobs,
        })
    }

    /// Bounded (`<= 64 MiB` per file, TOCTOU-free) load of a sharded `SLSAVE01` county directory.
    pub fn load_bundle_from_dir(dir: &Path) -> Result<Self, SaveError> {
        let manifest_bytes = read_file_bounded(&dir.join("manifest.slshrd"))?;
        let manifest: ShardedSlsave01Manifest = serde_json::from_slice(&manifest_bytes)?;
        if usize::from(manifest.shard_count) != manifest.entries.len()
            || manifest.shard_count == 0
            || manifest.shard_count > 64
        {
            return Err(SaveError::Binary(
                "invalid county shard manifest count".into(),
            ));
        }
        let mut shard_blobs = Vec::with_capacity(manifest.entries.len());
        for entry in &manifest.entries {
            let shard_path = dir.join(format!("shard_{:02}.slsave", entry.shard_id.0));
            let bytes = read_file_bounded(&shard_path)?;
            shard_blobs.push(Arc::new(bytes));
        }
        Self::from_sharded_slsave01(&ShardedSlsave01Bundle {
            manifest,
            shard_blobs,
        })
    }
}

impl crate::Sandbox {
    /// Read-only access to the attached sharded county resident store (`None` until seeded/loaded).
    pub fn county_shards(&self) -> Option<&CountyShardedAgentStore> {
        self.county_shards.as_ref()
    }

    /// Mutable access to the attached sharded county resident store (`None` until seeded/loaded).
    pub fn county_shards_mut(&mut self) -> Option<&mut CountyShardedAgentStore> {
        self.county_shards.as_mut()
    }

    /// Attach or detach a [`CountyShardedAgentStore`] directly on this sandbox.
    pub fn set_county_shards(&mut self, store: Option<CountyShardedAgentStore>) {
        self.county_shards = store;
    }

    /// Idempotently seed a default `4x4` (`16`-shard) county store with `total_residents`
    /// matched to this sandbox's `seed` and `generation_version`.
    pub fn ensure_county_shards_seeded(
        &mut self,
        total_residents: usize,
    ) -> Result<&CountyShardedAgentStore, SaveError> {
        self.ensure_county_shards_with_grid(
            total_residents,
            DEFAULT_COUNTY_SHARDS_X,
            DEFAULT_COUNTY_SHARDS_Y,
        )
    }

    /// Idempotently seed a county shard store with an explicit `(shards_x, shards_y)` grid.
    pub fn ensure_county_shards_with_grid(
        &mut self,
        total_residents: usize,
        shards_x: usize,
        shards_y: usize,
    ) -> Result<&CountyShardedAgentStore, SaveError> {
        if self.county_shards.is_none() {
            let store = CountyShardedAgentStore::new_seeded_with_shard_grid(
                self.seed(),
                self.generation_version(),
                total_residents,
                shards_x,
                shards_y,
            )?;
            self.county_shards = Some(store);
        }
        self.county_shards
            .as_ref()
            .ok_or_else(|| SaveError::Binary("county shards unavailable".into()))
    }

    /// Advance the attached sharded county store by one deterministic tick focused on `self.player`.
    pub fn step_county_shards_tick(&mut self) -> Option<CountyParallelTickStats> {
        let focus = self.player;
        self.county_shards
            .as_mut()
            .map(|store| store.step_parallel_tick(focus))
    }

    /// Atomically persist the attached sharded county store to `dir` (`manifest.slshrd` + `shard_XX.slsave`).
    pub fn save_county_shards_to_dir(&mut self, dir: &Path) -> Result<usize, SaveError> {
        let Some(store) = self.county_shards.as_mut() else {
            return Ok(0);
        };
        store.save_bundle_to_dir(dir)
    }

    /// Load and verify a sharded county store from `dir`, checking seed & generator agreement.
    pub fn load_county_shards_from_dir(&mut self, dir: &Path) -> Result<(), SaveError> {
        let store = CountyShardedAgentStore::load_bundle_from_dir(dir)?;
        if store.seed() != self.seed() || store.generator_version() != self.generation_version() {
            return Err(SaveError::Binary(
                "county shard bundle belongs to another world seed or generator version".into(),
            ));
        }
        self.county_shards = Some(store);
        Ok(())
    }
}

fn step_focus_shard_deterministic(shard: &mut CountyAgentShard, tick: u64) {
    let slot_len = shard.agents.kinematics.len();
    shard.active_slot_scratch.clear();
    for idx in 0..slot_len {
        let k = &mut shard.agents.kinematics[idx];
        if (k.flags & FLAG_ALIVE) == 0 {
            continue;
        }
        // Step position 1 m toward current goal; bounce home <-> work upon arrival.
        let dx = (k.goal_x - k.pos_x).signum();
        let dy = (k.goal_y - k.pos_y).signum();
        k.pos_x += dx;
        k.pos_y += dy;
        k.vel_x = (dx * 120) as i16;
        k.vel_y = (dy * 120) as i16;
        if dx != 0 || dy != 0 {
            k.facing = if dx.abs() >= dy.abs() {
                if dx > 0 { 1 } else { 3 }
            } else if dy > 0 {
                2
            } else {
                0
            };
        }
        if k.pos_x == k.goal_x
            && k.pos_y == k.goal_y
            && let Some(p) = shard.profiles.get(idx)
        {
            if k.goal_x == p.work_x && k.goal_y == p.work_y {
                k.goal_x = p.home_x;
                k.goal_y = p.home_y;
                shard.agents.warm[idx].jobs = shard.agents.warm[idx].jobs.saturating_add(1);
            } else {
                k.goal_x = p.work_x;
                k.goal_y = p.work_y;
                shard.agents.warm[idx].meals = shard.agents.warm[idx].meals.saturating_add(1);
            }
        }
        if ((tick as usize + idx) & 15) == 0 {
            let n = &mut shard.agents.needs[idx];
            n.hunger = n.hunger.saturating_add(1).min(95);
            n.fatigue = n.fatigue.saturating_add(1).min(95);
            shard.agents.warm[idx].hunger = n.hunger;
            shard.agents.warm[idx].fatigue = n.fatigue;
        }
        if shard.active_slot_scratch.len() < 4_096 {
            shard.active_slot_scratch.push(idx);
        }
    }
    shard
        .agents
        .rebuild_spatial_for_slots(&shard.active_slot_scratch);
    shard.dirty = true;
    shard.cached_slsave01 = None;
}

fn step_tier2_analytical_shard_deterministic(shard: &mut CountyAgentShard, tick: u64) {
    let jump = TIER2_SHARD_CADENCE_TICKS as i32;
    for (idx, k) in shard.agents.kinematics.iter_mut().enumerate() {
        if (k.flags & FLAG_ALIVE) == 0 {
            continue;
        }
        let dx = (k.goal_x - k.pos_x).clamp(-jump, jump);
        let dy = (k.goal_y - k.pos_y).clamp(-jump, jump);
        k.pos_x += dx;
        k.pos_y += dy;
        if k.pos_x == k.goal_x
            && k.pos_y == k.goal_y
            && let Some(p) = shard.profiles.get_mut(idx)
        {
            if k.goal_x == p.work_x && k.goal_y == p.work_y {
                k.goal_x = p.home_x;
                k.goal_y = p.home_y;
                shard.agents.warm[idx].jobs = shard.agents.warm[idx].jobs.saturating_add(1);
                p.savings_cents = p.savings_cents.saturating_add(1_250);
            } else {
                k.goal_x = p.work_x;
                k.goal_y = p.work_y;
                shard.agents.warm[idx].meals = shard.agents.warm[idx].meals.saturating_add(1);
            }
        }
        if ((tick as usize + idx) & 7) == 0 {
            let n = &mut shard.agents.needs[idx];
            n.hunger = (n.hunger.saturating_add(2)).min(92);
            shard.agents.warm[idx].hunger = n.hunger;
        }
    }
    shard.dirty = true;
    shard.cached_slsave01 = None;
}

fn compute_shard_live_state_blake3(shard: &CountyAgentShard) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(&shard.shard_id.0.to_le_bytes());
    h.update(&shard.grid_coord.0.to_le_bytes());
    h.update(&shard.grid_coord.1.to_le_bytes());
    h.update(&(shard.agents.len() as u32).to_le_bytes());
    let mut rec = [0_u8; PACKED_RESIDENT_RECORD_BYTES];
    for idx in 0..shard.agents.kinematics.len() {
        let k = &shard.agents.kinematics[idx];
        if (k.flags & FLAG_ALIVE) == 0 {
            continue;
        }
        let w = &shard.agents.warm[idx];
        let n = &shard.agents.needs[idx];
        let c = shard.agents.conditions[idx];
        let p = shard.profiles.get(idx).copied().unwrap_or_default();
        pack_resident_record(&mut rec, idx as u32, k, w, n, c, &p);
        h.update(&rec);
    }
    *h.finalize().as_bytes()
}

fn encode_shard_slsave01(
    shard: &CountyAgentShard,
    shard_count: u16,
    seed: u64,
    generator_version: u32,
    saved_tick: u64,
) -> Result<Vec<u8>, SaveError> {
    let total_slots = shard.agents.kinematics.len();
    if total_slots > MAX_SIM_AGENTS {
        return Err(SaveError::Binary(
            "shard agent slots exceed MAX_SIM_AGENTS".into(),
        ));
    }
    let meta = ShardGlobalHeaderMeta {
        shard_id: shard.shard_id.0,
        shard_count,
        grid_coord: shard.grid_coord,
        sector_center: (shard.sector_center.x, shard.sector_center.y),
        seed,
        generator_version,
        saved_tick,
        active_residents: shard.agents.len() as u32,
        total_slots: total_slots as u32,
    };
    let global_raw = serde_json::to_vec(&meta)?;
    let global_hash = *blake3::hash(&global_raw).as_bytes();
    let global_compressed = deflate_fast(&global_raw)?;

    // Partition alive residents into deterministic sorted `16x16` spatial chunk blocks
    // with zero BTreeMap/per-block Vec heap churn (matching `save_binary.rs`).
    let mut agent_entries: Vec<(i32, i32, u32)> = Vec::with_capacity(shard.agents.len());
    for (idx, k) in shard.agents.kinematics.iter().enumerate() {
        if (k.flags & FLAG_ALIVE) == 0 {
            continue;
        }
        let bx = k.pos_x.div_euclid(SAVE_BLOCK_SIZE);
        let by = k.pos_y.div_euclid(SAVE_BLOCK_SIZE);
        agent_entries.push((bx, by, idx as u32));
    }
    agent_entries.sort_unstable_by_key(|&(bx, by, _)| (bx, by));

    let mut block_spans: Vec<((i32, i32), usize, usize)> = Vec::new();
    let mut cursor = 0_usize;
    while cursor < agent_entries.len() {
        let (bx, by, _) = agent_entries[cursor];
        let start = cursor;
        cursor += 1;
        while cursor < agent_entries.len()
            && agent_entries[cursor].0 == bx
            && agent_entries[cursor].1 == by
        {
            cursor += 1;
        }
        block_spans.push(((bx, by), start, cursor));
    }
    if block_spans.len() > MAX_BINARY_CHUNKS {
        return Err(SaveError::Binary("shard chunk count exceeds cap".into()));
    }

    let scratch = || {
        (
            None::<Compress>,
            Vec::with_capacity(2048),
            Vec::with_capacity(2048),
        )
    };
    let encode_batch =
        |(comp_opt, raw_buf, comp_buf): &mut (Option<Compress>, Vec<u8>, Vec<u8>),
         span_chunk: &[((i32, i32), usize, usize)]|
         -> Result<Vec<u8>, SaveError> {
            let mut batch = Vec::with_capacity(span_chunk.len() * 256);
            let mut rec = [0_u8; PACKED_RESIDENT_RECORD_BYTES];
            for &((bx, by), start, end) in span_chunk {
                let count = end - start;
                let uncompressed_len = count * PACKED_RESIDENT_RECORD_BYTES;
                if uncompressed_len > MAX_BLOCK_UNCOMPRESSED_BYTES {
                    return Err(SaveError::Binary(
                        "shard 16x16 block exceeds MAX_BLOCK_UNCOMPRESSED_BYTES".into(),
                    ));
                }
                raw_buf.clear();
                raw_buf.reserve(uncompressed_len);
                for &(_, _, slot) in &agent_entries[start..end] {
                    let i = slot as usize;
                    let k = &shard.agents.kinematics[i];
                    let w = &shard.agents.warm[i];
                    let n = &shard.agents.needs[i];
                    let c = shard.agents.conditions[i];
                    let p = shard.profiles.get(i).copied().unwrap_or_default();
                    pack_resident_record(&mut rec, slot, k, w, n, c, &p);
                    raw_buf.extend_from_slice(&rec);
                }
                let chunk_blake3 = *blake3::hash(raw_buf).as_bytes();
                compress_deflate_into(comp_opt, raw_buf, comp_buf)?;
                batch.extend_from_slice(&bx.to_le_bytes());
                batch.extend_from_slice(&by.to_le_bytes());
                batch.extend_from_slice(&(count as u32).to_le_bytes());
                batch.extend_from_slice(&(uncompressed_len as u32).to_le_bytes());
                batch.extend_from_slice(&(comp_buf.len() as u32).to_le_bytes());
                batch.extend_from_slice(&chunk_blake3);
                batch.extend_from_slice(comp_buf);
            }
            Ok(batch)
        };

    let batch_bufs: Vec<Vec<u8>> = if block_spans.len() > 256 {
        block_spans
            .par_chunks(256)
            .map_init(scratch, encode_batch)
            .collect::<Result<_, _>>()?
    } else {
        let mut buffers = scratch();
        block_spans
            .chunks(256)
            .map(|chunk| encode_batch(&mut buffers, chunk))
            .collect::<Result<_, _>>()?
    };

    let blocks_bytes: usize = batch_bufs.iter().map(Vec::len).sum();
    let est_size = 80 + global_compressed.len() + blocks_bytes + 32;
    if est_size > MAX_BINARY_SAVE_BYTES {
        return Err(SaveError::Binary(
            "shard SLSAVE01 binary save exceeds 64 MiB load limit".into(),
        ));
    }

    let mut out = Vec::with_capacity(est_size);
    out.extend_from_slice(&BINARY_SAVE_MAGIC);
    out.extend_from_slice(&BINARY_FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&SAVE_SCHEMA_VERSION.to_le_bytes());
    out.extend_from_slice(&generator_version.to_le_bytes());
    out.extend_from_slice(&seed.to_le_bytes());
    out.extend_from_slice(&saved_tick.to_le_bytes());
    out.extend_from_slice(&(global_raw.len() as u32).to_le_bytes());
    out.extend_from_slice(&(global_compressed.len() as u32).to_le_bytes());
    out.extend_from_slice(&global_hash);
    out.extend_from_slice(&(block_spans.len() as u32).to_le_bytes());
    out.extend_from_slice(&global_compressed);

    for batch in &batch_bufs {
        out.extend_from_slice(batch);
    }

    let outer_hash = blake3::hash(&out);
    out.extend_from_slice(outer_hash.as_bytes());
    Ok(out)
}

fn decode_shard_slsave01(
    blob: &Arc<Vec<u8>>,
    entry: &ShardManifestEntry,
    manifest: &ShardedSlsave01Manifest,
) -> Result<(CountyAgentShard, Vec<u64>), SaveError> {
    let bytes = blob.as_slice();
    if bytes.len() < 80 + 32 || bytes.len() > MAX_BINARY_SAVE_BYTES {
        return Err(SaveError::Binary(
            "invalid, truncated, or oversized (>64 MiB) shard SLSAVE01 size".into(),
        ));
    }
    let (payload, trailing_hash) = bytes.split_at(bytes.len() - 32);
    if blake3::hash(payload).as_bytes() != trailing_hash {
        return Err(SaveError::CorruptChecksum);
    }
    if trailing_hash != entry.shard_blake3 {
        return Err(SaveError::CorruptChecksum);
    }

    let mut cur = ByteCursor::new(payload);
    if cur.take(8)? != BINARY_SAVE_MAGIC {
        return Err(SaveError::Binary(
            "invalid SLSAVE01 magic in county shard".into(),
        ));
    }
    let format_ver = cur.read_u32()?;
    if format_ver != BINARY_FORMAT_VERSION {
        return Err(SaveError::UnsupportedSchema(format_ver));
    }
    let schema_ver = cur.read_u32()?;
    if schema_ver != SAVE_SCHEMA_VERSION {
        return Err(SaveError::UnsupportedSchema(schema_ver));
    }
    let gen_ver = cur.read_u32()?;
    let seed = cur.read_u64()?;
    let saved_tick = cur.read_u64()?;
    let global_uncomp_len = cur.read_u32()? as usize;
    let global_comp_len = cur.read_u32()? as usize;
    let global_hash = cur.read_hash()?;
    let block_count = cur.read_u32()? as usize;

    if block_count > MAX_BINARY_CHUNKS || global_uncomp_len > MAX_BLOCK_UNCOMPRESSED_BYTES {
        return Err(SaveError::Binary(
            "shard header length exceeds safety cap".into(),
        ));
    }
    if seed != manifest.seed
        || gen_ver != manifest.generator_version
        || saved_tick != entry.saved_tick
    {
        return Err(SaveError::Binary(
            "shard SLSAVE01 header disagrees with county manifest".into(),
        ));
    }

    let global_comp = cur.take(global_comp_len)?;
    let global_raw = inflate_exact(global_comp, global_uncomp_len)?;
    if *blake3::hash(&global_raw).as_bytes() != global_hash {
        return Err(SaveError::CorruptChecksum);
    }
    let meta: ShardGlobalHeaderMeta = serde_json::from_slice(&global_raw)?;
    if meta.shard_id != entry.shard_id.0
        || meta.shard_count != manifest.shard_count
        || meta.grid_coord != entry.grid_coord
        || meta.seed != seed
        || meta.generator_version != gen_ver
        || meta.saved_tick != saved_tick
        || meta.active_residents != entry.resident_count
    {
        return Err(SaveError::Binary(
            "shard SLSAVE01 header and authenticated global metadata disagree".into(),
        ));
    }
    let total_slots = meta.total_slots as usize;
    if total_slots > MAX_SIM_AGENTS || (meta.active_residents as usize) > total_slots {
        return Err(SaveError::Binary(
            "shard agent slots exceed MAX_SIM_AGENTS".into(),
        ));
    }

    let mut shard = CountyAgentShard::with_capacity(
        entry.shard_id,
        meta.grid_coord,
        Point::new(meta.sector_center.0, meta.sector_center.1),
        total_slots,
    );
    shard.agents.reserve_dead_slots(total_slots);
    shard
        .profiles
        .resize(total_slots, CompactShardResidentProfile::default());

    let mut prev_block: Option<(i32, i32)> = None;
    let mut decoded_residents = 0_u32;
    let mut stable_ids = Vec::with_capacity(meta.active_residents as usize);
    let mut local_stable_seen =
        FxHashSet::with_capacity_and_hasher(meta.active_residents as usize, Default::default());

    for _ in 0..block_count {
        let bx = cur.read_i32()?;
        let by = cur.read_i32()?;
        let coord = (bx, by);
        if prev_block.is_some_and(|prev| coord <= prev) {
            return Err(SaveError::Binary(
                "duplicate or unsorted 16x16 block coordinate in shard SLSAVE01".into(),
            ));
        }
        prev_block = Some(coord);

        let agent_count = cur.read_u32()? as usize;
        let uncomp_len = cur.read_u32()? as usize;
        let comp_len = cur.read_u32()? as usize;
        let chunk_blake3 = cur.read_hash()?;
        if uncomp_len > MAX_BLOCK_UNCOMPRESSED_BYTES
            || agent_count > MAX_SIM_AGENTS
            || uncomp_len != agent_count.saturating_mul(PACKED_RESIDENT_RECORD_BYTES)
        {
            return Err(SaveError::Binary(
                "invalid or oversized 16x16 block record size in shard SLSAVE01".into(),
            ));
        }
        let comp_slice = cur.take(comp_len)?;
        let raw_block = inflate_exact(comp_slice, uncomp_len)?;
        if *blake3::hash(&raw_block).as_bytes() != chunk_blake3 {
            return Err(SaveError::CorruptChecksum);
        }

        for rec_bytes in raw_block.chunks_exact(PACKED_RESIDENT_RECORD_BYTES) {
            let (slot, k, w, n, c, prof) = unpack_resident_record(rec_bytes)?;
            if (slot as usize) >= total_slots {
                return Err(SaveError::Binary(
                    "resident slot out of shard bounds".into(),
                ));
            }
            if k.pos_x.div_euclid(SAVE_BLOCK_SIZE) != bx
                || k.pos_y.div_euclid(SAVE_BLOCK_SIZE) != by
            {
                return Err(SaveError::Binary(
                    "resident position disagrees with owning 16x16 SLSAVE01 block".into(),
                ));
            }
            if w.stable_id != 0 {
                if !local_stable_seen.insert(w.stable_id) {
                    return Err(SaveError::Binary(
                        "duplicate resident stable_id inside shard SLSAVE01".into(),
                    ));
                }
                stable_ids.push(w.stable_id);
            }
            shard
                .agents
                .spawn_at_slot(slot, k, w, n, c)
                .map_err(|e| SaveError::Binary(e.to_string()))?;
            shard.profiles[slot as usize] = prof;
            decoded_residents = decoded_residents.saturating_add(1);
        }
    }

    if !cur.is_at_end() {
        return Err(SaveError::Binary(
            "trailing unauthenticated bytes in shard SLSAVE01 payload".into(),
        ));
    }
    if decoded_residents != meta.active_residents {
        return Err(SaveError::Binary(
            "decoded shard resident count disagrees with shard header".into(),
        ));
    }

    let mut hash = [0_u8; 32];
    hash.copy_from_slice(trailing_hash);
    shard.dirty = false;
    shard.last_saved_tick = saved_tick;
    shard.cached_blake3 = hash;
    shard.cached_slsave01 = Some(Arc::clone(blob));

    Ok((shard, stable_ids))
}

fn pack_resident_record(
    out: &mut [u8; PACKED_RESIDENT_RECORD_BYTES],
    slot: u32,
    k: &AgentKinematic,
    w: &AgentWarm,
    n: &NeedsPacked,
    c: ConditionFlags,
    p: &CompactShardResidentProfile,
) {
    out[0..4].copy_from_slice(&slot.to_le_bytes());
    out[4..8].copy_from_slice(&k.pos_x.to_le_bytes());
    out[8..12].copy_from_slice(&k.pos_y.to_le_bytes());
    out[12..14].copy_from_slice(&k.sub_x.to_le_bytes());
    out[14..16].copy_from_slice(&k.sub_y.to_le_bytes());
    out[16..18].copy_from_slice(&k.vel_x.to_le_bytes());
    out[18..20].copy_from_slice(&k.vel_y.to_le_bytes());
    out[20..24].copy_from_slice(&k.goal_x.to_le_bytes());
    out[24..28].copy_from_slice(&k.goal_y.to_le_bytes());
    out[28] = k.level as u8;
    out[29] = k.facing;
    out[30] = k.tier;
    out[31] = k.activity;
    out[32] = k.blocked_ticks;
    out[33] = k.hold;
    out[34..36].copy_from_slice(&k.flags.to_le_bytes());

    out[36..44].copy_from_slice(&w.stable_id.to_le_bytes());
    out[44] = w.hunger;
    out[45] = w.fatigue;
    out[46] = w.temperament;
    out[47] = w.age_years;
    out[48..50].copy_from_slice(&w.carrying.to_le_bytes());
    out[50..52].copy_from_slice(&w.flags.to_le_bytes());
    out[52..56].copy_from_slice(&w.meals.to_le_bytes());
    out[56..60].copy_from_slice(&w.jobs.to_le_bytes());

    out[60] = n.hunger;
    out[61] = n.thirst;
    out[62] = n.fatigue;
    out[63] = n.warmth;
    out[64] = n.hygiene;
    out[65] = n.health;
    out[66] = n.stress;
    out[67] = n.morale;
    out[68..70].copy_from_slice(&c.0.to_le_bytes());

    out[70..78].copy_from_slice(&p.dna_seed.to_le_bytes());
    out[78..82].copy_from_slice(&p.home_x.to_le_bytes());
    out[82..86].copy_from_slice(&p.home_y.to_le_bytes());
    out[86..90].copy_from_slice(&p.work_x.to_le_bytes());
    out[90..94].copy_from_slice(&p.work_y.to_le_bytes());
    out[94..98].copy_from_slice(&p.savings_cents.to_le_bytes());
    out[98..100].copy_from_slice(&p.conatus_q15.to_le_bytes());
    out[100..102].copy_from_slice(&p.sleep_debt_q8.to_le_bytes());
}

#[allow(clippy::type_complexity)]
fn unpack_resident_record(
    b: &[u8],
) -> Result<
    (
        u32,
        AgentKinematic,
        AgentWarm,
        NeedsPacked,
        ConditionFlags,
        CompactShardResidentProfile,
    ),
    SaveError,
> {
    if b.len() != PACKED_RESIDENT_RECORD_BYTES {
        return Err(SaveError::Binary("truncated resident binary record".into()));
    }
    let u16_at = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
    let i16_at = |o: usize| i16::from_le_bytes([b[o], b[o + 1]]);
    let u32_at = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let i32_at = |o: usize| i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let u64_at = |o: usize| {
        u64::from_le_bytes([
            b[o],
            b[o + 1],
            b[o + 2],
            b[o + 3],
            b[o + 4],
            b[o + 5],
            b[o + 6],
            b[o + 7],
        ])
    };

    let slot = u32_at(0);
    let k = AgentKinematic {
        pos_x: i32_at(4),
        pos_y: i32_at(8),
        sub_x: i16_at(12),
        sub_y: i16_at(14),
        vel_x: i16_at(16),
        vel_y: i16_at(18),
        goal_x: i32_at(20),
        goal_y: i32_at(24),
        level: b[28] as i8,
        facing: b[29],
        tier: b[30],
        activity: b[31],
        blocked_ticks: b[32],
        hold: b[33],
        flags: u16_at(34) | FLAG_ALIVE,
    };
    let w = AgentWarm {
        stable_id: u64_at(36),
        hunger: b[44],
        fatigue: b[45],
        temperament: b[46],
        age_years: b[47],
        carrying: u16_at(48),
        flags: u16_at(50),
        meals: u32_at(52),
        jobs: u32_at(56),
    };
    let n = NeedsPacked {
        hunger: b[60],
        thirst: b[61],
        fatigue: b[62],
        warmth: b[63],
        hygiene: b[64],
        health: b[65],
        stress: b[66],
        morale: b[67],
    };
    let c = ConditionFlags(u16_at(68));
    let prof = CompactShardResidentProfile {
        dna_seed: u64_at(70),
        home_x: i32_at(78),
        home_y: i32_at(82),
        work_x: i32_at(86),
        work_y: i32_at(90),
        savings_cents: i32_at(94),
        conatus_q15: u16_at(98),
        sleep_debt_q8: u16_at(100),
    };
    Ok((slot, k, w, n, c, prof))
}

fn compress_deflate_into(
    comp_opt: &mut Option<Compress>,
    raw: &[u8],
    out: &mut Vec<u8>,
) -> Result<(), SaveError> {
    out.clear();
    // Small sparse chunk blocks (< 512 B) pay more CPU zeroing miniz_oxide's 64 KiB LZ77
    // dictionary than the ~90 B saved. Emit a standard RFC-1951 stored deflate block directly
    // (100% compliant RFC-1951 stream decoded natively by `DeflateDecoder`).
    if raw.len() < 512 {
        let len = raw.len() as u16;
        out.push(0x01); // BFINAL=1, BTYPE=00 (stored)
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(raw);
        return Ok(());
    }
    let comp = comp_opt.get_or_insert_with(|| Compress::new(Compression::fast(), false));
    comp.reset();
    out.reserve(raw.len() + 64);
    loop {
        let consumed = comp.total_in() as usize;
        if out.len() == out.capacity() {
            out.reserve(raw.len().saturating_sub(consumed).max(64) + 64);
        }
        let status = comp
            .compress_vec(&raw[consumed..], out, FlushCompress::Finish)
            .map_err(|e| SaveError::Binary(format!("deflate encode error: {e}")))?;
        match status {
            Status::StreamEnd => return Ok(()),
            Status::Ok | Status::BufError => {
                if consumed == raw.len() && out.len() == out.capacity() {
                    out.reserve(64);
                }
            }
        }
    }
}

fn deflate_fast(raw: &[u8]) -> Result<Vec<u8>, SaveError> {
    let mut enc = DeflateEncoder::new(Vec::with_capacity(raw.len() / 2 + 32), Compression::fast());
    enc.write_all(raw)
        .map_err(|e| SaveError::Binary(format!("deflate encode error: {e}")))?;
    enc.finish()
        .map_err(|e| SaveError::Binary(format!("deflate finish error: {e}")))
}

fn inflate_exact(compressed: &[u8], expected_len: usize) -> Result<Vec<u8>, SaveError> {
    if expected_len > MAX_BLOCK_UNCOMPRESSED_BYTES {
        return Err(SaveError::Binary(
            "deflate uncompressed size exceeds MAX_BLOCK_UNCOMPRESSED_BYTES".into(),
        ));
    }
    let decoder = DeflateDecoder::new(compressed);
    let mut limited = decoder.take(expected_len as u64 + 1);
    let mut out = Vec::with_capacity(expected_len.min(1024 * 1024));
    limited
        .read_to_end(&mut out)
        .map_err(|e| SaveError::Binary(format!("deflate decode error: {e}")))?;
    if out.len() != expected_len {
        return Err(SaveError::Binary(
            "deflate uncompressed length mismatch".into(),
        ));
    }
    Ok(out)
}

struct ByteCursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> ByteCursor<'a> {
    const fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    const fn is_at_end(&self) -> bool {
        self.pos == self.buf.len()
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], SaveError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| SaveError::Binary("cursor length overflow".into()))?;
        if end > self.buf.len() {
            return Err(SaveError::Binary("unexpected EOF in SLSAVE01 shard".into()));
        }
        let s = &self.buf[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn read_u32(&mut self) -> Result<u32, SaveError> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn read_i32(&mut self) -> Result<i32, SaveError> {
        let s = self.take(4)?;
        Ok(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn read_u64(&mut self) -> Result<u64, SaveError> {
        let s = self.take(8)?;
        Ok(u64::from_le_bytes([
            s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
        ]))
    }

    fn read_hash(&mut self) -> Result<[u8; 32], SaveError> {
        let s = self.take(32)?;
        let mut h = [0_u8; 32];
        h.copy_from_slice(s);
        Ok(h)
    }
}

fn atomic_write_bounded(path: &Path, bytes: &[u8]) -> Result<(), SaveError> {
    if bytes.len() > MAX_BINARY_SAVE_BYTES {
        return Err(SaveError::Binary(
            "refusing to write shard > MAX_BINARY_SAVE_BYTES (64 MiB)".into(),
        ));
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| SaveError::Io(e.to_string()))?;

    let seq = SHARD_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("shard.slsave");
    let tmp = parent.join(format!(".{name}.tmp.{pid}.{seq}"));
    {
        let file = File::create(&tmp).map_err(|e| SaveError::Io(e.to_string()))?;
        let mut writer = BufWriter::new(file);
        if let Err(e) = writer.write_all(bytes) {
            let _ = fs::remove_file(&tmp);
            return Err(SaveError::Io(e.to_string()));
        }
        let inner = match writer.into_inner() {
            Ok(f) => f,
            Err(e) => {
                let msg = e.error().to_string();
                let _ = fs::remove_file(&tmp);
                return Err(SaveError::Io(msg));
            }
        };
        if let Err(e) = inner.sync_all() {
            let _ = fs::remove_file(&tmp);
            return Err(SaveError::Io(e.to_string()));
        }
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(SaveError::Io(e.to_string()));
    }
    Ok(())
}

fn read_file_bounded(path: &Path) -> Result<Vec<u8>, SaveError> {
    let file = File::open(path).map_err(|e| SaveError::Io(e.to_string()))?;
    let mut limited = file.take(MAX_BINARY_SAVE_BYTES as u64 + 1);
    let mut bytes = Vec::new();
    limited
        .read_to_end(&mut bytes)
        .map_err(|e| SaveError::Io(e.to_string()))?;
    if bytes.len() > MAX_BINARY_SAVE_BYTES {
        return Err(SaveError::Binary(
            "shard binary file exceeds MAX_BINARY_SAVE_BYTES (64 MiB)".into(),
        ));
    }
    Ok(bytes)
}

#[inline]
const fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn encode_base64(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut chunks = input.chunks_exact(3);
    for c in &mut chunks {
        let n = (u32::from(c[0]) << 16) | (u32::from(c[1]) << 8) | u32::from(c[2]);
        out.push(B64_TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64_TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(B64_TABLE[((n >> 6) & 0x3F) as usize] as char);
        out.push(B64_TABLE[(n & 0x3F) as usize] as char);
    }
    let rem = chunks.remainder();
    match rem.len() {
        1 => {
            let n = u32::from(rem[0]) << 16;
            out.push(B64_TABLE[((n >> 18) & 0x3F) as usize] as char);
            out.push(B64_TABLE[((n >> 12) & 0x3F) as usize] as char);
            out.push('=');
            out.push('=');
        }
        2 => {
            let n = (u32::from(rem[0]) << 16) | (u32::from(rem[1]) << 8);
            out.push(B64_TABLE[((n >> 18) & 0x3F) as usize] as char);
            out.push(B64_TABLE[((n >> 12) & 0x3F) as usize] as char);
            out.push(B64_TABLE[((n >> 6) & 0x3F) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}

const fn decode_b64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn decode_base64(input: &str) -> Result<Vec<u8>, SaveError> {
    let bytes = input.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return Err(SaveError::Binary("invalid base64 shard length".into()));
    }
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    let total_quads = bytes.len() / 4;
    for (qi, q) in bytes.chunks_exact(4).enumerate() {
        let is_last = qi + 1 == total_quads;
        let v0 = decode_b64_val(q[0])
            .ok_or_else(|| SaveError::Binary("invalid base64 shard byte".into()))?;
        let v1 = decode_b64_val(q[1])
            .ok_or_else(|| SaveError::Binary("invalid base64 shard byte".into()))?;
        if q[2] == b'=' && q[3] == b'=' && is_last {
            let n = (u32::from(v0) << 18) | (u32::from(v1) << 12);
            out.push((n >> 16) as u8);
        } else if q[3] == b'=' && is_last {
            let v2 = decode_b64_val(q[2])
                .ok_or_else(|| SaveError::Binary("invalid base64 shard byte".into()))?;
            let n = (u32::from(v0) << 18) | (u32::from(v1) << 12) | (u32::from(v2) << 6);
            out.push((n >> 16) as u8);
            out.push(((n >> 8) & 0xFF) as u8);
        } else {
            let v2 = decode_b64_val(q[2])
                .ok_or_else(|| SaveError::Binary("invalid base64 shard byte".into()))?;
            let v3 = decode_b64_val(q[3])
                .ok_or_else(|| SaveError::Binary("invalid base64 shard byte".into()))?;
            let n = (u32::from(v0) << 18)
                | (u32::from(v1) << 12)
                | (u32::from(v2) << 6)
                | u32::from(v3);
            out.push((n >> 16) as u8);
            out.push(((n >> 8) & 0xFF) as u8);
            out.push((n & 0xFF) as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn p7_merkle_sharded_102k_migration_continuity_and_slshrd01_bit_identity() {
        let mut county =
            CountyShardedAgentStore::new_seeded_county(42, 300, DEFAULT_SOAK_RESIDENTS)
                .expect("seed 102,400-resident 16-shard county");
        assert_eq!(county.shard_count(), DEFAULT_COUNTY_SHARD_COUNT);
        assert_eq!(county.total_active_residents(), DEFAULT_SOAK_RESIDENTS);

        let initial_funds = county.total_county_savings_cents();
        assert!(initial_funds > 0);

        let (pre_bundle, _, _) = county
            .serialize_dirty_shards_slsave01()
            .expect("initial SLSHRD01 bundle");
        let pre_merkle =
            verify_sharded_merkle_integrity(&pre_bundle).expect("initial Merkle integrity passes");
        assert_eq!(pre_merkle.shard_count, DEFAULT_COUNTY_SHARD_COUNT as u16);
        assert_eq!(pre_merkle.total_residents, DEFAULT_SOAK_RESIDENTS as u32);
        assert_ne!(pre_merkle.merkle_root_blake3, [0_u8; 32]);
        assert_eq!(
            pre_merkle.merkle_root_blake3,
            pre_bundle.manifest.merkle_root_blake3
        );

        // Immediate round-trip of resident 0 across shard 0 -> 5 -> 0 verifies exact AgentId
        // slot recovery when the vacated slot has not been claimed by another arrival.
        let rt_from = CountyShardId(0);
        let rt_to = CountyShardId(5);
        let rt_slot = AgentId(7);
        let rt_dst_center = county.shard(rt_to).expect("shard 5 exists").sector_center;
        let rt_out = county
            .migrate_agent_id_between_shards(rt_from, rt_slot, rt_to, rt_dst_center)
            .expect("round-trip outbound migration");
        assert_eq!(rt_out.from_agent_id, rt_slot);
        let rt_back = county
            .migrate_resident_between_shards(rt_out.stable_id, rt_to, rt_from, rt_out.old_pos)
            .expect("round-trip return migration");
        assert_eq!(rt_back.stable_id, rt_out.stable_id);
        assert_eq!(rt_back.to_agent_id, rt_slot);
        assert_eq!(rt_back.savings_cents, rt_out.savings_cents);

        // Migrate 32 residents across distinct shard pairs, preserving exact stable_id, funds,
        // needs, and county population totals across all 102,400 residents.
        let mut receipts = Vec::new();
        for idx in 0..32_usize {
            let from_shard = CountyShardId((idx % DEFAULT_COUNTY_SHARD_COUNT) as u16);
            let to_shard = CountyShardId(((idx + 5) % DEFAULT_COUNTY_SHARD_COUNT) as u16);
            let dst_center = county
                .shard(to_shard)
                .expect("destination shard exists")
                .sector_center;
            let src_shard = county.shard(from_shard).expect("source shard exists");
            let resident_slot = AgentId((idx + 10) as u32);
            let stable_id = src_shard
                .agents
                .get_warm(resident_slot)
                .expect("resident warm alive")
                .stable_id;
            let expected_funds = src_shard.profiles[resident_slot.0 as usize].savings_cents;
            let expected_needs = src_shard.agents.needs_of(resident_slot);

            let receipt = county
                .migrate_agent_id_between_shards(from_shard, resident_slot, to_shard, dst_center)
                .expect("cross-shard resident migration");
            assert_eq!(receipt.stable_id, stable_id);
            assert_eq!(receipt.from_shard, from_shard);
            assert_eq!(receipt.to_shard, to_shard);
            assert_eq!(receipt.from_agent_id, resident_slot);
            assert_eq!(receipt.savings_cents, expected_funds);
            assert_eq!(receipt.new_pos, dst_center);

            let (found_shard, found_aid) = county
                .find_resident_by_stable_id(stable_id)
                .expect("migrated resident discoverable");
            assert_eq!(found_shard, to_shard);
            assert_eq!(found_aid, receipt.to_agent_id);
            let dst_ref = county.shard(to_shard).expect("destination shard");
            assert_eq!(
                dst_ref.profiles[found_aid.0 as usize].savings_cents,
                expected_funds
            );
            assert_eq!(dst_ref.agents.needs_of(found_aid), expected_needs);
            receipts.push(receipt);
        }

        // Exact conservation across all 102,400 residents.
        assert_eq!(county.total_active_residents(), DEFAULT_SOAK_RESIDENTS);
        assert_eq!(county.total_county_savings_cents(), initial_funds);

        // SLSHRD01 round-trip bit-identity & Merkle root verification after migrations.
        let expected_state_digest = county.state_blake3_digest();
        let (post_bundle, _, _) = county
            .serialize_dirty_shards_slsave01()
            .expect("post-migration SLSHRD01 serialize");
        let post_merkle = verify_sharded_merkle_integrity(&post_bundle)
            .expect("post-migration Merkle integrity passes");
        assert_ne!(
            post_merkle.merkle_root_blake3, pre_merkle.merkle_root_blake3,
            "migrations must deterministically advance the global Merkle root"
        );

        let restored = CountyShardedAgentStore::from_sharded_slsave01(&post_bundle)
            .expect("reload migrated 102,400-resident county from SLSHRD01");
        assert_eq!(restored.total_active_residents(), DEFAULT_SOAK_RESIDENTS);
        assert_eq!(restored.total_county_savings_cents(), initial_funds);
        assert_eq!(restored.state_blake3_digest(), expected_state_digest);

        // Every migrated resident retains its exact shard, AgentId, and funds after round-trip.
        for r in &receipts {
            let (sh, aid) = restored
                .find_resident_by_stable_id(r.stable_id)
                .expect("restored resident present");
            assert_eq!(sh, r.to_shard);
            assert_eq!(aid, r.to_agent_id);
            let prof = restored.shard(sh).expect("shard present").profiles[aid.0 as usize];
            assert_eq!(prof.savings_cents, r.savings_cents);
        }

        // Re-serializing the restored county yields bit-identical Merkle root and shard blobs!
        let re_bundle = restored
            .to_sharded_slsave01_readonly(true)
            .expect("re-serialize restored county");
        assert_eq!(
            re_bundle.manifest.merkle_root_blake3,
            post_bundle.manifest.merkle_root_blake3
        );
        assert_eq!(
            re_bundle.manifest.county_root_blake3,
            post_bundle.manifest.county_root_blake3
        );
        for (a, b) in post_bundle
            .shard_blobs
            .iter()
            .zip(re_bundle.shard_blobs.iter())
        {
            assert_eq!(a.as_slice(), b.as_slice());
        }
    }

    #[test]
    fn p7_merkle_verification_rejects_tampered_shard_and_manifest_roots() {
        let mut county = CountyShardedAgentStore::new_seeded_with_shard_grid(77, 300, 64, 2, 2)
            .expect("seed 4-shard test county");
        let (bundle, _, _) = county
            .serialize_dirty_shards_slsave01()
            .expect("serialize bundle");
        assert!(verify_sharded_merkle_integrity(&bundle).is_ok());

        // 1. Flip a byte inside shard 1 blob -> rejected by Merkle verifier.
        let mut bad_blob = bundle.clone();
        let mut tampered = (*bad_blob.shard_blobs[1]).clone();
        tampered[40] ^= 0xFF;
        bad_blob.shard_blobs[1] = Arc::new(tampered);
        assert!(matches!(
            verify_sharded_merkle_integrity(&bad_blob),
            Err(SaveError::CorruptChecksum)
        ));

        // 2. Flip a bit in merkle_root_blake3 -> rejected by both Merkle verifier & cold load.
        let mut bad_merkle = bundle.clone();
        bad_merkle.manifest.merkle_root_blake3[0] ^= 0x01;
        assert!(matches!(
            verify_sharded_merkle_integrity(&bad_merkle),
            Err(SaveError::CorruptChecksum)
        ));
        assert!(matches!(
            CountyShardedAgentStore::from_sharded_slsave01(&bad_merkle),
            Err(SaveError::CorruptChecksum)
        ));

        // 3. Border-crossing auto-migration preserves exact population & funds.
        let target_center = county
            .shard(CountyShardId(3))
            .expect("shard 3")
            .sector_center;
        let funds_before = county.total_county_savings_cents();
        county.shards[0].agents.kinematics[0].pos_x = target_center.x;
        county.shards[0].agents.kinematics[0].pos_y = target_center.y;
        let moved = county
            .migrate_border_crossing_residents()
            .expect("auto border handoff");
        assert_eq!(moved.len(), 1);
        assert_eq!(moved[0].from_shard, CountyShardId(0));
        assert_eq!(moved[0].to_shard, CountyShardId(3));
        assert_eq!(county.total_active_residents(), 64);
        assert_eq!(county.total_county_savings_cents(), funds_before);
    }
}
