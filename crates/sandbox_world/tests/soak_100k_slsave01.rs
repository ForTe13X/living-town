//! `Q-014` Deterministic `100,000+` Resident `AgentStore` Shard Soak (`SLSAVE01`)
//! release integration verification (`v51` Option 3b).
//!
//! Run via:
//! `cargo test --release -p sandbox_world --test soak_100k_slsave01 -- --nocapture`

#![forbid(unsafe_code)]

use std::sync::Arc;
use std::time::Instant;

use sandbox_world::{
    BINARY_SAVE_MAGIC, CountyShardId, CountyShardedAgentStore, DEFAULT_COUNTY_SHARD_COUNT,
    DEFAULT_SOAK_RESIDENTS, MAX_BINARY_SAVE_BYTES, MAX_COHORT_BYTES_PER_RESIDENT, SaveError,
    coupled_life_cohort::CompactLifeAgent, tiers::Crowd4000FastPath,
};
use worldgen::{PCG_V2_REGION_GENERATOR_VERSION, Point};

fn repair_shard_and_manifest_hashes(
    bundle: &mut sandbox_world::ShardedSlsave01Bundle,
    shard_idx: usize,
    mutated_bytes: Vec<u8>,
) {
    let mut fixed = mutated_bytes;
    let len = fixed.len();
    let (payload, checksum) = fixed.split_at_mut(len - 32);
    let new_hash = *blake3::hash(payload).as_bytes();
    checksum.copy_from_slice(&new_hash);

    bundle.shard_blobs[shard_idx] = Arc::new(fixed);
    bundle.manifest.entries[shard_idx].byte_len = len as u32;
    bundle.manifest.entries[shard_idx].shard_blake3 = new_hash;
    bundle.manifest.county_root_blake3 = bundle.manifest.compute_root_blake3();
}

#[test]
fn q014_soak_102400_residents_sharded_slsave01_latency_density_determinism_and_tamper_guards() {
    // 1. Construct >= 102,400 deterministic county residents across 16 county shards.
    let mut county = CountyShardedAgentStore::new_seeded_county(
        42,
        PCG_V2_REGION_GENERATOR_VERSION,
        DEFAULT_SOAK_RESIDENTS,
    )
    .expect("102,400-resident county sharded AgentStore");

    assert_eq!(county.shard_count(), DEFAULT_COUNTY_SHARD_COUNT);
    assert_eq!(county.total_active_residents(), DEFAULT_SOAK_RESIDENTS);
    assert!(county.total_active_residents() >= 102_400);

    // 2. Verify cohort resident state memory density <= 304 B/resident (both live sharded SoA
    // footprint AND zero-heap CompactLifeAgent POD struct).
    let pod_bytes = std::mem::size_of::<CompactLifeAgent>();
    let bytes_per_resident = county.bytes_per_resident();
    assert!(
        pod_bytes <= MAX_COHORT_BYTES_PER_RESIDENT,
        "CompactLifeAgent POD {pod_bytes} B > {MAX_COHORT_BYTES_PER_RESIDENT} B"
    );
    assert!(
        bytes_per_resident <= MAX_COHORT_BYTES_PER_RESIDENT as f64,
        "sharded AgentStore density {bytes_per_resident:.2} B/resident > {MAX_COHORT_BYTES_PER_RESIDENT} B"
    );

    // Focus point inside shard (0, 0) downtown sector.
    let focus = county
        .shards()
        .iter()
        .find(|s| s.grid_coord == (0, 0))
        .map_or(Point::new(8_192, 8_192), |s| s.sector_center);

    // 3. Verify Tier-0 4,000-agent crowd physics step <= 0.15 ms/frame with 0 B heap churn
    // (warmup 16 frames so L1/L2 caches and any worker spin-latches settle, then time 128 steady frames).
    for _ in 0..16 {
        let _ = county.step_focus_tier0_crowd_4000(focus);
    }
    let focus_idx = county
        .shards()
        .iter()
        .position(|s| s.sector_center == focus)
        .expect("focus shard");
    let cap_before = county.shards()[focus_idx]
        .crowd_fast_path
        .scratch_capacity_bytes();

    let mut crowd_total_ms = 0.0_f64;
    const CROWD_FRAMES: usize = 128;
    for _ in 0..CROWD_FRAMES {
        let (stats, dt_ms) = county.step_focus_tier0_crowd_4000(focus);
        assert!(stats.moves + stats.swaps + stats.yields > 0);
        crowd_total_ms += dt_ms;
    }
    let avg_tier0_ms = crowd_total_ms / CROWD_FRAMES as f64;
    let cap_after = county.shards()[focus_idx]
        .crowd_fast_path
        .scratch_capacity_bytes();
    assert_eq!(
        cap_before, cap_after,
        "Crowd-4000 Tier-0 fast-path must incur 0 B per-frame scratch heap growth"
    );
    assert!(
        avg_tier0_ms <= Crowd4000FastPath::MAX_RELEASE_FRAME_MS,
        "Tier-0 4,000-agent physics step {avg_tier0_ms:.4} ms/frame exceeds 0.15 ms/frame"
    );

    // 4. Initial cold SLSAVE01 baseline checkpoint so clean outer shards populate cached blobs,
    // and verify every shard blob is a genuine SLSAVE01 binary << 64 MiB.
    let (cold_bundle, cold_save_ms, cold_dirty) = county
        .serialize_dirty_shards_slsave01()
        .expect("initial cold 16-shard SLSAVE01 encode");
    assert_eq!(cold_dirty, DEFAULT_COUNTY_SHARD_COUNT);
    assert!(cold_bundle.max_shard_bytes() < MAX_BINARY_SAVE_BYTES);
    for blob in &cold_bundle.shard_blobs {
        assert_eq!(&blob[..8], &BINARY_SAVE_MAGIC);
        assert!(blob.len() < MAX_BINARY_SAVE_BYTES);
    }

    let mut total_step_and_save_ms = 0.0_f64;
    let mut max_step_and_save_ms = 0.0_f64;
    let mut last_bundle = None;
    const SOAK_TICKS: usize = 16;
    for _ in 0..SOAK_TICKS {
        let t_comb = Instant::now();
        let step_stats = county.step_parallel_tick(focus);
        let (bundle, save_ms, dirty_cnt) = county
            .serialize_dirty_shards_slsave01()
            .expect("incremental dirty-shard SLSAVE01 checkpoint");
        let combined_ms = t_comb.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(step_stats.total_active_residents, DEFAULT_SOAK_RESIDENTS);
        assert!((1..DEFAULT_COUNTY_SHARD_COUNT).contains(&dirty_cnt));
        assert!(bundle.max_shard_bytes() < MAX_BINARY_SAVE_BYTES);
        let _ = save_ms;
        total_step_and_save_ms += combined_ms;
        max_step_and_save_ms = max_step_and_save_ms.max(combined_ms);
        last_bundle = Some(bundle);
    }
    let avg_step_and_save_ms = total_step_and_save_ms / SOAK_TICKS as f64;
    let final_bundle = last_bundle.expect("final sharded SLSAVE01 bundle");

    println!(
        "Q014_SOAK_100K residents={} shards={} density_b={bytes_per_resident:.2} pod_b={pod_bytes} cold_save_ms={cold_save_ms:.2} avg_step_plus_dirty_save_ms={avg_step_and_save_ms:.3} max_step_plus_dirty_save_ms={max_step_and_save_ms:.3} tier0_4000_ms={avg_tier0_ms:.4} max_shard_kib={:.1} total_bundle_mib={:.2}",
        county.total_active_residents(),
        county.shard_count(),
        final_bundle.max_shard_bytes() as f64 / 1024.0,
        final_bundle.total_compressed_bytes() as f64 / (1024.0 * 1024.0),
    );

    assert!(
        avg_step_and_save_ms < 30.0,
        "parallel shard step + dirty-shard SLSAVE01 serialization avg {avg_step_and_save_ms:.3} ms >= 30.0 ms"
    );
    assert!(
        max_step_and_save_ms < 30.0,
        "parallel shard step + dirty-shard SLSAVE01 serialization max {max_step_and_save_ms:.3} ms >= 30.0 ms"
    );

    // 5. Verify 100% bit-exact SLSAVE01 save -> load round-trip digest equality (in-memory & disk!).
    let expected_digest = county.state_blake3_digest();
    let reloaded = CountyShardedAgentStore::from_sharded_slsave01(&final_bundle)
        .expect("reload 102,400 residents from sharded SLSAVE01");
    assert_eq!(reloaded.total_active_residents(), DEFAULT_SOAK_RESIDENTS);
    assert_eq!(reloaded.tick(), county.tick());
    assert_eq!(
        reloaded.state_blake3_digest(),
        expected_digest,
        "SLSAVE01 sharded save -> load round-trip must preserve 100% bit-exact state digest"
    );

    let tmp_dir = std::env::temp_dir().join(format!(
        "survival_lab_q014_soak_{}_{}",
        std::process::id(),
        county.tick()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let written_bytes = county
        .save_bundle_to_dir(&tmp_dir)
        .expect("atomic sharded SLSAVE01 dir write");
    assert!(written_bytes > 0);
    let disk_reloaded = CountyShardedAgentStore::load_bundle_from_dir(&tmp_dir)
        .expect("bounded sharded SLSAVE01 dir load");
    let _ = std::fs::remove_dir_all(&tmp_dir);
    assert_eq!(disk_reloaded.state_blake3_digest(), expected_digest);

    // 6. Verify 100% multi-run parallel tick determinism across two independent CountyShardedAgentStores.
    let mut run_a =
        CountyShardedAgentStore::new_seeded_county(731, PCG_V2_REGION_GENERATOR_VERSION, 102_400)
            .expect("run_a");
    let mut run_b =
        CountyShardedAgentStore::new_seeded_county(731, PCG_V2_REGION_GENERATOR_VERSION, 102_400)
            .expect("run_b");
    for _ in 0..10 {
        run_a.step_parallel_tick(focus);
        run_b.step_parallel_tick(focus);
    }
    assert_eq!(run_a.state_blake3_digest(), run_b.state_blake3_digest());

    // 7. Verify full SLSAVE01 tamper-quarantine & rejection matrix:
    // (a) Corrupt outer trailing checksum -> CorruptChecksum.
    {
        let mut bad = final_bundle.clone();
        let mut raw = (*bad.shard_blobs[0]).clone();
        let last = raw.len() - 1;
        raw[last] ^= 0x5A;
        bad.shard_blobs[0] = Arc::new(raw);
        assert!(matches!(
            CountyShardedAgentStore::from_sharded_slsave01(&bad),
            Err(SaveError::CorruptChecksum)
        ));
    }

    // (b) Corrupt SLSAVE01 magic even with repaired outer BLAKE3 + manifest root BLAKE3 -> rejected.
    {
        let mut bad = final_bundle.clone();
        let mut raw = (*bad.shard_blobs[0]).clone();
        raw[0] ^= 0xFF;
        repair_shard_and_manifest_hashes(&mut bad, 0, raw);
        assert!(CountyShardedAgentStore::from_sharded_slsave01(&bad).is_err());
    }

    // (c) Mutated generator_version / seed / saved_tick in outer SLSAVE01 header (offsets 16, 20, 28)
    // EVEN when outer BLAKE3 AND manifest header/root BLAKE3 are repaired -> inner authenticated
    // global metadata catches the disagreement!
    for offset in [16_usize, 20, 28] {
        let mut bad = final_bundle.clone();
        let mut raw = (*bad.shard_blobs[0]).clone();
        raw[offset] ^= 1;
        if offset == 16 {
            bad.manifest.generator_version ^= 1;
        } else if offset == 20 {
            bad.manifest.seed ^= 1;
        } else {
            bad.manifest.entries[0].saved_tick ^= 1;
            bad.manifest.county_tick = bad
                .manifest
                .county_tick
                .max(bad.manifest.entries[0].saved_tick);
        }
        repair_shard_and_manifest_hashes(&mut bad, 0, raw);
        assert!(
            CountyShardedAgentStore::from_sharded_slsave01(&bad).is_err(),
            "tampered header offset {offset} must be rejected by inner global metadata check"
        );
    }

    // (d) Corrupt 16x16 block compressed bytes (`chunk_blake3` catches corruption even with repaired outer hash).
    {
        let mut bad = final_bundle.clone();
        let mut raw = (*bad.shard_blobs[0]).clone();
        let global_comp_len = u32::from_le_bytes(raw[40..44].try_into().expect("hlen")) as usize;
        let first_block_payload = 80 + global_comp_len + 52;
        raw[first_block_payload + 6] ^= 0x55;
        repair_shard_and_manifest_hashes(&mut bad, 0, raw);
        assert!(CountyShardedAgentStore::from_sharded_slsave01(&bad).is_err());
    }

    // (e) Duplicate 16x16 block coordinates & oversized block uncompressed_len (`u32::MAX`).
    {
        let mut raw = (*final_bundle.shard_blobs[0]).clone();
        let global_comp_len = u32::from_le_bytes(raw[40..44].try_into().expect("hlen")) as usize;
        let first = 80 + global_comp_len;
        let first_comp_len =
            u32::from_le_bytes(raw[first + 16..first + 20].try_into().expect("blen")) as usize;
        let second = first + 52 + first_comp_len;

        let mut dup_bundle = final_bundle.clone();
        let mut dup_raw = raw.clone();
        dup_raw.copy_within(first..first + 8, second);
        repair_shard_and_manifest_hashes(&mut dup_bundle, 0, dup_raw);
        assert!(CountyShardedAgentStore::from_sharded_slsave01(&dup_bundle).is_err());

        let mut over_bundle = final_bundle.clone();
        raw[first + 12..first + 16].copy_from_slice(&u32::MAX.to_le_bytes());
        repair_shard_and_manifest_hashes(&mut over_bundle, 0, raw);
        assert!(CountyShardedAgentStore::from_sharded_slsave01(&over_bundle).is_err());
    }

    // (f) Oversized single shard blob (> MAX_BINARY_SAVE_BYTES = 64 MiB) -> immediately rejected!
    {
        let mut bad = final_bundle.clone();
        let oversized = vec![0_u8; MAX_BINARY_SAVE_BYTES + 64];
        bad.manifest.entries[0].byte_len = oversized.len() as u32;
        bad.shard_blobs[0] = Arc::new(oversized);
        bad.manifest.county_root_blake3 = bad.manifest.compute_root_blake3();
        assert!(CountyShardedAgentStore::from_sharded_slsave01(&bad).is_err());
    }

    // (g) Swapped/duplicate shard blob introducing duplicate resident `stable_id` across shards -> rejected!
    {
        let mut bad = final_bundle.clone();
        bad.shard_blobs[1] = Arc::clone(&bad.shard_blobs[0]);
        bad.manifest.entries[1] = bad.manifest.entries[0].clone();
        bad.manifest.entries[1].shard_id = CountyShardId(1);
        bad.manifest.county_root_blake3 = bad.manifest.compute_root_blake3();
        assert!(CountyShardedAgentStore::from_sharded_slsave01(&bad).is_err());
    }
}
