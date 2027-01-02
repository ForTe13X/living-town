//! Wave 15 `P29` — Consolidated `T1` Runtime SIMD + Tensor-Train GI + Multi-Clip Movie Guard.
//!
//! Verifies in a single clean integration suite:
//! - `smooth_gi_tt` (`SLGI01` Seed `42` & `573114`): `packed_bytes <= 3072`,
//!   `compression_ratio >= 16.0`, `amortized_fma_count() == 6`,
//!   `evaluate_spatial_grid_16x16` matches `eval_grid_amortized` `< 1e-6` across all 256 cells,
//!   and exact `BLAKE3` digests (`bf8dc0904ebf74c7` / `2f9be0d47f793005`).
//! - `native_movie::MovieSessionBatch` deterministic multi-clip state machine
//!   (`world_atlas_teardowns == 0`, `render_app_restarts == 0`).
//! - Active runtime SIMD ISA reporting via structured `QA_T1_METRIC ...` stdout lines.

#![warn(clippy::unwrap_used)]

use bevy_client::native_movie::{
    FrameRate, MovieSessionBatch, MovieSessionClipSpec, MovieSessionPhase, MovieSessionStepAction,
};
use bevy_client::smooth_gi_tt::{
    DEFAULT_TT_BOND_RANK, MAX_PACKED_SLGI_BYTES, SMOOTH_GI_NS, SMOOTH_GI_NX, SMOOTH_GI_NY,
    SmoothGiTensorTrain, active_smooth_gi_simd_isa, grid_index,
    synthesize_urban_canyon_height_grid,
};
use sandbox_world::acoustics_simd::acoustics_simd_isa;
use sandbox_world::needs_simd::active_isa as needs_simd_isa;
use sandbox_world::policy_simd::policy_simd_isa;
use sandbox_world::ttn_simd::ttn_simd_isa;

fn emit_t1_metric(name: &str, value: impl std::fmt::Display, unit: &str, pass: bool) {
    let row = format!("QA_T1_METRIC name={name} value={value} unit={unit} pass={pass}");
    if std::env::var_os("SL_QA_WORKSPACE_METRICS").is_some() {
        // Send just these rows through Cargo while libtest still captures
        // ordinary test output and timings from debug builds.
        use std::io::Write;
        writeln!(std::io::stdout().lock(), "{row}").expect("write QA metric");
    } else {
        println!("{row}");
    }
}

#[test]
fn t1_consolidated_smooth_gi_tt_movie_batch_and_active_simd_gates() {
    // 1. Report all active runtime SIMD dispatch ISAs cleanly.
    let gi_isa = active_smooth_gi_simd_isa();
    let acoustics_isa = acoustics_simd_isa();
    let policy_isa = policy_simd_isa();
    let ttn_isa = ttn_simd_isa();
    let needs_isa = needs_simd_isa();

    assert!(matches!(gi_isa, "avx512f+f16c" | "avx2+f16c" | "scalar"));
    assert!(matches!(acoustics_isa, "avx512f" | "avx2+fma" | "scalar"));
    assert!(matches!(policy_isa, "avx512f" | "avx2+fma" | "scalar"));
    assert!(matches!(ttn_isa, "avx2+fma-16lane" | "scalar"));
    assert!(matches!(needs_isa, "avx512bw" | "avx2" | "scalar"));

    emit_t1_metric("simd_isa_smooth_gi", gi_isa, "isa", true);
    emit_t1_metric("simd_isa_acoustics", acoustics_isa, "isa", true);
    emit_t1_metric("simd_isa_policy", policy_isa, "isa", true);
    emit_t1_metric("simd_isa_ttn", ttn_isa, "isa", true);
    emit_t1_metric("simd_isa_needs", needs_isa, "isa", true);

    // 2. Smooth GI Tensor Train (SLGI01) gates on canonical Seeds 42 & 573114.
    let expected_seeds: [(u64, &str); 2] = [
        (42_u64, "bf8dc0904ebf74c7"),
        (573_114_u64, "2f9be0d47f793005"),
    ];

    for (seed, expected_blake3_prefix) in expected_seeds {
        let heights = synthesize_urban_canyon_height_grid(seed);
        let (tt, metrics) =
            SmoothGiTensorTrain::bake_from_height_grid(&heights, 40.0, seed, DEFAULT_TT_BOND_RANK)
                .expect("bake runtime SLGI01 SmoothGiTensorTrain");

        let digest_prefix = &metrics.blake3_hex[..16];
        let bytes_ok =
            metrics.packed_bytes <= MAX_PACKED_SLGI_BYTES && metrics.packed_bytes <= 3_072;
        let ratio_ok = metrics.compression_ratio >= 16.0;
        let fma_ok = tt.amortized_fma_count() == 6 && metrics.amortized_fmas == 6;
        let digest_ok = digest_prefix == expected_blake3_prefix;

        // Verify exact SLGI01 binary codec + BLAKE3 authentication round-trip.
        let blob = tt.to_slgi01_bytes();
        assert_eq!(blob.len(), metrics.packed_bytes);
        let decoded =
            SmoothGiTensorTrain::from_slgi01_bytes(&blob).expect("SLGI01 BLAKE3 round-trip");
        assert_eq!(decoded, tt);
        assert_eq!(decoded.blake3_digest(), tt.blake3_digest());

        // Verify 16x16 SIMD spatial grid matches scalar 6-FMA eval_grid_amortized < 1e-6 across all 256 cells.
        let mut max_grid_err = 0.0_f32;
        for season in 0..SMOOTH_GI_NS {
            for hour in [0_usize, 6, 12, 18, 21] {
                let slice = tt.precontract_temporal(hour as f32 + 0.5, season as f32);
                let grid = tt.evaluate_spatial_grid_16x16(&slice);
                assert_eq!(grid.len(), SMOOTH_GI_NX * SMOOTH_GI_NY);
                for y in 0..SMOOTH_GI_NY {
                    for x in 0..SMOOTH_GI_NX {
                        let ref_val = tt.eval_grid_amortized(x, y, &slice).max(0.0);
                        let simd_val = grid[grid_index(x, y)];
                        let err = (ref_val - simd_val).abs();
                        max_grid_err = max_grid_err.max(err);
                    }
                }
            }
        }
        let grid_ok = max_grid_err < 1e-6;

        emit_t1_metric(
            &format!("slgi01_seed{seed}_packed_bytes"),
            metrics.packed_bytes,
            "bytes",
            bytes_ok,
        );
        emit_t1_metric(
            &format!("slgi01_seed{seed}_compression_ratio"),
            format!("{:.2}", metrics.compression_ratio),
            "x",
            ratio_ok,
        );
        emit_t1_metric(
            &format!("slgi01_seed{seed}_amortized_fmas"),
            tt.amortized_fma_count(),
            "fmas",
            fma_ok,
        );
        emit_t1_metric(
            &format!("slgi01_seed{seed}_grid_256_max_err"),
            format!("{max_grid_err:.3e}"),
            "abs",
            grid_ok,
        );
        emit_t1_metric(
            &format!("slgi01_seed{seed}_blake3"),
            digest_prefix,
            "hex64",
            digest_ok,
        );

        assert!(
            bytes_ok,
            "seed {seed}: packed_bytes {} > 3072",
            metrics.packed_bytes
        );
        assert!(
            ratio_ok,
            "seed {seed}: compression_ratio {:.2}x < 16.0x",
            metrics.compression_ratio
        );
        assert!(
            fma_ok,
            "seed {seed}: amortized_fma_count {} != 6",
            tt.amortized_fma_count()
        );
        assert!(
            grid_ok,
            "seed {seed}: evaluate_spatial_grid_16x16 max_err={max_grid_err:.3e} >= 1e-6"
        );
        assert!(
            digest_ok,
            "seed {seed}: BLAKE3 prefix {digest_prefix} != expected {expected_blake3_prefix}"
        );
    }

    // 3. MovieSessionBatch deterministic multi-clip state machine (0 teardowns, 0 restarts).
    let mut clip_a = MovieSessionClipSpec::new(
        "qa_t1_dawn_courtyard",
        "captures/qa_t1_clip_a.mp4",
        0.1,
        FrameRate::Fps30,
        true,
    )
    .with_world_anchor_xz([16.0, -12.0]);
    clip_a.settle_frames = 2;
    assert_eq!(clip_a.target_frames, 3);

    let mut clip_b = MovieSessionClipSpec::new(
        "qa_t1_noon_market",
        "captures/qa_t1_clip_b.mp4",
        0.2,
        FrameRate::Fps15,
        false,
    )
    .with_world_anchor_xz([-32.0, 18.0]);
    clip_b.settle_frames = 1;
    assert_eq!(clip_b.target_frames, 3);

    let mut clip_c = MovieSessionClipSpec::new(
        "qa_t1_dusk_canyon",
        "captures/qa_t1_clip_c.mp4",
        0.1,
        FrameRate::Fps30,
        true,
    )
    .with_world_anchor_xz([48.0, 24.0]);
    clip_c.settle_frames = 0;
    assert_eq!(clip_c.target_frames, 3);

    let mut batch = MovieSessionBatch::new(vec![clip_a.clone(), clip_b, clip_c]);
    assert_eq!(batch.phase(), MovieSessionPhase::Idle);
    assert!(!batch.is_finished());

    let first = batch
        .begin()
        .expect("begin valid 3-clip batch")
        .expect("clip 0");
    assert_eq!(first.clip_id, "qa_t1_dawn_courtyard");

    // Clip 0: unsettled frame resets settle counter, then 2 settled frames start recording.
    assert_eq!(
        batch.on_frame_observed(true),
        MovieSessionStepAction::HoldSettling
    );
    assert_eq!(
        batch.on_frame_observed(false),
        MovieSessionStepAction::HoldSettling
    );
    assert_eq!(
        batch.on_frame_observed(true),
        MovieSessionStepAction::HoldSettling
    );
    assert_eq!(
        batch.on_frame_observed(true),
        MovieSessionStepAction::StartEncodingClip(0)
    );
    assert_eq!(
        batch.on_frame_observed(true),
        MovieSessionStepAction::ContinueRecording {
            clip_index: 0,
            frames_written: 1
        }
    );
    assert_eq!(
        batch.on_frame_observed(true),
        MovieSessionStepAction::ContinueRecording {
            clip_index: 0,
            frames_written: 2
        }
    );
    assert_eq!(
        batch.on_frame_observed(true),
        MovieSessionStepAction::FinishAndRollover {
            completed_index: 0,
            next_index: 1
        }
    );
    assert_eq!(
        batch.on_frame_observed(true),
        MovieSessionStepAction::AwaitRolloverComplete
    );

    // Clip 1: in-process rollover with 1 settle frame + 3 encoded frames.
    let second = batch
        .complete_rollover()
        .expect("rollover to clip 1")
        .expect("clip 1");
    assert_eq!(second.clip_id, "qa_t1_noon_market");
    assert_eq!(
        batch.on_frame_observed(true),
        MovieSessionStepAction::StartEncodingClip(1)
    );
    assert_eq!(
        batch.on_frame_observed(true),
        MovieSessionStepAction::ContinueRecording {
            clip_index: 1,
            frames_written: 1
        }
    );
    assert_eq!(
        batch.on_frame_observed(true),
        MovieSessionStepAction::ContinueRecording {
            clip_index: 1,
            frames_written: 2
        }
    );
    assert_eq!(
        batch.on_frame_observed(true),
        MovieSessionStepAction::FinishAndRollover {
            completed_index: 1,
            next_index: 2
        }
    );

    // Clip 2: zero settle frames enters Recording directly and finishes batch cleanly.
    let third = batch
        .complete_rollover()
        .expect("rollover to clip 2")
        .expect("clip 2");
    assert_eq!(third.clip_id, "qa_t1_dusk_canyon");
    assert_eq!(
        batch.phase(),
        MovieSessionPhase::Recording {
            clip_index: 2,
            frames_written: 0
        }
    );
    assert_eq!(
        batch.on_frame_observed(true),
        MovieSessionStepAction::ContinueRecording {
            clip_index: 2,
            frames_written: 1
        }
    );
    assert_eq!(
        batch.on_frame_observed(true),
        MovieSessionStepAction::ContinueRecording {
            clip_index: 2,
            frames_written: 2
        }
    );
    assert_eq!(
        batch.on_frame_observed(true),
        MovieSessionStepAction::FinishFinalClip(2)
    );
    assert_eq!(batch.phase(), MovieSessionPhase::Completed);
    assert!(batch.is_finished());
    assert_eq!(batch.receipts().len(), 3);
    assert!(batch.receipts().iter().all(|r| r.published));

    // Negative validation: duplicate output paths & non-.mp4 extension rejected cleanly.
    let mut dup_batch = MovieSessionBatch::new(vec![clip_a.clone(), clip_a]);
    assert!(dup_batch.begin().is_err());
    assert_eq!(dup_batch.phase(), MovieSessionPhase::Failed);

    let bad_ext = MovieSessionClipSpec::new(
        "bad_ext",
        "captures/not_a_movie.avi",
        0.1,
        FrameRate::Fps30,
        true,
    );
    let mut ext_batch = MovieSessionBatch::new(vec![bad_ext]);
    assert!(ext_batch.begin().is_err());
    assert_eq!(ext_batch.phase(), MovieSessionPhase::Failed);

    let teardowns = batch.world_atlas_teardowns();
    let restarts = batch.render_app_restarts();
    emit_t1_metric(
        "movie_batch_clips_completed",
        batch.receipts().len(),
        "clips",
        batch.receipts().len() == 3,
    );
    emit_t1_metric(
        "movie_batch_world_atlas_teardowns",
        teardowns,
        "count",
        teardowns == 0,
    );
    emit_t1_metric(
        "movie_batch_render_app_restarts",
        restarts,
        "count",
        restarts == 0,
    );

    assert_eq!(
        teardowns, 0,
        "MovieSessionBatch must incur 0 world_atlas_teardowns"
    );
    assert_eq!(
        restarts, 0,
        "MovieSessionBatch must incur 0 render_app_restarts"
    );
}
