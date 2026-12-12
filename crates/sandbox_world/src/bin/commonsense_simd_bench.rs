//! Sidekick zero-dep micro-benchmark comparing scalar, SoA, branchless mask, AVX2, and AVX-512BW
//! kernels on `sandbox_world`'s highest-frequency integer/bitmask hot paths.
//!
//! Every SIMD kernel is runtime-dispatched via `is_x86_feature_detected!` and checked for strict
//! bit-exact parity against its scalar reference before timing.
#![warn(clippy::unwrap_used)]

use sandbox_world::{
    commonsense::{
        ALL_ITEMS, ActionClass, EvalInput, GarmentTraits, ObjectTraits, SpaceTraits,
        default_diagram, flag_bits,
    },
    needs::{NeedDeltas, NeedsPacked},
    routines::atomic::ClothingState,
};
use std::{hint::black_box, time::Instant};

fn median_ns(rounds: usize, mut f: impl FnMut()) -> f64 {
    for _ in 0..2 {
        f();
    }
    let mut times = Vec::with_capacity(rounds);
    for _ in 0..rounds {
        let t0 = Instant::now();
        f();
        times.push(t0.elapsed().as_nanos() as f64);
    }
    times.sort_by(f64::total_cmp);
    times[rounds / 2]
}

// ---------------------------------------------------------------------------
// 1. Batch conjunctive bitmask predicate kernel (8 pure-bitmask rules x N tuples)
// ---------------------------------------------------------------------------
struct MaskRuleCols {
    req_obj: [u64; 8],
    forbid_obj: [u64; 8],
    req_sp: [u64; 8],
    forbid_sp: [u64; 8],
    req_gm: [u64; 8],
    forbid_gm: [u64; 8],
    req_fl: [u64; 8],
    forbid_fl: [u64; 8],
}

fn sample_mask_rules() -> MaskRuleCols {
    let mut r = MaskRuleCols {
        req_obj: [0; 8],
        forbid_obj: [0; 8],
        req_sp: [0; 8],
        forbid_sp: [0; 8],
        req_gm: [0; 8],
        forbid_gm: [0; 8],
        req_fl: [0; 8],
        forbid_fl: [0; 8],
    };
    // H01 exposed moisture-sensitive media
    r.req_obj[0] = ObjectTraits::MOISTURE_SENSITIVE;
    r.forbid_obj[0] = ObjectTraits::RAIN_SHIELD;
    r.forbid_sp[0] = SpaceTraits::OVERHEAD_SHELTER;
    r.req_fl[0] = u64::from(flag_bits::WEATHER_PRECIPITATING);
    // H04 private enclosure exclusion
    r.req_sp[1] = SpaceTraits::PRIVATE_ENCLOSURE;
    r.req_fl[1] = u64::from(flag_bits::SPACE_OCCUPIED_BY_OTHER);
    // H11 stationary while moving
    r.req_fl[2] = u64::from(flag_bits::ACTION_IS_STATIONARY | flag_bits::ACTOR_MOVING);
    // H14 two-handed carry vs handheld media
    r.req_obj[3] = ObjectTraits::REQUIRES_TWO_HANDS | ObjectTraits::MOISTURE_SENSITIVE;
    r.req_fl[3] = u64::from(flag_bits::ACTOR_HAS_MEDIA);
    // H15 athletic workout outside athletic/home venue
    r.req_gm[4] = u64::from(GarmentTraits::ATHLETIC_FLEX);
    r.req_sp[4] = SpaceTraits::ENCLOSED_INDOOR;
    r.forbid_sp[4] = SpaceTraits::ATHLETIC_VENUE | SpaceTraits::HOME_DWELLING;
    // S01 outdoor sleepwear
    r.req_gm[5] = u64::from(GarmentTraits::SLEEPWEAR);
    r.forbid_sp[5] = SpaceTraits::ENCLOSED_INDOOR;
    // S04 quiet venue noise
    r.req_sp[6] = SpaceTraits::QUIET_NORM;
    r.req_obj[6] = ObjectTraits::NOISE_EMITTING;
    // S07 sheltered seated media
    r.req_sp[7] = SpaceTraits::OVERHEAD_SHELTER;
    r.req_fl[7] = u64::from(flag_bits::ACTOR_HAS_MEDIA | flag_bits::ACTOR_SEATED);
    r
}

struct TupleSoa {
    obj: Vec<u64>,
    sp: Vec<u64>,
    gm: Vec<u64>,
    fl: Vec<u64>,
}

fn eval_masks_scalar(t: &TupleSoa, r: &MaskRuleCols, out: &mut [u8]) {
    for (i, slot) in out.iter_mut().enumerate().take(t.obj.len()) {
        let obj = t.obj[i];
        let sp = t.sp[i];
        let gm = t.gm[i];
        let fl = t.fl[i];
        let mut mask = 0u8;
        for k in 0..8 {
            let hit = ((obj & r.req_obj[k]) == r.req_obj[k])
                & ((obj & r.forbid_obj[k]) == 0)
                & ((sp & r.req_sp[k]) == r.req_sp[k])
                & ((sp & r.forbid_sp[k]) == 0)
                & ((gm & r.req_gm[k]) == r.req_gm[k])
                & ((gm & r.forbid_gm[k]) == 0)
                & ((fl & r.req_fl[k]) == r.req_fl[k])
                & ((fl & r.forbid_fl[k]) == 0);
            mask |= u8::from(hit) << k;
        }
        *slot = mask;
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn eval_masks_avx2(t: &TupleSoa, r: &MaskRuleCols, out: &mut [u8]) {
    use std::arch::x86_64::*;
    let zero = _mm256_setzero_si256();
    let n = t.obj.len();
    let mut i = 0;
    while i + 4 <= n {
        let obj = unsafe { _mm256_loadu_si256(t.obj.as_ptr().add(i).cast()) };
        let sp = unsafe { _mm256_loadu_si256(t.sp.as_ptr().add(i).cast()) };
        let gm = unsafe { _mm256_loadu_si256(t.gm.as_ptr().add(i).cast()) };
        let fl = unsafe { _mm256_loadu_si256(t.fl.as_ptr().add(i).cast()) };
        let mut m0 = 0u8;
        let mut m1 = 0u8;
        let mut m2 = 0u8;
        let mut m3 = 0u8;
        for k in 0..8 {
            let ro = _mm256_set1_epi64x(r.req_obj[k] as i64);
            let fo = _mm256_set1_epi64x(r.forbid_obj[k] as i64);
            let rs = _mm256_set1_epi64x(r.req_sp[k] as i64);
            let fs = _mm256_set1_epi64x(r.forbid_sp[k] as i64);
            let rg = _mm256_set1_epi64x(r.req_gm[k] as i64);
            let fg = _mm256_set1_epi64x(r.forbid_gm[k] as i64);
            let rf = _mm256_set1_epi64x(r.req_fl[k] as i64);
            let ff = _mm256_set1_epi64x(r.forbid_fl[k] as i64);
            let bad = _mm256_or_si256(
                _mm256_or_si256(_mm256_andnot_si256(obj, ro), _mm256_and_si256(obj, fo)),
                _mm256_or_si256(_mm256_andnot_si256(sp, rs), _mm256_and_si256(sp, fs)),
            );
            let bad2 = _mm256_or_si256(
                _mm256_or_si256(_mm256_andnot_si256(gm, rg), _mm256_and_si256(gm, fg)),
                _mm256_or_si256(_mm256_andnot_si256(fl, rf), _mm256_and_si256(fl, ff)),
            );
            let eq = _mm256_cmpeq_epi64(_mm256_or_si256(bad, bad2), zero);
            let bits = _mm256_movemask_pd(_mm256_castsi256_pd(eq)) as u8;
            m0 |= (bits & 1) << k;
            m1 |= ((bits >> 1) & 1) << k;
            m2 |= ((bits >> 2) & 1) << k;
            m3 |= ((bits >> 3) & 1) << k;
        }
        out[i] = m0;
        out[i + 1] = m1;
        out[i + 2] = m2;
        out[i + 3] = m3;
        i += 4;
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx512f")]
unsafe fn eval_masks_avx512(t: &TupleSoa, r: &MaskRuleCols, out: &mut [u8]) {
    use std::arch::x86_64::*;
    let zero = _mm512_setzero_si512();
    let n = t.obj.len();
    let mut i = 0;
    while i + 8 <= n {
        let obj = unsafe { _mm512_loadu_si512(t.obj.as_ptr().add(i).cast()) };
        let sp = unsafe { _mm512_loadu_si512(t.sp.as_ptr().add(i).cast()) };
        let gm = unsafe { _mm512_loadu_si512(t.gm.as_ptr().add(i).cast()) };
        let fl = unsafe { _mm512_loadu_si512(t.fl.as_ptr().add(i).cast()) };
        let mut acc = [0u8; 8];
        for k in 0..8 {
            let ro = _mm512_set1_epi64(r.req_obj[k] as i64);
            let fo = _mm512_set1_epi64(r.forbid_obj[k] as i64);
            let rs = _mm512_set1_epi64(r.req_sp[k] as i64);
            let fs = _mm512_set1_epi64(r.forbid_sp[k] as i64);
            let rg = _mm512_set1_epi64(r.req_gm[k] as i64);
            let fg = _mm512_set1_epi64(r.forbid_gm[k] as i64);
            let rf = _mm512_set1_epi64(r.req_fl[k] as i64);
            let ff = _mm512_set1_epi64(r.forbid_fl[k] as i64);
            let b1 = _mm512_or_si512(
                _mm512_or_si512(_mm512_andnot_si512(obj, ro), _mm512_and_si512(obj, fo)),
                _mm512_or_si512(_mm512_andnot_si512(sp, rs), _mm512_and_si512(sp, fs)),
            );
            let b2 = _mm512_or_si512(
                _mm512_or_si512(_mm512_andnot_si512(gm, rg), _mm512_and_si512(gm, fg)),
                _mm512_or_si512(_mm512_andnot_si512(fl, rf), _mm512_and_si512(fl, ff)),
            );
            let bits = _mm512_cmpeq_epi64_mask(_mm512_or_si512(b1, b2), zero);
            for (lane, slot) in acc.iter_mut().enumerate() {
                *slot |= ((bits >> lane) & 1) << k;
            }
        }
        out[i..i + 8].copy_from_slice(&acc);
        i += 8;
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx512f")]
unsafe fn eval_masks_avx512_rulemajor(
    t: &TupleSoa,
    r: &MaskRuleCols,
    out_rules: &mut [Vec<u8>; 8],
) {
    use std::arch::x86_64::*;
    let zero = _mm512_setzero_si512();
    let n = t.obj.len();
    let mut i = 0;
    let mut byte_idx = 0;
    while i + 8 <= n {
        let obj = unsafe { _mm512_loadu_si512(t.obj.as_ptr().add(i).cast()) };
        let sp = unsafe { _mm512_loadu_si512(t.sp.as_ptr().add(i).cast()) };
        let gm = unsafe { _mm512_loadu_si512(t.gm.as_ptr().add(i).cast()) };
        let fl = unsafe { _mm512_loadu_si512(t.fl.as_ptr().add(i).cast()) };
        for (k, dst_rule) in out_rules.iter_mut().enumerate() {
            let ro = _mm512_set1_epi64(r.req_obj[k] as i64);
            let fo = _mm512_set1_epi64(r.forbid_obj[k] as i64);
            let rs = _mm512_set1_epi64(r.req_sp[k] as i64);
            let fs = _mm512_set1_epi64(r.forbid_sp[k] as i64);
            let rg = _mm512_set1_epi64(r.req_gm[k] as i64);
            let fg = _mm512_set1_epi64(r.forbid_gm[k] as i64);
            let rf = _mm512_set1_epi64(r.req_fl[k] as i64);
            let ff = _mm512_set1_epi64(r.forbid_fl[k] as i64);
            let b1 = _mm512_or_si512(
                _mm512_or_si512(_mm512_andnot_si512(obj, ro), _mm512_and_si512(obj, fo)),
                _mm512_or_si512(_mm512_andnot_si512(sp, rs), _mm512_and_si512(sp, fs)),
            );
            let b2 = _mm512_or_si512(
                _mm512_or_si512(_mm512_andnot_si512(gm, rg), _mm512_and_si512(gm, fg)),
                _mm512_or_si512(_mm512_andnot_si512(fl, rf), _mm512_and_si512(fl, ff)),
            );
            dst_rule[byte_idx] = _mm512_cmpeq_epi64_mask(_mm512_or_si512(b1, b2), zero);
        }
        i += 8;
        byte_idx += 1;
    }
}

// ---------------------------------------------------------------------------
// 2. Batch `NeedsPacked` saturating tick (clamped 0..=100 matching `NeedsPacked::apply`)
// ---------------------------------------------------------------------------
struct NeedsSoa {
    cols: [Vec<u8>; 8],
}

fn split_deltas(d: NeedDeltas) -> ([u8; 8], [u8; 8]) {
    let raw = [
        d.hunger, d.thirst, d.fatigue, d.warmth, d.hygiene, d.health, d.stress, d.morale,
    ];
    let mut add = [0u8; 8];
    let mut sub = [0u8; 8];
    for i in 0..8 {
        if raw[i] >= 0 {
            add[i] = raw[i] as u8;
        } else {
            sub[i] = raw[i].unsigned_abs();
        }
    }
    (add, sub)
}

fn tick_needs_aos(agents: &mut [NeedsPacked], d: NeedDeltas) {
    for a in agents {
        a.apply(d);
    }
}

fn tick_needs_soa_scalar(soa: &mut NeedsSoa, add: [u8; 8], sub: [u8; 8]) {
    for c in 0..8 {
        let a = add[c];
        let s = sub[c];
        for v in &mut soa.cols[c] {
            *v = v.saturating_add(a).saturating_sub(s).min(100);
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn tick_needs_soa_avx2(soa: &mut NeedsSoa, add: [u8; 8], sub: [u8; 8]) {
    use std::arch::x86_64::*;
    let cap = _mm256_set1_epi8(100);
    for c in 0..8 {
        let va = _mm256_set1_epi8(add[c] as i8);
        let vs = _mm256_set1_epi8(sub[c] as i8);
        let col = &mut soa.cols[c];
        let mut i = 0;
        while i + 32 <= col.len() {
            let ptr = unsafe { col.as_mut_ptr().add(i) };
            let cur = unsafe { _mm256_loadu_si256(ptr.cast()) };
            let next = _mm256_min_epu8(_mm256_subs_epu8(_mm256_adds_epu8(cur, va), vs), cap);
            unsafe { _mm256_storeu_si256(ptr.cast(), next) };
            i += 32;
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx512bw")]
unsafe fn tick_needs_soa_avx512(soa: &mut NeedsSoa, add: [u8; 8], sub: [u8; 8]) {
    use std::arch::x86_64::*;
    let cap = _mm512_set1_epi8(100);
    for c in 0..8 {
        let va = _mm512_set1_epi8(add[c] as i8);
        let vs = _mm512_set1_epi8(sub[c] as i8);
        let col = &mut soa.cols[c];
        let mut i = 0;
        while i + 64 <= col.len() {
            let ptr = unsafe { col.as_mut_ptr().add(i) };
            let cur = unsafe { _mm512_loadu_si512(ptr.cast()) };
            let next = _mm512_min_epu8(_mm512_subs_epu8(_mm512_adds_epu8(cur, va), vs), cap);
            unsafe { _mm512_storeu_si512(ptr.cast(), next) };
            i += 64;
        }
    }
}

fn main() {
    #[cfg(target_arch = "x86_64")]
    let (has_avx2, has_avx512f, has_avx512bw) = (
        std::is_x86_feature_detected!("avx2"),
        std::is_x86_feature_detected!("avx512f"),
        std::is_x86_feature_detected!("avx512bw"),
    );
    #[cfg(not(target_arch = "x86_64"))]
    let (has_avx2, has_avx512f, has_avx512bw) = (false, false, false);

    println!(
        "CPU_FEATURES avx2={has_avx2} avx512f={has_avx512f} avx512bw={has_avx512bw} items={}",
        ALL_ITEMS.len()
    );

    let diagram = default_diagram();
    let fast_ax = diagram
        .hard_axioms
        .iter()
        .filter(|a| a.fast_forbid.is_some())
        .count();
    let fast_cl = diagram
        .soft_clauses
        .iter()
        .filter(|c| c.fast_when.is_some())
        .count();
    println!(
        "PACK hash={:016x} fast_axioms={fast_ax}/{} fast_clauses={fast_cl}/{}",
        diagram.hash_prefix,
        diagram.hard_axioms.len(),
        diagram.soft_clauses.len()
    );

    // Benchmark 1: item_traits lookup
    let n_items = 200_000usize;
    let seq: Vec<_> = (0..n_items)
        .map(|i| ALL_ITEMS[i % ALL_ITEMS.len()])
        .collect();
    let mut ref_sum = 0u64;
    for &it in &seq {
        ref_sum = ref_sum.wrapping_add(diagram.item_traits_legacy(it).0);
    }
    let mut lut_sum = 0u64;
    for &it in &seq {
        lut_sum = lut_sum.wrapping_add(diagram.item_traits(it).0);
    }
    assert_eq!(ref_sum, lut_sum, "item_lut mismatch vs legacy serde lookup");

    let ns_legacy = median_ns(7, || {
        let mut s = 0u64;
        for &it in black_box(&seq) {
            s = s.wrapping_add(diagram.item_traits_legacy(it).0);
        }
        black_box(s);
    });
    let ns_lut = median_ns(7, || {
        let mut s = 0u64;
        for &it in black_box(&seq) {
            s = s.wrapping_add(diagram.item_traits(it).0);
        }
        black_box(s);
    });
    println!(
        "[item_traits x{n_items}] legacy={:.2} ns/op  lut={:.2} ns/op  speedup={:.2}x",
        ns_legacy / n_items as f64,
        ns_lut / n_items as f64,
        ns_legacy / ns_lut.max(1.0)
    );

    // Benchmark 2: Full Commonsense Diagram eval (postfix VM vs FastMaskPred)
    let n_eval = 10_240usize;
    let garments = [
        ClothingState::Sleepwear,
        ClothingState::Everyday,
        ClothingState::WorkUniform,
        ClothingState::Athletic,
        ClothingState::Formal,
        ClothingState::ColdWeather,
    ];
    let actions = [
        ("EatMeal", ActionClass::ConsumeMeal, true),
        ("CommuteTravel", ActionClass::Commute, false),
        ("LeisureActivity", ActionClass::Leisure, false),
        ("Sleep", ActionClass::Rest, true),
        ("TakeShower", ActionClass::Hygiene, true),
        ("ChangeClothes", ActionClass::ChangeClothing, true),
    ];
    let inputs: Vec<EvalInput<'static>> = (0..n_eval)
        .map(|i| {
            let mut x = (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            x ^= x >> 27;
            let (act, cls, stat) = actions[i % actions.len()];
            EvalInput {
                action: act,
                action_class: cls,
                action_is_stationary: stat,
                object_or_media: ObjectTraits(x & 0xFFFF),
                space: SpaceTraits((x >> 16) & 0x00FF_FFFF),
                garment: diagram.garment_traits(garments[i % garments.len()]),
                temp_c_tenths: ((i as i16 * 7) % 360) - 80,
                minute_of_day: ((i * 13) % 1440) as u16,
                weather_precipitating: (x >> 40) & 1 != 0,
                space_occupied_by_other: (x >> 41) & 1 != 0,
                actor_seated: (x >> 42) & 1 != 0,
                actor_lying: (x >> 43) & 1 != 0,
                actor_moving: (x >> 44) & 1 != 0,
                actor_riding: (x >> 45) & 1 != 0,
                actor_on_shift: (x >> 46) & 1 != 0,
                actor_has_media: (x >> 47) & 1 != 0,
                actor_carrying_visible_bag: (x >> 48) & 1 != 0,
                actor_wet: (x >> 49) & 1 != 0,
                emergency_active: (x >> 50) & 7 == 0,
                ..EvalInput::default()
            }
        })
        .collect();
    for inp in &inputs {
        assert_eq!(diagram.evaluate(inp), diagram.evaluate_fast(inp));
    }
    let ns_vm = median_ns(9, || {
        let mut acc = 0i64;
        for inp in black_box(&inputs) {
            let tr = diagram.evaluate(inp);
            acc += i64::from(tr.soft_energy_ml) + i64::from(tr.violated_count);
        }
        black_box(acc);
    });
    let ns_fast = median_ns(9, || {
        let mut acc = 0i64;
        for inp in black_box(&inputs) {
            let tr = diagram.evaluate_fast(inp);
            acc += i64::from(tr.soft_energy_ml) + i64::from(tr.violated_count);
        }
        black_box(acc);
    });
    println!(
        "[diagram_eval x{n_eval}] postfix_vm={:.1} ns/op  fast_mask={:.1} ns/op  speedup={:.2}x",
        ns_vm / n_eval as f64,
        ns_fast / n_eval as f64,
        ns_vm / ns_fast.max(1.0)
    );

    // Benchmark 3: Transposed SoA 8-rule pure bitmask batch (scalar vs AVX2 vs AVX-512F)
    let soa = TupleSoa {
        obj: inputs.iter().map(|i| i.object_or_media.0).collect(),
        sp: inputs.iter().map(|i| i.space.0).collect(),
        gm: inputs.iter().map(|i| u64::from(i.garment.0)).collect(),
        fl: inputs.iter().map(|i| u64::from(i.flag_bits())).collect(),
    };
    let rules = sample_mask_rules();
    let mut out_sc = vec![0u8; n_eval];
    eval_masks_scalar(&soa, &rules, &mut out_sc);
    let ns_m_sc = median_ns(15, || {
        eval_masks_scalar(black_box(&soa), black_box(&rules), black_box(&mut out_sc));
    });
    print!(
        "[mask8_batch x{n_eval}] scalar={:.2} ns/op",
        ns_m_sc / n_eval as f64
    );
    #[cfg(target_arch = "x86_64")]
    if has_avx2 {
        let mut out_a2 = vec![0u8; n_eval];
        unsafe { eval_masks_avx2(&soa, &rules, &mut out_a2) };
        assert_eq!(out_sc, out_a2, "AVX2 mask8 mismatch");
        let ns_a2 = median_ns(15, || unsafe {
            eval_masks_avx2(black_box(&soa), black_box(&rules), black_box(&mut out_a2));
        });
        print!(
            "  avx2={:.2} ns/op ({:.2}x)",
            ns_a2 / n_eval as f64,
            ns_m_sc / ns_a2.max(1.0)
        );
    }
    #[cfg(target_arch = "x86_64")]
    if has_avx512f {
        let mut out_a5 = vec![0u8; n_eval];
        unsafe { eval_masks_avx512(&soa, &rules, &mut out_a5) };
        assert_eq!(out_sc, out_a5, "AVX-512 mask8 mismatch");
        let ns_a5 = median_ns(15, || unsafe {
            eval_masks_avx512(black_box(&soa), black_box(&rules), black_box(&mut out_a5));
        });
        print!(
            "  avx512f={:.2} ns/op ({:.2}x)",
            ns_a5 / n_eval as f64,
            ns_m_sc / ns_a5.max(1.0)
        );
        let mut out_rm: [Vec<u8>; 8] = std::array::from_fn(|_| vec![0u8; n_eval / 8]);
        unsafe { eval_masks_avx512_rulemajor(&soa, &rules, &mut out_rm) };
        for (idx, &expected) in out_sc.iter().enumerate() {
            let mut got = 0u8;
            for (k, col) in out_rm.iter().enumerate() {
                got |= ((col[idx >> 3] >> (idx & 7)) & 1) << k;
            }
            assert_eq!(got, expected, "AVX-512 rule-major mismatch at {idx}");
        }
        let ns_rm = median_ns(15, || unsafe {
            eval_masks_avx512_rulemajor(black_box(&soa), black_box(&rules), black_box(&mut out_rm));
        });
        print!(
            "  avx512f_rulemajor={:.2} ns/op ({:.2}x)",
            ns_rm / n_eval as f64,
            ns_m_sc / ns_rm.max(1.0)
        );
    }
    println!();

    // Benchmark 4: NeedsPacked saturating circadian tick (10,240 and 102,400 residents)
    let delta = NeedDeltas {
        hunger: 2,
        thirst: 3,
        fatigue: 1,
        warmth: -1,
        hygiene: -1,
        health: 0,
        stress: 1,
        morale: -2,
    };
    let (add, sub) = split_deltas(delta);
    for n_agents in [10_240usize, 102_400usize] {
        let base: Vec<NeedsPacked> = (0..n_agents)
            .map(|i| NeedsPacked {
                hunger: (i % 97) as u8,
                thirst: ((i * 3) % 97) as u8,
                fatigue: ((i * 5) % 97) as u8,
                warmth: ((i * 7) % 97) as u8,
                hygiene: ((i * 11) % 97) as u8,
                health: ((i * 13) % 97) as u8,
                stress: ((i * 17) % 97) as u8,
                morale: ((i * 19) % 97) as u8,
            })
            .collect();
        let make_soa = || NeedsSoa {
            cols: [
                base.iter().map(|a| a.hunger).collect(),
                base.iter().map(|a| a.thirst).collect(),
                base.iter().map(|a| a.fatigue).collect(),
                base.iter().map(|a| a.warmth).collect(),
                base.iter().map(|a| a.hygiene).collect(),
                base.iter().map(|a| a.health).collect(),
                base.iter().map(|a| a.stress).collect(),
                base.iter().map(|a| a.morale).collect(),
            ],
        };
        let mut aos_ref = base.clone();
        tick_needs_aos(&mut aos_ref, delta);
        let mut soa_ref = make_soa();
        tick_needs_soa_scalar(&mut soa_ref, add, sub);
        for (i, row) in aos_ref.iter().enumerate().take(n_agents) {
            assert_eq!(row.hunger, soa_ref.cols[0][i]);
            assert_eq!(row.warmth, soa_ref.cols[3][i]);
            assert_eq!(row.morale, soa_ref.cols[7][i]);
        }

        let mut aos = base.clone();
        let ns_aos = median_ns(15, || {
            tick_needs_aos(black_box(&mut aos), black_box(delta));
        });
        let mut soa_s = make_soa();
        let ns_soa = median_ns(15, || {
            tick_needs_soa_scalar(black_box(&mut soa_s), black_box(add), black_box(sub));
        });
        print!(
            "[needs_tick x{n_agents}] aos={:.1} us  soa_scalar={:.1} us ({:.2}x vs aos)",
            ns_aos / 1_000.0,
            ns_soa / 1_000.0,
            ns_aos / ns_soa.max(1.0)
        );
        #[cfg(target_arch = "x86_64")]
        if has_avx2 {
            let mut soa_chk = make_soa();
            unsafe { tick_needs_soa_avx2(&mut soa_chk, add, sub) };
            assert_eq!(soa_ref.cols, soa_chk.cols, "AVX2 needs_tick mismatch");
            let ns_a2 = median_ns(15, || unsafe {
                tick_needs_soa_avx2(black_box(&mut soa_chk), black_box(add), black_box(sub));
            });
            print!(
                "  avx2={:.1} us ({:.2}x vs aos)",
                ns_a2 / 1_000.0,
                ns_aos / ns_a2.max(1.0)
            );
        }
        #[cfg(target_arch = "x86_64")]
        if has_avx512bw {
            let mut soa_chk = make_soa();
            unsafe { tick_needs_soa_avx512(&mut soa_chk, add, sub) };
            assert_eq!(soa_ref.cols, soa_chk.cols, "AVX-512BW needs_tick mismatch");
            let ns_a5 = median_ns(15, || unsafe {
                tick_needs_soa_avx512(black_box(&mut soa_chk), black_box(add), black_box(sub));
            });
            print!(
                "  avx512bw={:.1} us ({:.2}x vs aos)",
                ns_a5 / 1_000.0,
                ns_aos / ns_a5.max(1.0)
            );
        }
        println!();
    }

    // Benchmark 5: Regional tier hysteresis classification (exact i64 dist^2, 10,240 & 102,400 residents)
    bench_tier_ring_classify(has_avx2, has_avx512f);

    // Benchmark 6: Chunk 24x24 (576-tile) spatial mask andnot (BTreeSet vs [u64; 9] scalar vs AVX2 vs AVX-512F)
    bench_chunk_bitset_mask(has_avx2, has_avx512f);
}

#[derive(Clone, Copy)]
struct KinAos {
    pos_x: i32,
    pos_y: i32,
    _pad: [i32; 4],
    tier: u8,
    flags: u8,
}

#[inline(always)]
fn classify_one(old: u8, dist_sq: i64) -> u8 {
    const T0_IN: i64 = 110 * 110;
    const T0_OUT: i64 = 135 * 135;
    const T1_IN: i64 = 600 * 600;
    const T1_OUT: i64 = 650 * 650;
    match old {
        0 => {
            if dist_sq > T1_OUT {
                2
            } else if dist_sq > T0_OUT {
                1
            } else {
                0
            }
        }
        1 => {
            if dist_sq < T0_IN {
                0
            } else if dist_sq > T1_OUT {
                2
            } else {
                1
            }
        }
        _ => {
            if dist_sq < T0_IN {
                0
            } else if dist_sq <= T1_IN {
                1
            } else {
                2
            }
        }
    }
}

fn tier_ring_aos(rows: &[KinAos], fx: i32, fy: i32, out: &mut [u8]) {
    for (r, dst) in rows.iter().zip(out.iter_mut()) {
        if r.flags == 0 {
            *dst = r.tier;
            continue;
        }
        let dx = i64::from(r.pos_x) - i64::from(fx);
        let dy = i64::from(r.pos_y) - i64::from(fy);
        *dst = classify_one(r.tier, dx * dx + dy * dy);
    }
}

fn tier_ring_soa_scalar(xs: &[i32], ys: &[i32], old: &[u8], fx: i32, fy: i32, out: &mut [u8]) {
    for (((&x, &y), &cur), dst) in xs.iter().zip(ys).zip(old).zip(out.iter_mut()) {
        let dx = i64::from(x) - i64::from(fx);
        let dy = i64::from(y) - i64::from(fy);
        *dst = classify_one(cur, dx * dx + dy * dy);
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx512f,avx512dq")]
unsafe fn tier_ring_soa_avx512(
    xs: &[i32],
    ys: &[i32],
    old: &[u8],
    fx: i32,
    fy: i32,
    out: &mut [u8],
) {
    use std::arch::x86_64::*;
    let vfx = _mm512_set1_epi64(i64::from(fx));
    let vfy = _mm512_set1_epi64(i64::from(fy));
    let t0_in = _mm512_set1_epi64(110 * 110);
    let t0_out = _mm512_set1_epi64(135 * 135);
    let t1_in = _mm512_set1_epi64(600 * 600);
    let t1_out = _mm512_set1_epi64(650 * 650);
    let n = xs.len();
    let chunks = n / 8;
    for c in 0..chunks {
        let base = c * 8;
        let vx = unsafe { _mm512_cvtepi32_epi64(_mm256_loadu_si256(xs.as_ptr().add(base).cast())) };
        let vy = unsafe { _mm512_cvtepi32_epi64(_mm256_loadu_si256(ys.as_ptr().add(base).cast())) };
        let dx = _mm512_sub_epi64(vx, vfx);
        let dy = _mm512_sub_epi64(vy, vfy);
        let d2 = _mm512_add_epi64(_mm512_mullo_epi64(dx, dx), _mm512_mullo_epi64(dy, dy));
        let m_lt_t0i = _mm512_cmplt_epi64_mask(d2, t0_in);
        let m_gt_t0o = _mm512_cmpgt_epi64_mask(d2, t0_out);
        let m_le_t1i = _mm512_cmple_epi64_mask(d2, t1_in);
        let m_gt_t1o = _mm512_cmpgt_epi64_mask(d2, t1_out);
        let mut cur = [0u8; 8];
        cur.copy_from_slice(&old[base..base + 8]);
        for (lane, slot) in cur.iter_mut().enumerate() {
            let bit = 1u8 << lane;
            let nxt = match *slot {
                0 => u8::from((m_gt_t0o & bit) != 0) + u8::from((m_gt_t1o & bit) != 0),
                1 => {
                    if (m_lt_t0i & bit) != 0 {
                        0
                    } else if (m_gt_t1o & bit) != 0 {
                        2
                    } else {
                        1
                    }
                }
                _ => {
                    if (m_lt_t0i & bit) != 0 {
                        0
                    } else if (m_le_t1i & bit) != 0 {
                        1
                    } else {
                        2
                    }
                }
            };
            *slot = nxt;
        }
        out[base..base + 8].copy_from_slice(&cur);
    }
}

fn bench_tier_ring_classify(_has_avx2: bool, has_avx512f: bool) {
    let fx = 12_345;
    let fy = -54_321;
    for n in [10_240usize, 102_400usize] {
        let mut state = 0x9e37_79b9_7f4a_7c15u64 ^ n as u64;
        let mut next_u32 = || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            (state.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 32) as i32
        };
        let mut aos = Vec::with_capacity(n);
        let mut xs = Vec::with_capacity(n);
        let mut ys = Vec::with_capacity(n);
        let mut old = Vec::with_capacity(n);
        for i in 0..n {
            let x = fx + (next_u32() % 1_600);
            let y = fy + (next_u32() % 1_600);
            let t = (i % 3) as u8;
            aos.push(KinAos {
                pos_x: x,
                pos_y: y,
                _pad: [0; 4],
                tier: t,
                flags: 1,
            });
            xs.push(x);
            ys.push(y);
            old.push(t);
        }
        let mut out_aos = vec![0u8; n];
        let mut out_soa = vec![0u8; n];
        tier_ring_aos(&aos, fx, fy, &mut out_aos);
        tier_ring_soa_scalar(&xs, &ys, &old, fx, fy, &mut out_soa);
        assert_eq!(out_aos, out_soa, "tier_ring SoA scalar mismatch");
        let ns_aos = median_ns(15, || {
            tier_ring_aos(black_box(&aos), fx, fy, black_box(&mut out_aos));
        });
        let ns_soa = median_ns(15, || {
            tier_ring_soa_scalar(
                black_box(&xs),
                black_box(&ys),
                black_box(&old),
                fx,
                fy,
                black_box(&mut out_soa),
            );
        });
        print!(
            "[tier_ring x{n}] aos={:.1} us  soa_scalar={:.1} us ({:.2}x vs aos)",
            ns_aos / 1_000.0,
            ns_soa / 1_000.0,
            ns_aos / ns_soa.max(1.0)
        );
        #[cfg(target_arch = "x86_64")]
        if has_avx512f && is_x86_feature_detected!("avx512dq") {
            let mut out_a5 = vec![0u8; n];
            unsafe { tier_ring_soa_avx512(&xs, &ys, &old, fx, fy, &mut out_a5) };
            assert_eq!(out_aos, out_a5, "tier_ring AVX-512 mismatch");
            let ns_a5 = median_ns(15, || unsafe {
                tier_ring_soa_avx512(
                    black_box(&xs),
                    black_box(&ys),
                    black_box(&old),
                    fx,
                    fy,
                    black_box(&mut out_a5),
                );
            });
            print!(
                "  avx512dq={:.1} us ({:.2}x vs aos)",
                ns_a5 / 1_000.0,
                ns_aos / ns_a5.max(1.0)
            );
        }
        println!();
    }
}

fn chunk_mask_scalar(cand: &[[u64; 9]], block: &[[u64; 9]], out: &mut [[u64; 9]]) {
    for ((c, b), d) in cand.iter().zip(block).zip(out.iter_mut()) {
        for i in 0..9 {
            d[i] = c[i] & !b[i];
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn chunk_mask_avx2(cand: &[[u64; 9]], block: &[[u64; 9]], out: &mut [[u64; 9]]) {
    use std::arch::x86_64::*;
    for ((c, b), d) in cand.iter().zip(block).zip(out.iter_mut()) {
        unsafe {
            let c0 = _mm256_loadu_si256(c.as_ptr().cast());
            let b0 = _mm256_loadu_si256(b.as_ptr().cast());
            _mm256_storeu_si256(d.as_mut_ptr().cast(), _mm256_andnot_si256(b0, c0));
            let c1 = _mm256_loadu_si256(c.as_ptr().add(4).cast());
            let b1 = _mm256_loadu_si256(b.as_ptr().add(4).cast());
            _mm256_storeu_si256(d.as_mut_ptr().add(4).cast(), _mm256_andnot_si256(b1, c1));
        }
        d[8] = c[8] & !b[8];
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx512f")]
unsafe fn chunk_mask_avx512(cand: &[[u64; 9]], block: &[[u64; 9]], out: &mut [[u64; 9]]) {
    use std::arch::x86_64::*;
    for ((c, b), d) in cand.iter().zip(block).zip(out.iter_mut()) {
        unsafe {
            let c0 = _mm512_loadu_si512(c.as_ptr().cast());
            let b0 = _mm512_loadu_si512(b.as_ptr().cast());
            _mm512_storeu_si512(d.as_mut_ptr().cast(), _mm512_andnot_si512(b0, c0));
        }
        d[8] = c[8] & !b[8];
    }
}

fn bench_chunk_bitset_mask(has_avx2: bool, has_avx512f: bool) {
    use std::collections::BTreeSet;
    let n_chunks = 1_000usize;
    let mut state = 0x51a7_cafe_1234_9876u64;
    let mut next_u64 = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        state
    };
    let mut cand = vec![[0u64; 9]; n_chunks];
    let mut block = vec![[0u64; 9]; n_chunks];
    let mut cand_sets: Vec<Vec<u16>> = Vec::with_capacity(n_chunks);
    let mut block_sets: Vec<BTreeSet<u16>> = Vec::with_capacity(n_chunks);
    for ch in 0..n_chunks {
        let mut cv = Vec::new();
        let mut bs = BTreeSet::new();
        for w in 0..9 {
            let cw = next_u64() & next_u64();
            let bw = next_u64() & next_u64();
            cand[ch][w] = cw;
            block[ch][w] = bw;
            for bit in 0..64u16 {
                let idx = (w as u16) * 64 + bit;
                if (cw >> bit) & 1 != 0 {
                    cv.push(idx);
                }
                if (bw >> bit) & 1 != 0 {
                    bs.insert(idx);
                }
            }
        }
        cand_sets.push(cv);
        block_sets.push(bs);
    }
    let mut expected_pop = 0u64;
    let ns_btree = median_ns(9, || {
        let mut kept = 0u64;
        for (cv, bs) in black_box(&cand_sets).iter().zip(black_box(&block_sets)) {
            for idx in cv {
                if !bs.contains(idx) {
                    kept += 1;
                }
            }
        }
        expected_pop = kept;
        black_box(kept);
    });
    let mut out_sc = vec![[0u64; 9]; n_chunks];
    chunk_mask_scalar(&cand, &block, &mut out_sc);
    let sc_pop: u64 = out_sc
        .iter()
        .flat_map(|a| a.iter())
        .map(|w| u64::from(w.count_ones()))
        .sum();
    assert_eq!(sc_pop, expected_pop, "scalar bitset mismatch vs BTreeSet");
    let ns_sc = median_ns(15, || {
        chunk_mask_scalar(black_box(&cand), black_box(&block), black_box(&mut out_sc));
    });
    print!(
        "[chunk_bitset_mask x{n_chunks} (576t)] btreeset={:.1} us  u64x9_scalar={:.2} us ({:.1}x vs btree)",
        ns_btree / 1_000.0,
        ns_sc / 1_000.0,
        ns_btree / ns_sc.max(1.0)
    );
    #[cfg(target_arch = "x86_64")]
    if has_avx2 {
        let mut out_a2 = vec![[0u64; 9]; n_chunks];
        unsafe { chunk_mask_avx2(&cand, &block, &mut out_a2) };
        assert_eq!(out_sc, out_a2, "AVX2 chunk_bitset_mask mismatch");
        let ns_a2 = median_ns(15, || unsafe {
            chunk_mask_avx2(black_box(&cand), black_box(&block), black_box(&mut out_a2));
        });
        print!(
            "  avx2={:.2} us ({:.2}x vs scalar)",
            ns_a2 / 1_000.0,
            ns_sc / ns_a2.max(1.0)
        );
    }
    #[cfg(target_arch = "x86_64")]
    if has_avx512f {
        let mut out_a5 = vec![[0u64; 9]; n_chunks];
        unsafe { chunk_mask_avx512(&cand, &block, &mut out_a5) };
        assert_eq!(out_sc, out_a5, "AVX-512F chunk_bitset_mask mismatch");
        let ns_a5 = median_ns(15, || unsafe {
            chunk_mask_avx512(black_box(&cand), black_box(&block), black_box(&mut out_a5));
        });
        print!(
            "  avx512f={:.2} us ({:.2}x vs scalar)",
            ns_a5 / 1_000.0,
            ns_sc / ns_a5.max(1.0)
        );
    }
    println!();
}
