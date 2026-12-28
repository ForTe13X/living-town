//! Wave 15 `P29` — Consolidated `T2` Polyglot SIMD, Tensor Network, Timing Wheel,
//! `P19` Survey Equilibrium & `P7` Wire-Cost Sharding Regression Guard.
//!
//! Guards every Wave 13 & Wave 14 performance, memory, security, and numerical exactness
//! invariant. Hardware roofline latency ceilings are strictly enforced under `--release`
//! (`cfg!(not(debug_assertions))`) and generously relaxed in debug builds so `cargo test`
//! never flakes, while exactness, memory, conservation, and security invariants hold under
//! all profiles.
//!
//! Emits structured `QA_T2_METRIC name=... value=... unit=... pass=true` lines to stdout
//! for automated harvesting by `tools/sl_pipeline.py`.

#![warn(clippy::unwrap_used)]

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::hint::black_box;
use std::time::Instant;

use sandbox_world::acoustics_3d::generate_fibonacci_sphere_dirs;
use sandbox_world::acoustics_simd::{
    AcousticBoxSoa, acoustics_simd_isa, intersect_ray_packet_aabb_scalar,
    intersect_ray_packet_aabb_soa,
};
use sandbox_world::agents::AgentId;
use sandbox_world::policy_simd::{eval_bilinear_policy_scalar, policy_simd_isa};
use sandbox_world::pseudo_survey::{
    OntologicalSurveySynthesizer, PseudoSurveyParams, RealizationBalanceStatus,
    evaluate_survey_vs_realized_pcg,
};
use sandbox_world::survival_lisp::{
    MAX_SLISP_SOURCE_BYTES, PolicyExecPath, compile_canonical_linden_bundle, compile_survival_lisp,
};
use sandbox_world::tensor_network::{
    EcologicalRegime, HybridRingTtn, TTN_MAX_MEMORY_BUDGET_BYTES, TtnNodeId, TtnObservationEvidence,
};
use sandbox_world::tiers::{SimEvent, SimEventKind, SimEventWheel};
use sandbox_world::ttn_simd::{
    ring_backward_step16, ring_backward_step16_scalar, ring_forward_step16,
    ring_forward_step16_scalar, ttn_simd_isa,
};
use worldgen::PCG_V2_REGION_GENERATOR_VERSION;
use worldgen::regional::RegionalWorld;

fn emit_t2_metric(name: &str, value: impl std::fmt::Display, unit: &str, pass: bool) {
    println!("QA_T2_METRIC name={name} value={value} unit={unit} pass={pass}");
}

fn make_deterministic_boxes(count: usize) -> AcousticBoxSoa {
    let mut boxes = AcousticBoxSoa::with_capacity(count);
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next_f = || -> f32 {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        let u = ((state >> 40) as u32) as f32 / ((1_u32 << 24) as f32);
        u * 2.0 - 1.0
    };
    for i in 0..count {
        let cx = next_f() * 14.0;
        let cy = (next_f() * 0.5 + 0.5) * 4.0;
        let cz = next_f() * 14.0;
        let hx = 0.25 + (i % 5) as f32 * 0.35;
        let hy = 0.30 + (i % 4) as f32 * 0.45;
        let hz = 0.25 + (i % 6) as f32 * 0.30;
        boxes.push([cx - hx, cy - hy, cz - hz], [cx + hx, cy + hy, cz + hz]);
    }
    boxes
}

fn safe_inv(v: f32) -> f32 {
    if v.abs() > 1e-8 {
        1.0 / v
    } else {
        1e30_f32.copysign(v)
    }
}

fn deterministic_resident_state(len: usize, seed: u64) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let mut h = Vec::with_capacity(len);
    let mut w = Vec::with_capacity(len);
    let mut s = Vec::with_capacity(len);
    let mut x = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut u01 = || -> f32 {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z >> 40) as f32) / 16_777_215.0
    };
    for _ in 0..len {
        h.push(u01());
        w.push(u01());
        s.push(u01());
    }
    (h, w, s)
}

fn max_l1_diff(a: &[[f64; 4]], b: &[[f64; 4]]) -> f64 {
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| {
            (x[0] - y[0]).abs() + (x[1] - y[1]).abs() + (x[2] - y[2]).abs() + (x[3] - y[3]).abs()
        })
        .fold(0.0_f64, f64::max)
}

#[test]
fn t2_acoustics_simd_64x64_roofline_and_parity() {
    let isa = acoustics_simd_isa();
    assert!(
        matches!(isa, "avx512f" | "avx2+fma" | "scalar"),
        "unexpected acoustics SIMD ISA: {isa}"
    );

    let boxes = make_deterministic_boxes(64);
    let fib = generate_fibonacci_sphere_dirs();
    let origin = [0.5_f32, 1.65, -2.0];
    let t_min = 1e-4_f32;
    let t_max = 34.0_f32;

    // 1. Odd-tail & full-packet exactness parity (< 2e-6) against scalar reference.
    let mut max_err = 0.0_f32;
    for n_rays in [0_usize, 1, 7, 8, 9, 15, 16, 17, 31, 32, 63, 64] {
        let inv_dx: Vec<f32> = (0..n_rays)
            .map(|i| safe_inv(fib[i % fib.len()].x))
            .collect();
        let inv_dy: Vec<f32> = (0..n_rays)
            .map(|i| safe_inv(fib[i % fib.len()].y))
            .collect();
        let inv_dz: Vec<f32> = (0..n_rays)
            .map(|i| safe_inv(fib[i % fib.len()].z))
            .collect();
        let mut out_simd = vec![-1.0_f32; n_rays];
        let mut out_scalar = vec![-1.0_f32; n_rays];

        intersect_ray_packet_aabb_soa(
            origin,
            &inv_dx,
            &inv_dy,
            &inv_dz,
            &boxes,
            t_min,
            t_max,
            &mut out_simd,
        );
        intersect_ray_packet_aabb_scalar(
            origin,
            &inv_dx,
            &inv_dy,
            &inv_dz,
            &boxes,
            t_min,
            t_max,
            &mut out_scalar,
        );

        for r in 0..n_rays {
            let diff = (out_simd[r] - out_scalar[r]).abs();
            max_err = max_err.max(diff);
            assert!(
                diff < 2e-6,
                "acoustics SIMD parity drift at n_rays={n_rays} lane={r}: simd={} scalar={} diff={diff:.3e}",
                out_simd[r],
                out_scalar[r]
            );
        }
    }

    // 2. 64-ray x 64-box roofline throughput benchmark.
    let inv_dx: [f32; 64] = std::array::from_fn(|i| safe_inv(fib[i].x));
    let inv_dy: [f32; 64] = std::array::from_fn(|i| safe_inv(fib[i].y));
    let inv_dz: [f32; 64] = std::array::from_fn(|i| safe_inv(fib[i].z));
    let mut out_simd = [t_max; 64];
    let mut out_scalar = [t_max; 64];

    for _ in 0..64 {
        intersect_ray_packet_aabb_soa(
            black_box(origin),
            black_box(&inv_dx),
            black_box(&inv_dy),
            black_box(&inv_dz),
            black_box(&boxes),
            t_min,
            t_max,
            black_box(&mut out_simd),
        );
    }

    let (rounds, iters) = if cfg!(not(debug_assertions)) {
        (5_usize, 2_000_usize)
    } else {
        (1_usize, 100_usize)
    };

    let mut best_simd_us = f64::INFINITY;
    for _ in 0..rounds {
        let t0 = Instant::now();
        for _ in 0..iters {
            intersect_ray_packet_aabb_soa(
                black_box(origin),
                black_box(&inv_dx),
                black_box(&inv_dy),
                black_box(&inv_dz),
                black_box(&boxes),
                t_min,
                t_max,
                black_box(&mut out_simd),
            );
        }
        let us = t0.elapsed().as_secs_f64() * 1e6 / iters as f64;
        best_simd_us = best_simd_us.min(us);
    }

    let t_sc = Instant::now();
    for _ in 0..iters {
        intersect_ray_packet_aabb_scalar(
            black_box(origin),
            black_box(&inv_dx),
            black_box(&inv_dy),
            black_box(&inv_dz),
            black_box(&boxes),
            t_min,
            t_max,
            black_box(&mut out_scalar),
        );
    }
    let scalar_us = t_sc.elapsed().as_secs_f64() * 1e6 / iters as f64;
    let speedup = scalar_us / best_simd_us.max(1e-9);

    for i in 0..64 {
        let diff = (out_simd[i] - out_scalar[i]).abs();
        max_err = max_err.max(diff);
        assert!(diff < 2e-6, "64x64 parity diff={diff:.3e} on ray {i}");
    }

    let simd_hardware_active = matches!(isa, "avx512f" | "avx2+fma");
    let roofline_pass = if cfg!(not(debug_assertions)) && simd_hardware_active {
        best_simd_us <= 10.0
    } else {
        best_simd_us.is_finite()
    };

    emit_t2_metric("acoustics_simd_isa", isa, "isa", true);
    emit_t2_metric(
        "acoustics_simd_64x64_us",
        format!("{best_simd_us:.3}"),
        "us",
        roofline_pass,
    );
    emit_t2_metric(
        "acoustics_simd_64x64_max_err",
        format!("{max_err:.3e}"),
        "m",
        max_err < 2e-6,
    );
    emit_t2_metric(
        "acoustics_simd_64x64_speedup",
        format!("{speedup:.2}"),
        "x",
        true,
    );

    assert!(
        roofline_pass,
        "release acoustics 64x64 SIMD packet exceeded 10.0 us ceiling on {isa}: {best_simd_us:.3} us"
    );
}

#[test]
fn t2_slisp01_policy_102k_roofline_and_sandbox() {
    // 1. 12/12 adversarial security, macro-bomb, physical bounds, TTN & conservation probes.
    let deep_60 = format!("{}1{}", "(".repeat(60), ")".repeat(60));
    let oversized = format!(
        ";{}\n(defdistrict ok \"ok\")",
        "a".repeat(MAX_SLISP_SOURCE_BYTES + 32)
    );
    let probes: [(&str, &str); 12] = [
        (
            "01_over_unity_albedo",
            "(defmaterial bright_cheat (albedo 1.05 0.50 0.50) (roughness 0.50))",
        ),
        (
            "02_negative_albedo",
            "(defmaterial dark_cheat (albedo -0.05 0.50 0.50) (roughness 0.50))",
        ),
        ("03_nan_literal", "(defpolicy nan_bad (+ NaN hunger))"),
        ("04_inf_literal", "(defpolicy inf_bad (+ Infinity stress))"),
        ("05_system_escape", "(system \"cmd.exe /c dir\")"),
        ("06_open_file_escape", "(open-file \"/etc/passwd\")"),
        (
            "07_recursive_macro_bomb",
            "(defmacro bomb (x) (bomb (bomb x))) (bomb 1)",
        ),
        (
            "08_unbalanced_p20_transfer",
            "(deftransfer unbalanced \"flour_kg\" (granary -100) (bakery 105))",
        ),
        ("09_60_deep_nesting_dos", deep_60.as_str()),
        (
            "10_unknown_policy_var",
            "(defpolicy bad_var (+ hunger unknown_field))",
        ),
        (
            "11_ttn_forbidden_mps_topology",
            "(defttn-coupling \"mps\" 1.0)",
        ),
        ("12_oversized_source_gt_256kb", oversized.as_str()),
    ];

    let mut rejected = 0_usize;
    for (label, src) in probes {
        let res = compile_survival_lisp(src);
        assert!(
            res.is_err(),
            "SLISP01 adversarial sandbox probe '{label}' MUST be statically rejected"
        );
        rejected += 1;
    }
    assert_eq!(rejected, probes.len());

    // 2. Compile canonical Linden bundle & verify bilinear lowering + CSE.
    let bundle = compile_canonical_linden_bundle().expect("canonical SLISP01 bundle compiles");
    assert!(bundle.total_cse_eliminations >= 3);
    let shelter = bundle
        .policy("resident_shelter_urgency")
        .expect("resident_shelter_urgency policy present");
    let coeffs = shelter
        .lowered_bilinear
        .expect("resident_shelter_urgency must lower to SIMD bilinear coefficients");

    // 3. 102,400-resident parity (< 1e-6 vs AST, bit-exact vs scalar) & roofline latency.
    const N: usize = 102_400;
    let (h, w, s) = deterministic_resident_state(N, 0x2403_1024);
    let mut out_simd = vec![0.0_f32; N];
    let mut out_scalar = vec![0.0_f32; N];

    let path = shelter.eval_batch_soa(&h, &w, &s, &mut out_simd);
    assert_ne!(
        path,
        PolicyExecPath::BytecodeVm,
        "lowered bilinear policy must execute on fast path"
    );
    eval_bilinear_policy_scalar(&h, &w, &s, &mut out_scalar, coeffs);

    let mut max_ast_err = 0.0_f32;
    for i in 0..N {
        assert_eq!(
            out_simd[i].to_bits(),
            out_scalar[i].to_bits(),
            "SIMD vs scalar lowered bit mismatch at resident {i}"
        );
        let v_ast = shelter.raw_ast.eval_ast(h[i], w[i], s[i]);
        max_ast_err = max_ast_err.max((v_ast - out_simd[i]).abs());
    }
    assert!(
        max_ast_err < 1e-6,
        "102.4k SLISP01 policy AST vs SIMD max_err={max_ast_err:.3e} >= 1e-6"
    );

    // Warmup + benchmark
    for _ in 0..4 {
        let _ = shelter.eval_batch_soa(
            black_box(&h),
            black_box(&w),
            black_box(&s),
            black_box(&mut out_simd),
        );
    }

    let (rounds, reps) = if cfg!(not(debug_assertions)) {
        (5_usize, 25_usize)
    } else {
        (1_usize, 1_usize)
    };
    let mut best_us = f64::INFINITY;
    for _ in 0..rounds {
        let t0 = Instant::now();
        for _ in 0..reps {
            let _ = shelter.eval_batch_soa(
                black_box(&h),
                black_box(&w),
                black_box(&s),
                black_box(&mut out_simd),
            );
        }
        let us = t0.elapsed().as_secs_f64() * 1e6 / reps as f64;
        best_us = best_us.min(us);
    }

    let isa = policy_simd_isa();
    let simd_hardware_active = matches!(isa, "avx512f" | "avx2+fma");
    let roofline_pass = if cfg!(not(debug_assertions)) && simd_hardware_active {
        best_us <= 150.0
    } else {
        best_us.is_finite()
    };

    emit_t2_metric("slisp01_sandbox_rejected", rejected, "probes", true);
    emit_t2_metric("slisp01_policy_simd_isa", isa, "isa", true);
    emit_t2_metric(
        "slisp01_policy_102k_us",
        format!("{best_us:.2}"),
        "us",
        roofline_pass,
    );
    emit_t2_metric(
        "slisp01_policy_102k_max_err",
        format!("{max_ast_err:.3e}"),
        "abs",
        max_ast_err < 1e-6,
    );

    assert!(
        roofline_pass,
        "release SLISP01 102.4k policy exceeded 150.0 us ceiling on {isa}: {best_us:.2} us"
    );
}

#[test]
fn t2_hybrid_ring_ttn_420_memory_and_16lane_simd() {
    let survey = OntologicalSurveySynthesizer::synthesize(&PseudoSurveyParams::for_seed(573_114));
    let bid_rents: Vec<f64> = survey
        .spatial_field
        .cells
        .iter()
        .map(|c| f64::from(c.bid_rent_01))
        .collect();

    // 1. 420-node HybridRingTtn (1 Metro / 16 Regional ring / 108 Town / 295 Village) RAM & exactness.
    let mut hybrid =
        HybridRingTtn::build_synthetic_christaller_ring(573_114, 420, &bid_rents, 0.80)
            .expect("build 420-node HybridRingTtn");
    assert_eq!(hybrid.node_count(), 420);
    assert_eq!(hybrid.ring_nodes().len(), 16);

    let ram_bytes = hybrid.memory_bytes();
    assert!(
        ram_bytes <= TTN_MAX_MEMORY_BUDGET_BYTES,
        "420-node HybridRingTtn RAM {ram_bytes} B > {TTN_MAX_MEMORY_BUDGET_BYTES} B (128 KB)"
    );

    let village = TtnNodeId(310);
    let path_stats = hybrid
        .observe_and_collapse_path(
            village,
            TtnObservationEvidence::hard(EcologicalRegime::Stressed),
        )
        .expect("incremental hybrid path collapse");
    let path_marginals = hybrid.marginals().to_vec();
    let cold_stats = hybrid.contract_full().expect("cold hybrid contraction");
    let max_l1 = max_l1_diff(&path_marginals, hybrid.marginals());
    let logz_err = (path_stats.exact_log_z - cold_stats.exact_log_z).abs();
    let cons_err = hybrid
        .verify_marginal_conservation(1e-12)
        .expect("marginal conservation");

    assert!(
        max_l1 <= 1e-12,
        "420-node HybridRingTtn path vs cold max_l1={max_l1:.3e} > 1e-12"
    );
    assert!(
        logz_err <= 1e-11,
        "420-node HybridRingTtn path vs cold logZ err={logz_err:.3e} > 1e-11"
    );
    assert!(
        cons_err <= 1e-12,
        "420-node HybridRingTtn conservation err={cons_err:.3e} > 1e-12"
    );

    // 2. ttn_simd 16-lane AVX2+FMA exact parity (< 1e-14) & 15k-step roofline (<= 300 us --release).
    let mut prev = [[[0.0_f64; 4]; 4]; 4];
    let mut rpsi = [[0.0_f64; 4]; 4];
    let mut w_reg = [[0.0_f64; 4]; 4];
    for sr in 0..4 {
        for (s0, row) in prev[sr].iter_mut().enumerate() {
            for (j, value) in row.iter_mut().enumerate() {
                *value = 0.1 + 0.07 * ((sr * 16 + s0 * 4 + j) as f64).sin().abs();
            }
        }
        for j in 0..4 {
            rpsi[sr][j] = if sr == j {
                2.4
            } else {
                0.45 + 0.05 * (sr + j) as f64
            };
            w_reg[sr][j] = 0.3 + 0.19 * ((sr * 4 + j) as f64).cos().abs();
        }
    }

    let mut fwd_simd = [[[0.0_f64; 4]; 4]; 4];
    let mut fwd_ref = [[[0.0_f64; 4]; 4]; 4];
    ring_forward_step16(&prev, &rpsi, &w_reg, &mut fwd_simd);
    ring_forward_step16_scalar(&prev, &rpsi, &w_reg, &mut fwd_ref);

    let mut bwd_simd = [[[0.0_f64; 4]; 4]; 4];
    let mut bwd_ref = [[[0.0_f64; 4]; 4]; 4];
    ring_backward_step16(&prev, &rpsi, &w_reg, &mut bwd_simd);
    ring_backward_step16_scalar(&prev, &rpsi, &w_reg, &mut bwd_ref);

    let mut max_simd_err = 0.0_f64;
    for sr in 0..4 {
        for s0 in 0..4 {
            for j in 0..4 {
                max_simd_err = max_simd_err.max((fwd_simd[sr][s0][j] - fwd_ref[sr][s0][j]).abs());
                max_simd_err = max_simd_err.max((bwd_simd[sr][s0][j] - bwd_ref[sr][s0][j]).abs());
            }
        }
    }
    assert!(
        max_simd_err < 1e-14,
        "ttn_simd 16-lane parity max_err={max_simd_err:.3e} >= 1e-14"
    );

    const STEPS: usize = 15_000;
    for _ in 0..500 {
        ring_forward_step16(
            black_box(&prev),
            black_box(&rpsi),
            black_box(&w_reg),
            black_box(&mut fwd_simd),
        );
    }

    let rounds = if cfg!(not(debug_assertions)) {
        5_usize
    } else {
        1_usize
    };
    let mut best_15k_us = f64::INFINITY;
    for _ in 0..rounds {
        let t0 = Instant::now();
        for _ in 0..STEPS {
            ring_forward_step16(
                black_box(&prev),
                black_box(&rpsi),
                black_box(&w_reg),
                black_box(&mut fwd_simd),
            );
        }
        let us = t0.elapsed().as_secs_f64() * 1e6;
        best_15k_us = best_15k_us.min(us);
    }

    let isa = ttn_simd_isa();
    let roofline_pass = if cfg!(not(debug_assertions)) && isa == "avx2+fma-16lane" {
        best_15k_us <= 300.0
    } else {
        best_15k_us.is_finite()
    };

    emit_t2_metric(
        "hybrid_ring_ttn_420_ram_bytes",
        ram_bytes,
        "bytes",
        ram_bytes <= TTN_MAX_MEMORY_BUDGET_BYTES,
    );
    emit_t2_metric(
        "hybrid_ring_ttn_420_max_l1",
        format!("{max_l1:.3e}"),
        "l1",
        max_l1 <= 1e-12,
    );
    emit_t2_metric("ttn_simd_isa", isa, "isa", true);
    emit_t2_metric(
        "ttn_simd_16lane_max_err",
        format!("{max_simd_err:.3e}"),
        "abs",
        max_simd_err < 1e-14,
    );
    emit_t2_metric(
        "ttn_simd_15k_steps_us",
        format!("{best_15k_us:.2}"),
        "us",
        roofline_pass,
    );

    assert!(
        roofline_pass,
        "release ttn_simd 15k 16-lane steps exceeded 300.0 us ceiling on {isa}: {best_15k_us:.2} us"
    );
}

#[test]
fn t2_sim_event_wheel_50k_throughput_and_exact_heap_parity() {
    // 1. 10,000-event bit-for-bit parity vs BinaryHeap<Reverse<SimEvent>>, including
    //    > 4096-tick horizons, exact slot-wrap collisions, seq tie-breaking, and u64::MAX.
    let mut rng = 0xD1B5_4A32_D192_ED03_u64;
    let mut next_u64 = || -> u64 {
        rng = rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        rng
    };

    let mut wheel = SimEventWheel::new();
    let mut heap: BinaryHeap<Reverse<SimEvent>> = BinaryHeap::new();
    let mut events = Vec::with_capacity(10_000);
    for seq in 0..10_000_u64 {
        let r = next_u64();
        let tick = match seq % 10 {
            0..=4 => r % 3_000,                   // dense same-epoch collisions
            5..=6 => (r % 5) * 4_096 + (r % 256), // exact 4096-slot wrap collisions across epochs
            7..=8 => (r % 25_000) + 4_096,        // long horizons > 4096 ticks
            _ => r % 32,                          // heavy same-tick seq tie-breaking
        };
        let kind = match r % 3 {
            0 => SimEventKind::PeriodicNeedsUpdate,
            1 => SimEventKind::CompleteWorkOrder,
            _ => SimEventKind::ArriveWaypoint {
                dest_x: (r & 0xFF) as i32,
                dest_y: ((r >> 8) & 0xFF) as i32,
                level: 0,
            },
        };
        let ev = SimEvent {
            tick,
            seq,
            agent: AgentId((r % 4_000) as u32),
            kind,
        };
        events.push(ev);
        wheel.push(Reverse(ev));
        heap.push(Reverse(ev));
    }
    let max_ev = SimEvent {
        tick: u64::MAX,
        seq: 99_999,
        agent: AgentId(1),
        kind: SimEventKind::PeriodicNeedsUpdate,
    };
    wheel.push(Reverse(max_ev));
    heap.push(Reverse(max_ev));

    assert_eq!(wheel.len(), heap.len());
    let mut popped = 0_usize;
    while let Some(expected) = heap.pop() {
        assert_eq!(wheel.peek(), Some(expected));
        let actual = wheel.pop();
        assert_eq!(actual, Some(expected), "pop parity mismatch at #{popped}");
        popped += 1;
        if popped == 2_500 {
            for extra in 0..200_u64 {
                let ev = SimEvent {
                    tick: extra * 37,
                    seq: 20_000 + extra,
                    agent: AgentId(extra as u32),
                    kind: SimEventKind::CompleteWorkOrder,
                };
                wheel.push(Reverse(ev));
                heap.push(Reverse(ev));
            }
        }
    }
    assert!(wheel.is_empty());

    // Verify drain_due_sorted exact sequence parity across single-tick, medium, and >4096 jumps.
    let mut wheel_d = SimEventWheel::new();
    let mut heap_d: BinaryHeap<Reverse<SimEvent>> = BinaryHeap::new();
    for &ev in &events {
        wheel_d.push(Reverse(ev));
        heap_d.push(Reverse(ev));
    }
    let mut wheel_out = Vec::new();
    let mut heap_out = Vec::new();
    let mut tick = 0_u64;
    while !heap_d.is_empty() {
        wheel_d.drain_due_sorted(tick, &mut wheel_out);
        heap_out.clear();
        while let Some(&Reverse(ev)) = heap_d.peek() {
            if ev.tick > tick {
                break;
            }
            heap_d.pop();
            heap_out.push(ev);
        }
        assert_eq!(
            wheel_out, heap_out,
            "drain_due_sorted parity mismatch at tick {tick}"
        );
        tick = if tick < 1_000 {
            tick + 1
        } else if tick < 5_000 {
            tick + 17
        } else if tick < 15_000 {
            tick + 503
        } else {
            tick + 5_000
        };
    }
    assert!(wheel_d.is_empty());

    // 2. 50,000-event push + drain throughput roofline (< 25 ms --release).
    const N_BENCH: u64 = 50_000;
    const HORIZON_TICKS: u64 = 8_192;
    let mut bench_rng = 0x517C_C1B7_2722_0A95_u64;
    let bench_events: Vec<SimEvent> = (0..N_BENCH)
        .map(|seq| {
            bench_rng = bench_rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            let t = if seq % 8 == 0 {
                4_096 + (bench_rng % 4_096)
            } else {
                bench_rng % 4_096
            };
            SimEvent {
                tick: t,
                seq,
                agent: AgentId((seq % 4_096) as u32),
                kind: SimEventKind::PeriodicNeedsUpdate,
            }
        })
        .collect();

    let rounds = if cfg!(not(debug_assertions)) {
        3_usize
    } else {
        1_usize
    };
    let mut best_wheel_ms = f64::INFINITY;
    for _ in 0..rounds {
        let t0 = Instant::now();
        let mut w = SimEventWheel::new();
        for &ev in &bench_events {
            w.push(Reverse(ev));
        }
        let mut due = Vec::with_capacity(128);
        let mut fired = 0_u64;
        let mut prev_key = (0_u64, 0_u64);
        for tk in 0..HORIZON_TICKS {
            w.drain_due_sorted(tk, &mut due);
            for ev in &due {
                let key = (ev.tick, ev.seq);
                assert!(key >= prev_key, "non-monotonic event order in 50k drain");
                prev_key = key;
            }
            fired += due.len() as u64;
        }
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        assert_eq!(fired, N_BENCH);
        assert!(w.is_empty());
        best_wheel_ms = best_wheel_ms.min(ms);
    }

    let t_heap = Instant::now();
    let mut ref_heap: BinaryHeap<Reverse<SimEvent>> = BinaryHeap::with_capacity(N_BENCH as usize);
    for &ev in &bench_events {
        ref_heap.push(Reverse(ev));
    }
    let mut heap_fired = 0_u64;
    for tk in 0..HORIZON_TICKS {
        while let Some(&Reverse(ev)) = ref_heap.peek() {
            if ev.tick > tk {
                break;
            }
            ref_heap.pop();
            heap_fired += 1;
        }
    }
    let heap_ms = t_heap.elapsed().as_secs_f64() * 1e3;
    assert_eq!(heap_fired, N_BENCH);
    let speedup = heap_ms / best_wheel_ms.max(1e-9);

    let roofline_pass = if cfg!(not(debug_assertions)) {
        best_wheel_ms < 25.0
    } else {
        best_wheel_ms.is_finite()
    };

    emit_t2_metric("sim_event_wheel_parity_events", 10_000, "events", true);
    emit_t2_metric(
        "sim_event_wheel_50k_drain_ms",
        format!("{best_wheel_ms:.3}"),
        "ms",
        roofline_pass,
    );
    emit_t2_metric(
        "sim_event_wheel_speedup_vs_heap",
        format!("{speedup:.2}"),
        "x",
        true,
    );

    assert!(
        roofline_pass,
        "release SimEventWheel 50k drain exceeded 25.0 ms ceiling: {best_wheel_ms:.3} ms"
    );
}

#[test]
fn t2_p19_survey_12_of_12_balanced_and_p7_wirecost_shards() {
    let cache_dir = std::env::temp_dir().join("sl_v300_atlas_cache");
    let world =
        RegionalWorld::load_or_build_cached_in(42, PCG_V2_REGION_GENERATOR_VERSION, &cache_dir)
            .expect("build/load Seed 42 v300 RegionalWorld");

    let params = PseudoSurveyParams::inferred_from_regional_world(&world);
    let dataset = OntologicalSurveySynthesizer::synthesize(&params);
    assert!(
        dataset.contract_audit.is_clean(),
        "P19 Seed 42 contract audit failed: {:?}",
        dataset.contract_audit.violations
    );
    assert!(
        dataset.verify_signature(),
        "P19 Seed 42 SLSURV01 signature failed"
    );

    let report = evaluate_survey_vs_realized_pcg(&dataset, &world);
    let balanced = report
        .category_comparisons
        .iter()
        .filter(|c| c.status == RealizationBalanceStatus::Balanced)
        .count();
    let recs = report.tuning_recommendations.len();
    let overall_fit = report.overall_fit_score_01;

    let plan = dataset.optimize_p7_commute_shards(16);
    assert!(
        plan.verify_integrity(),
        "P7 WireCostShardPlan integrity check failed"
    );
    let wire_cut_pct = plan.wire_cost_cut_pct * 100.0;
    let morton_cut_pct = plan.morton_cut_pct * 100.0;
    let fit_pass = overall_fit >= 0.90;
    let balanced_pass = balanced == 12;
    let recs_pass = recs == 0;
    let wire_pass = plan.wire_cost_cut_pct < 0.20;
    let compactness_pass = plan.cauchy_mean_width_total <= plan.isoperimetric_floor * 1.12;

    emit_t2_metric(
        "p19_seed42_overall_fit",
        format!("{overall_fit:.4}"),
        "ratio",
        fit_pass,
    );
    emit_t2_metric(
        "p19_seed42_balanced_families",
        balanced,
        "families",
        balanced_pass,
    );
    emit_t2_metric("p19_seed42_tuning_recs", recs, "count", recs_pass);
    emit_t2_metric(
        "p7_seed42_wire_cost_cut_pct",
        format!("{wire_cut_pct:.2}"),
        "pct",
        wire_pass,
    );
    emit_t2_metric(
        "p7_seed42_morton_cut_pct",
        format!("{morton_cut_pct:.2}"),
        "pct",
        true,
    );
    emit_t2_metric(
        "p7_seed42_cut_reduction_vs_morton",
        format!("{:.2}", plan.cut_reduction_vs_morton),
        "x",
        plan.wire_cost_cut_pct < plan.morton_cut_pct,
    );

    assert!(
        fit_pass,
        "Seed 42 P19 overall_fit_score_01 {overall_fit:.4} < 0.90"
    );
    assert!(
        balanced_pass,
        "Seed 42 P19 balanced families {balanced}/12 != 12"
    );
    assert!(
        recs_pass,
        "Seed 42 P19 tuning_recommendations {recs} != 0: {:?}",
        report.tuning_recommendations
    );
    assert!(
        wire_pass,
        "Seed 42 P7 wire_cost_cut_pct {wire_cut_pct:.2}% >= 20.0%"
    );
    assert!(
        compactness_pass,
        "Seed 42 P7 Cauchy mean-width {:.3} > 1.12x isoperimetric floor {:.3}",
        plan.cauchy_mean_width_total,
        plan.isoperimetric_floor * 1.12
    );
}
