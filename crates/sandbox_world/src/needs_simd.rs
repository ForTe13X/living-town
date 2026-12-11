//! Bit-exact Structure-of-Arrays (SoA) batch `NeedsPacked` updater with runtime SIMD dispatch
//! (`AVX-512BW` 64 lanes/op -> `AVX2` 32 lanes/op -> portable scalar fallback & tail loop).
//!
//! Uses exclusively unsigned saturating 8-bit arithmetic (`vpaddusb` / `vpsubusb` / `vpminub`),
//! matching `NeedsPacked::apply` (`0..=100` clamp) byte-for-byte on every x86-64 and ARM64 CPU.
#![warn(clippy::unwrap_used)]

use crate::needs::{NeedDeltas, NeedsPacked};

/// Contiguous 8-column SoA scratch/storage buffer aligned to `NeedsPacked` field order:
/// `[hunger, thirst, fatigue, warmth, hygiene, health, stress, morale]`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NeedsSoaBatch {
    pub cols: [Vec<u8>; 8],
}

/// Active SIMD dispatch tier selected at runtime on the current host CPU.
pub fn active_isa() -> &'static str {
    #[cfg(target_arch = "x86_64")]
    {
        if std::is_x86_feature_detected!("avx512bw") {
            return "avx512bw";
        }
        if std::is_x86_feature_detected!("avx2") {
            return "avx2";
        }
    }
    "scalar"
}

#[inline]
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

#[inline(always)]
fn apply_col_scalar(col: &mut [u8], add: u8, sub: u8) {
    for v in col {
        *v = v.saturating_add(add).saturating_sub(sub).min(100);
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[inline(never)]
unsafe fn apply_col_avx2(col: &mut [u8], add: u8, sub: u8) {
    use std::arch::x86_64::*;
    let cap = _mm256_set1_epi8(100);
    let va = _mm256_set1_epi8(add as i8);
    let vs = _mm256_set1_epi8(sub as i8);
    let len = col.len();
    let mut i = 0usize;
    while i + 32 <= len {
        let ptr = unsafe { col.as_mut_ptr().add(i) };
        let cur = unsafe { _mm256_loadu_si256(ptr.cast()) };
        let next = _mm256_min_epu8(_mm256_subs_epu8(_mm256_adds_epu8(cur, va), vs), cap);
        unsafe { _mm256_storeu_si256(ptr.cast(), next) };
        i += 32;
    }
    if i < len {
        apply_col_scalar(&mut col[i..], add, sub);
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx512bw")]
#[inline(never)]
unsafe fn apply_col_avx512bw(col: &mut [u8], add: u8, sub: u8) {
    use std::arch::x86_64::*;
    let cap = _mm512_set1_epi8(100);
    let va = _mm512_set1_epi8(add as i8);
    let vs = _mm512_set1_epi8(sub as i8);
    let len = col.len();
    let mut i = 0usize;
    while i + 64 <= len {
        let ptr = unsafe { col.as_mut_ptr().add(i) };
        let cur = unsafe { _mm512_loadu_si512(ptr.cast()) };
        let next = _mm512_min_epu8(_mm512_subs_epu8(_mm512_adds_epu8(cur, va), vs), cap);
        unsafe { _mm512_storeu_si512(ptr.cast(), next) };
        i += 64;
    }
    if i < len {
        apply_col_scalar(&mut col[i..], add, sub);
    }
}

/// Apply `(v.saturating_add(add)).saturating_sub(sub).min(100)` across a contiguous byte column
/// using the widest bit-exact SIMD instruction set supported by the current CPU.
#[inline(never)]
pub fn apply_col_dispatch(col: &mut [u8], add: u8, sub: u8) {
    if (add == 0 && sub == 0) || col.is_empty() {
        return;
    }
    #[cfg(target_arch = "x86_64")]
    {
        if col.len() >= 64 && std::is_x86_feature_detected!("avx512bw") {
            // SAFETY: gated strictly on runtime `avx512bw` CPU feature detection.
            unsafe { apply_col_avx512bw(col, add, sub) };
            return;
        }
        if col.len() >= 32 && std::is_x86_feature_detected!("avx2") {
            // SAFETY: gated strictly on runtime `avx2` CPU feature detection.
            unsafe { apply_col_avx2(col, add, sub) };
            return;
        }
    }
    apply_col_scalar(col, add, sub);
}

impl NeedsSoaBatch {
    pub fn len(&self) -> usize {
        self.cols[0].len()
    }

    pub fn is_empty(&self) -> bool {
        self.cols[0].is_empty()
    }

    pub fn clear(&mut self) {
        for c in &mut self.cols {
            c.clear();
        }
    }

    pub fn reserve(&mut self, additional: usize) {
        for c in &mut self.cols {
            c.reserve(additional);
        }
    }

    /// Populate all 8 contiguous SoA columns from a dense slice of `NeedsPacked`.
    pub fn load_from_packed(&mut self, slice: &[NeedsPacked]) {
        self.clear();
        self.reserve(slice.len());
        for n in slice {
            self.cols[0].push(n.hunger);
            self.cols[1].push(n.thirst);
            self.cols[2].push(n.fatigue);
            self.cols[3].push(n.warmth);
            self.cols[4].push(n.hygiene);
            self.cols[5].push(n.health);
            self.cols[6].push(n.stress);
            self.cols[7].push(n.morale);
        }
    }

    /// Gather selected agent indices into contiguous columns (reusing backing heap capacity).
    pub fn load_indexed(&mut self, slice: &[NeedsPacked], indices: &[usize]) {
        self.clear();
        self.reserve(indices.len());
        for &idx in indices {
            if let Some(n) = slice.get(idx) {
                self.cols[0].push(n.hunger);
                self.cols[1].push(n.thirst);
                self.cols[2].push(n.fatigue);
                self.cols[3].push(n.warmth);
                self.cols[4].push(n.hygiene);
                self.cols[5].push(n.health);
                self.cols[6].push(n.stress);
                self.cols[7].push(n.morale);
            }
        }
    }

    /// Apply a uniform `NeedDeltas` across all loaded rows (`0..=100` clamped, bit-exact).
    pub fn apply_uniform_delta(&mut self, delta: NeedDeltas) {
        let (add, sub) = split_deltas(delta);
        for (col, (&a, &s)) in self.cols.iter_mut().zip(add.iter().zip(sub.iter())) {
            apply_col_dispatch(col, a, s);
        }
    }

    /// Write contiguous columns back into a dense `NeedsPacked` slice of matching length.
    pub fn store_to_packed(&self, slice: &mut [NeedsPacked]) {
        let count = slice.len().min(self.len());
        for (i, dst) in slice.iter_mut().enumerate().take(count) {
            dst.hunger = self.cols[0][i];
            dst.thirst = self.cols[1][i];
            dst.fatigue = self.cols[2][i];
            dst.warmth = self.cols[3][i];
            dst.hygiene = self.cols[4][i];
            dst.health = self.cols[5][i];
            dst.stress = self.cols[6][i];
            dst.morale = self.cols[7][i];
        }
    }

    /// Scatter updated column rows back into selected slots of `slice`.
    pub fn store_indexed(&self, slice: &mut [NeedsPacked], indices: &[usize]) {
        let mut row = 0usize;
        for &idx in indices {
            let Some(dst) = slice.get_mut(idx) else {
                continue;
            };
            if row >= self.len() {
                break;
            }
            dst.hunger = self.cols[0][row];
            dst.thirst = self.cols[1][row];
            dst.fatigue = self.cols[2][row];
            dst.warmth = self.cols[3][row];
            dst.hygiene = self.cols[4][row];
            dst.health = self.cols[5][row];
            dst.stress = self.cols[6][row];
            dst.morale = self.cols[7][row];
            row += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soa_simd_matches_needs_packed_apply_for_all_odd_lengths_and_edges() {
        let deltas = [
            NeedDeltas::ZERO,
            NeedDeltas {
                hunger: 1,
                thirst: 3,
                fatigue: 2,
                warmth: -1,
                hygiene: -4,
                health: 0,
                stress: 5,
                morale: -2,
            },
            NeedDeltas {
                hunger: 127,
                thirst: -128,
                fatigue: 100,
                warmth: -100,
                hygiene: 50,
                health: -50,
                stress: 99,
                morale: -99,
            },
        ];
        let mut batch = NeedsSoaBatch::default();
        for len in [0usize, 1, 7, 15, 31, 32, 33, 63, 64, 65, 129, 257, 4099] {
            let seed_vals = [0u8, 1, 2, 49, 50, 98, 99, 100];
            let initial: Vec<NeedsPacked> = (0..len)
                .map(|i| NeedsPacked {
                    hunger: seed_vals[i % 8],
                    thirst: seed_vals[(i + 1) % 8],
                    fatigue: seed_vals[(i + 2) % 8],
                    warmth: seed_vals[(i + 3) % 8],
                    hygiene: seed_vals[(i + 4) % 8],
                    health: seed_vals[(i + 5) % 8],
                    stress: seed_vals[(i + 6) % 8],
                    morale: seed_vals[(i + 7) % 8],
                })
                .collect();
            for delta in deltas {
                let mut expected = initial.clone();
                for n in &mut expected {
                    n.apply(delta);
                }
                let mut actual = initial.clone();
                batch.load_from_packed(&actual);
                batch.apply_uniform_delta(delta);
                batch.store_to_packed(&mut actual);
                assert_eq!(actual, expected, "mismatch len={len} delta={delta:?}");
            }
        }
    }

    #[test]
    fn single_column_hunger_dispatch_handles_indexed_gather_scatter() {
        let mut agents: Vec<NeedsPacked> = (0..192)
            .map(|i| NeedsPacked {
                hunger: (i % 101) as u8,
                ..NeedsPacked::default()
            })
            .collect();
        let indices: Vec<usize> = (0..192).filter(|i| i % 2 == 1).collect();
        let mut expected = agents.clone();
        let d = NeedDeltas {
            hunger: 1,
            ..NeedDeltas::ZERO
        };
        for &i in &indices {
            expected[i].apply(d);
        }
        let mut scratch = NeedsSoaBatch::default();
        scratch.load_indexed(&agents, &indices);
        scratch.apply_uniform_delta(d);
        scratch.store_indexed(&mut agents, &indices);
        assert_eq!(agents, expected);
    }
}
