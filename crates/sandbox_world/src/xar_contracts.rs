//! `P20` BSC `Xar<T>` Zero-Realloc Exponential Slab Array & Rattle-Style Rust Executable
//! Contract Gates (`requires` / `ensures` / conservation / wrapping arithmetic).
//!
//! # Architecture
//! - **`Xar<T>`** (Andrew Reece / Better-Software-Conference exponential slab array): stores
//!   elements in up to `32` independent heap slabs with capacities `16, 16, 32, 64, 128, ...`
//!   (`slab_capacity(0) = 16`, `slab_capacity(k) = 16 << (k - 1)` for `k >= 1`). Each slab is
//!   allocated once at its exact capacity and never reallocated, guaranteeing **zero element
//!   `memcpy` on growth** and **permanent per-element memory address stability** under pure
//!   `#![forbid(unsafe_code)]` Rust. Index resolution `(slab, offset)` runs in `O(1)` via a
//!   single `usize::leading_zeros` bit-scan.
//! - **Rattle-Style Contract Primitives:** explicit `verify_requires`, `verify_ensures`,
//!   `checked_conservation_balance`, `checked_partition_sum`, `checked_budget_sum_u64`, and
//!   explicitly wrapping modular arithmetic (`wrapping_hash_mix64`, `wrapping_hash_combine64`,
//!   `wrapping_mod_add_u8`) so pure simulation and survey kernels carry machine-verifiable
//!   invariants with zero silent overflow or phantom mass drift.

#![forbid(unsafe_code)]
#![warn(clippy::unwrap_used)]

use std::fmt;
use std::iter::FusedIterator;
use std::ops::{Index, IndexMut};

use serde::de::{SeqAccess, Visitor};
use serde::ser::SerializeSeq;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Fixed slab directory size matching the BSC `Xar` 32-slot exponential table.
pub const XAR_SLAB_SLOTS: usize = 32;
/// Base exponent (`2^4 = 16`) for slab 0 and slab 1.
pub const XAR_BASE_SHIFT: u32 = 4;
/// Exact capacity of slab 0 and slab 1 (`16` elements each).
pub const XAR_BASE_CAP: usize = 1 << XAR_BASE_SHIFT;

/// Category of an executable Rattle-style contract gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractKind {
    Requires,
    Ensures,
    Conservation,
    ArithmeticBound,
    Determinism,
}

/// Machine-readable record of a violated contract gate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContractViolation {
    pub kind: ContractKind,
    pub gate_id: String,
    pub message: String,
    pub observed: Option<f64>,
    pub expected: Option<f64>,
}

impl ContractViolation {
    pub fn new(kind: ContractKind, gate_id: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            kind,
            gate_id: gate_id.into(),
            message: message.into(),
            observed: None,
            expected: None,
        }
    }

    pub fn with_values(
        kind: ContractKind,
        gate_id: impl Into<String>,
        message: impl Into<String>,
        observed: f64,
        expected: f64,
    ) -> Self {
        Self {
            kind,
            gate_id: gate_id.into(),
            message: message.into(),
            observed: Some(observed),
            expected: Some(expected),
        }
    }
}

impl fmt::Display for ContractViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{:?}:{}] {}", self.kind, self.gate_id, self.message)?;
        if let (Some(obs), Some(exp)) = (self.observed, self.expected) {
            write!(f, " (observed={obs:.6}, expected={exp:.6})")?;
        }
        Ok(())
    }
}

impl std::error::Error for ContractViolation {}

/// Aggregate audit report collecting every `requires`/`ensures`/conservation gate executed by a
/// pure kernel.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ContractAuditReport {
    pub domain: String,
    pub gates_checked: u32,
    pub gates_passed: u32,
    pub violations: Vec<ContractViolation>,
}

impl ContractAuditReport {
    pub fn new(domain: impl Into<String>) -> Self {
        Self {
            domain: domain.into(),
            gates_checked: 0,
            gates_passed: 0,
            violations: Vec::new(),
        }
    }

    #[inline]
    pub fn is_clean(&self) -> bool {
        self.violations.is_empty() && self.gates_checked == self.gates_passed
    }

    pub fn record(&mut self, result: Result<(), ContractViolation>) {
        self.gates_checked = self.gates_checked.saturating_add(1);
        match result {
            Ok(()) => self.gates_passed = self.gates_passed.saturating_add(1),
            Err(v) => self.violations.push(v),
        }
    }

    pub fn record_value<T>(&mut self, result: Result<T, ContractViolation>) -> Option<T> {
        self.gates_checked = self.gates_checked.saturating_add(1);
        match result {
            Ok(v) => {
                self.gates_passed = self.gates_passed.saturating_add(1);
                Some(v)
            }
            Err(v) => {
                self.violations.push(v);
                None
            }
        }
    }

    pub fn merge(&mut self, other: Self) {
        self.gates_checked = self.gates_checked.saturating_add(other.gates_checked);
        self.gates_passed = self.gates_passed.saturating_add(other.gates_passed);
        self.violations.extend(other.violations);
    }
}

/// Rattle-style executable precondition (`requires`).
#[inline]
pub fn verify_requires(
    gate_id: &str,
    predicate: bool,
    detail: &str,
) -> Result<(), ContractViolation> {
    if predicate {
        Ok(())
    } else {
        Err(ContractViolation::new(
            ContractKind::Requires,
            gate_id,
            detail,
        ))
    }
}

/// Rattle-style executable postcondition (`ensures`).
#[inline]
pub fn verify_ensures(
    gate_id: &str,
    predicate: bool,
    detail: &str,
) -> Result<(), ContractViolation> {
    if predicate {
        Ok(())
    } else {
        Err(ContractViolation::new(
            ContractKind::Ensures,
            gate_id,
            detail,
        ))
    }
}

/// Verify that a floating-point quantity is finite and within `[min, max]`.
#[inline]
pub fn verify_finite_range(
    gate_id: &str,
    kind: ContractKind,
    value: f64,
    min: f64,
    max: f64,
) -> Result<(), ContractViolation> {
    if value.is_finite() && value >= min && value <= max {
        Ok(())
    } else {
        Err(ContractViolation::with_values(
            kind,
            gate_id,
            format!("value outside finite interval [{min}, {max}]"),
            value,
            0.5 * (min + max),
        ))
    }
}

/// Verify exact mass/energy/budget/time conservation: all `inputs` and `outputs` must be finite
/// and non-negative, and `|sum(inputs) - sum(outputs)| <= tolerance`.
///
/// Returns the signed residual `sum(inputs) - sum(outputs)` when conservation holds.
pub fn checked_conservation_balance(
    gate_id: &str,
    inputs: &[f64],
    outputs: &[f64],
    tolerance: f64,
) -> Result<f64, ContractViolation> {
    if !tolerance.is_finite() || tolerance < 0.0 {
        return Err(ContractViolation::new(
            ContractKind::Requires,
            gate_id,
            "conservation tolerance must be finite and non-negative",
        ));
    }
    let mut in_sum = 0.0_f64;
    for (idx, &v) in inputs.iter().enumerate() {
        if !v.is_finite() || v < 0.0 {
            return Err(ContractViolation::with_values(
                ContractKind::Conservation,
                gate_id,
                format!("non-finite or negative input flow at index {idx}"),
                v,
                0.0,
            ));
        }
        in_sum += v;
    }
    let mut out_sum = 0.0_f64;
    for (idx, &v) in outputs.iter().enumerate() {
        if !v.is_finite() || v < 0.0 {
            return Err(ContractViolation::with_values(
                ContractKind::Conservation,
                gate_id,
                format!("non-finite or negative output flow at index {idx}"),
                v,
                0.0,
            ));
        }
        out_sum += v;
    }
    let residual = in_sum - out_sum;
    if !residual.is_finite() || residual.abs() > tolerance {
        return Err(ContractViolation::with_values(
            ContractKind::Conservation,
            gate_id,
            format!(
                "conservation imbalance |in - out| = {:.6} exceeds tolerance {:.6}",
                residual.abs(),
                tolerance
            ),
            out_sum,
            in_sum,
        ));
    }
    Ok(residual)
}

/// Verify that a non-negative partition (e.g. shares summing to `1.0` or ICATUS hours summing to
/// `24.0`) sums to `expected_total` within `tolerance`.
pub fn checked_partition_sum(
    gate_id: &str,
    parts: &[f64],
    expected_total: f64,
    tolerance: f64,
) -> Result<f64, ContractViolation> {
    let expected_slice = [expected_total];
    let residual = checked_conservation_balance(gate_id, &expected_slice, parts, tolerance)?;
    Ok(expected_total - residual)
}

/// Overflow-safe checked sum for integer accounting budgets (`u64`).
pub fn checked_budget_sum_u64(gate_id: &str, values: &[u64]) -> Result<u64, ContractViolation> {
    let mut acc = 0_u64;
    for (idx, &v) in values.iter().enumerate() {
        acc = acc.checked_add(v).ok_or_else(|| {
            ContractViolation::new(
                ContractKind::ArithmeticBound,
                gate_id,
                format!("u64 budget overflow while accumulating entry {idx}"),
            )
        })?;
    }
    Ok(acc)
}

/// Explicit wrapping SplitMix64 bijective hash finalizer (zero debug-overflow panics).
#[inline]
pub const fn wrapping_hash_mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Explicit wrapping 64-bit hash combiner built atop [`wrapping_hash_mix64`].
#[inline]
pub const fn wrapping_hash_combine64(seed: u64, value: u64) -> u64 {
    let mixed = wrapping_hash_mix64(value.wrapping_add(0x517c_c1b7_2722_0a95));
    wrapping_hash_mix64(seed ^ mixed.rotate_left(17))
}

/// Explicit overflow-safe modular addition in `u8` for cyclic ring counters, circadian clocks,
/// and deterministic phase rotations.
///
/// When `modulus == 0`, performs pure modulo-256 wrapping addition (`a.wrapping_add(b)`).
/// Otherwise widens to `u16` before applying `% modulus` so `a + b >= 256` never overflows or
/// loses congruence modulo `modulus`.
#[inline]
pub const fn wrapping_mod_add_u8(a: u8, b: u8, modulus: u8) -> u8 {
    if modulus == 0 {
        a.wrapping_add(b)
    } else {
        (((a as u16).wrapping_add(b as u16)) % (modulus as u16)) as u8
    }
}

/// BSC `Xar<T>`: Zero-Realloc Exponential Slab Array (`32` slab slots, capacities
/// `16, 16, 32, 64, 128, ...`).
///
/// Each slab is allocated once via `Vec::with_capacity(slab_capacity(slot))` and never grows past
/// its slab capacity. Appending elements therefore never reallocates or moves previously stored
/// elements (`0` element `memcpy` on growth, permanent per-element address stability).
pub struct Xar<T> {
    slabs: [Option<Vec<T>>; XAR_SLAB_SLOTS],
    len: usize,
    slab_count: usize,
}

impl<T> Xar<T> {
    /// Create an empty `Xar<T>` with zero heap allocations until the first element is pushed.
    pub fn new() -> Self {
        Self {
            slabs: std::array::from_fn(|_| None),
            len: 0,
            slab_count: 0,
        }
    }

    /// Create an empty `Xar<T>` with enough slabs preallocated to hold at least `min_capacity`
    /// elements without further allocation.
    pub fn with_preallocated_slabs(min_capacity: usize) -> Self {
        let mut xar = Self::new();
        let mut total_cap = 0_usize;
        while total_cap < min_capacity && xar.slab_count < XAR_SLAB_SLOTS {
            let slot = xar.slab_count;
            let cap = Self::slab_capacity(slot);
            if cap == 0 {
                break;
            }
            xar.slabs[slot] = Some(Vec::with_capacity(cap));
            xar.slab_count += 1;
            total_cap = total_cap.saturating_add(cap);
        }
        xar
    }

    /// Exact capacity of slab `slot`: `16, 16, 32, 64, 128, ...` (`0` if out of range for the
    /// target pointer width).
    #[inline]
    pub const fn slab_capacity(slot: usize) -> usize {
        if slot >= XAR_SLAB_SLOTS {
            return 0;
        }
        if slot == 0 {
            XAR_BASE_CAP
        } else {
            let shift = (slot - 1) as u32;
            match XAR_BASE_CAP.checked_shl(shift) {
                Some(cap) => cap,
                None => 0,
            }
        }
    }

    /// `O(1)` bit-scan (`leading_zeros`) index resolution mapping a linear index to
    /// `(slab_slot, offset_within_slab)`.
    ///
    /// - `0..16` -> `(0, index)`
    /// - `16..32` -> `(1, index - 16)`
    /// - `32..64` -> `(2, index - 32)`
    /// - `64..128` -> `(3, index - 64)`
    #[inline]
    pub const fn locate(index: usize) -> (usize, usize) {
        if index < XAR_BASE_CAP {
            (0, index)
        } else {
            let msb = (usize::BITS - 1) - index.leading_zeros();
            let slab = (msb - (XAR_BASE_SHIFT - 1)) as usize;
            let offset = index ^ (1_usize << msb);
            (slab, offset)
        }
    }

    /// Number of initialized elements currently stored.
    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` when zero elements are stored.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Number of allocated slabs currently held in the fixed `32`-slot directory.
    #[inline]
    pub const fn slab_count(&self) -> usize {
        self.slab_count
    }

    /// Total element capacity across all currently allocated slabs.
    pub fn capacity(&self) -> usize {
        let mut total = 0_usize;
        for slot in 0..self.slab_count {
            if let Some(slab) = self.slabs[slot].as_ref() {
                total = total.saturating_add(slab.capacity());
            }
        }
        total
    }

    /// Fallible append verifying the 32-slab capacity contract and guaranteeing zero reallocation
    /// of any existing slab.
    pub fn try_push(&mut self, value: T) -> Result<usize, ContractViolation> {
        let idx = self.len;
        let (slot, offset) = Self::locate(idx);
        if slot >= XAR_SLAB_SLOTS {
            return Err(ContractViolation::new(
                ContractKind::ArithmeticBound,
                "xar_slab_limit",
                "Xar reached maximum 32-slab directory capacity",
            ));
        }
        let slab_cap = Self::slab_capacity(slot);
        if slab_cap == 0 || offset >= slab_cap {
            return Err(ContractViolation::new(
                ContractKind::ArithmeticBound,
                "xar_slab_capacity",
                "Xar slab capacity overflow on current target width",
            ));
        }
        if self.slabs[slot].is_none() {
            self.slabs[slot] = Some(Vec::with_capacity(slab_cap));
            if slot + 1 > self.slab_count {
                self.slab_count = slot + 1;
            }
        }
        if let Some(slab) = self.slabs[slot].as_mut() {
            debug_assert_eq!(slab.len(), offset);
            debug_assert!(slab.capacity() >= slab_cap);
            slab.push(value);
            self.len += 1;
            Ok(idx)
        } else {
            Err(ContractViolation::new(
                ContractKind::Ensures,
                "xar_slab_alloc",
                "slab allocation invariant failed unexpectedly",
            ))
        }
    }

    /// Append `value` in amortized `O(1)` time without moving or reallocating any previously
    /// pushed element. Returns the assigned linear index.
    ///
    /// # Panics
    /// Panics only if the 32-slab directory (`> 16 Gi` elements on 64-bit targets) is exhausted.
    #[inline]
    pub fn push(&mut self, value: T) -> usize {
        match self.try_push(value) {
            Ok(idx) => idx,
            Err(err) => panic!("Xar::push exceeded directory capacity: {err}"),
        }
    }

    /// `O(1)` shared reference lookup via `leading_zeros` bit-scan.
    #[inline]
    pub fn get(&self, index: usize) -> Option<&T> {
        if index >= self.len {
            return None;
        }
        let (slot, offset) = Self::locate(index);
        self.slabs.get(slot)?.as_ref()?.get(offset)
    }

    /// `O(1)` mutable reference lookup via `leading_zeros` bit-scan.
    #[inline]
    pub fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        if index >= self.len {
            return None;
        }
        let (slot, offset) = Self::locate(index);
        self.slabs.get_mut(slot)?.as_mut()?.get_mut(offset)
    }

    /// Read-only contiguous slice of a single allocated slab (`0..slab_count()`).
    #[inline]
    pub fn slab_slice(&self, slot: usize) -> Option<&[T]> {
        self.slabs.get(slot)?.as_deref()
    }

    /// Clear all stored elements while retaining the pre-sized slabs for zero-alloc reuse.
    pub fn clear(&mut self) {
        for slot in 0..self.slab_count {
            if let Some(slab) = self.slabs[slot].as_mut() {
                slab.clear();
            }
        }
        self.len = 0;
    }

    /// Forward iterator visiting every element in linear index order across slabs.
    #[inline]
    pub fn iter(&self) -> XarIter<'_, T> {
        XarIter {
            xar: self,
            slot: 0,
            offset: 0,
            remaining: self.len,
        }
    }

    /// Mutable forward iterator visiting every element in linear index order across slabs.
    #[inline]
    pub fn iter_mut(&mut self) -> XarIterMut<'_, T> {
        let remaining = self.len;
        XarIterMut {
            slabs: self.slabs[..self.slab_count].iter_mut(),
            current: None,
            remaining,
        }
    }

    /// Copy elements into a flat `Vec<T>` in linear index order.
    pub fn to_vec(&self) -> Vec<T>
    where
        T: Clone,
    {
        let mut out = Vec::with_capacity(self.len);
        for slot in 0..self.slab_count {
            if let Some(slab) = self.slabs[slot].as_ref() {
                out.extend_from_slice(slab);
            }
        }
        out
    }
}

impl<T> Default for Xar<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone> Clone for Xar<T> {
    fn clone(&self) -> Self {
        let mut cloned = Self::new();
        for slot in 0..self.slab_count {
            if let Some(slab) = self.slabs[slot].as_ref() {
                let mut copy = Vec::with_capacity(Self::slab_capacity(slot));
                copy.extend_from_slice(slab);
                cloned.slabs[slot] = Some(copy);
            }
        }
        cloned.len = self.len;
        cloned.slab_count = self.slab_count;
        cloned
    }
}

impl<T: fmt::Debug> fmt::Debug for Xar<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<T: PartialEq> PartialEq for Xar<T> {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.iter().eq(other.iter())
    }
}

impl<T: Eq> Eq for Xar<T> {}

impl<T> Index<usize> for Xar<T> {
    type Output = T;

    #[inline]
    fn index(&self, index: usize) -> &Self::Output {
        match self.get(index) {
            Some(v) => v,
            None => panic!(
                "Xar index out of bounds: the len is {} but the index is {}",
                self.len, index
            ),
        }
    }
}

impl<T> IndexMut<usize> for Xar<T> {
    #[inline]
    fn index_mut(&mut self, index: usize) -> &mut Self::Output {
        let len = self.len;
        match self.get_mut(index) {
            Some(v) => v,
            None => panic!("Xar index out of bounds: the len is {len} but the index is {index}"),
        }
    }
}

impl<T> FromIterator<T> for Xar<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let iter = iter.into_iter();
        let (lower, _) = iter.size_hint();
        let mut xar = if lower > 0 {
            Self::with_preallocated_slabs(lower)
        } else {
            Self::new()
        };
        for item in iter {
            xar.push(item);
        }
        xar
    }
}

/// Immutable slab-walking iterator for [`Xar<T>`].
pub struct XarIter<'a, T> {
    xar: &'a Xar<T>,
    slot: usize,
    offset: usize,
    remaining: usize,
}

impl<'a, T> Iterator for XarIter<'a, T> {
    type Item = &'a T;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        while self.remaining > 0 && self.slot < self.xar.slab_count {
            if let Some(slab) = self.xar.slabs[self.slot].as_ref()
                && self.offset < slab.len()
            {
                let item = &slab[self.offset];
                self.offset += 1;
                self.remaining -= 1;
                return Some(item);
            }
            self.slot += 1;
            self.offset = 0;
        }
        None
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}

impl<T> ExactSizeIterator for XarIter<'_, T> {
    #[inline]
    fn len(&self) -> usize {
        self.remaining
    }
}

impl<T> FusedIterator for XarIter<'_, T> {}

/// Mutable slab-walking iterator for [`Xar<T>`].
pub struct XarIterMut<'a, T> {
    slabs: std::slice::IterMut<'a, Option<Vec<T>>>,
    current: Option<std::slice::IterMut<'a, T>>,
    remaining: usize,
}

impl<'a, T> Iterator for XarIterMut<'a, T> {
    type Item = &'a mut T;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(iter) = self.current.as_mut()
                && let Some(item) = iter.next()
            {
                self.remaining = self.remaining.saturating_sub(1);
                return Some(item);
            }
            match self.slabs.next() {
                Some(Some(vec)) => self.current = Some(vec.iter_mut()),
                Some(None) => self.current = None,
                None => return None,
            }
        }
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}

impl<T> ExactSizeIterator for XarIterMut<'_, T> {
    #[inline]
    fn len(&self) -> usize {
        self.remaining
    }
}

impl<T> FusedIterator for XarIterMut<'_, T> {}

impl<'a, T> IntoIterator for &'a Xar<T> {
    type Item = &'a T;
    type IntoIter = XarIter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a, T> IntoIterator for &'a mut Xar<T> {
    type Item = &'a mut T;
    type IntoIter = XarIterMut<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

impl<T: Serialize> Serialize for Xar<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.len))?;
        for item in self.iter() {
            seq.serialize_element(item)?;
        }
        seq.end()
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Xar<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct XarVisitor<T>(std::marker::PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for XarVisitor<T> {
            type Value = Xar<T>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a sequence of Xar elements")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut xar = match seq.size_hint() {
                    Some(hint) if hint > 0 => Xar::with_preallocated_slabs(hint),
                    _ => Xar::new(),
                };
                while let Some(elem) = seq.next_element()? {
                    xar.push(elem);
                }
                Ok(xar)
            }
        }

        deserializer.deserialize_seq(XarVisitor(std::marker::PhantomData))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xar_slab_capacities_and_bitscan_locate_are_exact_bijection() {
        let expected_caps = [16_usize, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096];
        for (slot, &cap) in expected_caps.iter().enumerate() {
            assert_eq!(Xar::<u32>::slab_capacity(slot), cap);
        }

        // Verify linear walk across first 20,000 indices matches exact slab start/offsets.
        let mut expected_slot = 0_usize;
        let mut expected_off = 0_usize;
        for idx in 0..20_000_usize {
            assert_eq!(
                Xar::<u32>::locate(idx),
                (expected_slot, expected_off),
                "mismatch at linear index {idx}"
            );
            expected_off += 1;
            if expected_off == Xar::<u32>::slab_capacity(expected_slot) {
                expected_slot += 1;
                expected_off = 0;
            }
        }
    }

    #[test]
    fn xar_zero_realloc_and_permanent_element_address_stability_across_ten_slabs() {
        let mut xar = Xar::<u64>::new();
        let probe_indices = [
            0_usize, 1, 15, 16, 17, 31, 32, 63, 64, 127, 128, 255, 256, 511, 1024, 4096, 8191,
        ];
        let mut recorded_addrs: Vec<(usize, usize)> = Vec::new();

        for i in 0..10_000_u64 {
            let idx = xar.push(i.wrapping_mul(31).wrapping_add(7));
            assert_eq!(idx, i as usize);
            if probe_indices.contains(&idx) {
                let addr = (&xar[idx] as *const u64) as usize;
                recorded_addrs.push((idx, addr));
            }
        }

        // 10_000 elements spans slabs 0..=10: 16+16+32+64+128+256+512+1024+2048+4096+8192 = 16384.
        assert_eq!(xar.len(), 10_000);
        assert_eq!(xar.slab_count(), 11);
        assert_eq!(xar.capacity(), 16_384);

        // Every previously pushed element kept its exact heap memory address (zero memcpy!).
        for (idx, addr) in recorded_addrs {
            let current_addr = (&xar[idx] as *const u64) as usize;
            assert_eq!(
                current_addr, addr,
                "element at index {idx} relocated during subsequent pushes"
            );
            assert_eq!(xar.get(idx), Some(&((idx as u64) * 31 + 7)));
        }

        // Every slab matches its exact doubling capacity with zero over-allocation.
        for slot in 0..xar.slab_count() {
            let slice = xar.slab_slice(slot).expect("allocated slab");
            assert!(slice.len() <= Xar::<u64>::slab_capacity(slot));
        }
    }

    #[test]
    fn xar_mutation_iteration_clear_reuse_and_json_roundtrip() {
        let mut xar: Xar<i32> = (0..260).collect();
        assert_eq!(xar.len(), 260);
        assert_eq!(xar.slab_count(), 6); // 16+16+32+64+128+256 = 512

        for (i, slot) in xar.iter_mut().enumerate() {
            *slot += i as i32;
        }
        assert_eq!(xar.get(0), Some(&0));
        assert_eq!(xar.get(259), Some(&518));
        assert_eq!(xar.get(260), None);
        assert_eq!(xar.iter().len(), 260);

        let json = serde_json::to_string(&xar).expect("serialize Xar");
        let restored: Xar<i32> = serde_json::from_str(&json).expect("deserialize Xar");
        assert_eq!(restored, xar);

        let slab0_before = (&xar[0] as *const i32) as usize;
        xar.clear();
        assert!(xar.is_empty());
        assert_eq!(xar.slab_count(), 6);
        xar.push(999);
        assert_eq!((&xar[0] as *const i32) as usize, slab0_before);
        assert_eq!(xar[0], 999);
    }

    #[test]
    fn rattle_style_contract_gates_enforce_requires_ensures_and_conservation() {
        let mut report = ContractAuditReport::new("unit_test_kernel");
        report.record(verify_requires("req_positive", true, "must be positive"));
        report.record(verify_ensures("ens_bounded", true, "must be bounded"));
        report.record(verify_finite_range(
            "rng_unit",
            ContractKind::Requires,
            0.5,
            0.0,
            1.0,
        ));
        let residual = report.record_value(checked_conservation_balance(
            "cons_mass",
            &[10.0, 14.0],
            &[7.5, 8.5, 8.0],
            1e-9,
        ));
        assert!(residual.is_some());
        let part = report.record_value(checked_partition_sum(
            "icatus_24h",
            &[8.0, 8.0, 2.0, 2.0, 3.0, 1.0],
            24.0,
            1e-6,
        ));
        assert_eq!(part, Some(24.0));
        assert!(report.is_clean());
        assert_eq!(report.gates_checked, 5);
        assert_eq!(report.gates_passed, 5);

        // Counterfactual contract violations must fail deterministically.
        assert!(verify_requires("req_fail", false, "bad input").is_err());
        assert!(verify_ensures("ens_fail", false, "bad postcondition").is_err());
        assert!(checked_conservation_balance("cons_leak", &[24.0], &[23.5], 1e-3).is_err());
        assert!(checked_conservation_balance("cons_nan", &[f64::NAN], &[0.0], 1e-3).is_err());
        assert!(checked_conservation_balance("cons_neg", &[10.0], &[-1.0, 11.0], 1e-3).is_err());
        assert!(checked_budget_sum_u64("u64_overflow", &[u64::MAX, 1]).is_err());
        assert_eq!(
            checked_budget_sum_u64("u64_ok", &[100, 250, 50]).expect("valid sum"),
            400
        );
    }

    #[test]
    fn wrapping_hash_mix64_avalanche_and_wrapping_mod_add_u8_exhaustive() {
        // Avalanche quality & determinism on 1-bit input flips.
        let mut total_bit_flips = 0_u32;
        for seed in 0_u64..256 {
            let h0 = wrapping_hash_mix64(seed);
            let h1 = wrapping_hash_mix64(seed ^ 1);
            assert_eq!(h0, wrapping_hash_mix64(seed));
            total_bit_flips += (h0 ^ h1).count_ones();
        }
        let mean_flips = total_bit_flips as f64 / 256.0;
        assert!(
            (24.0..=40.0).contains(&mean_flips),
            "unexpected SplitMix64 avalanche mean: {mean_flips:.2}"
        );
        assert_ne!(
            wrapping_hash_combine64(42, 1),
            wrapping_hash_combine64(42, 2)
        );
        assert_eq!(wrapping_hash_mix64(u64::MAX), wrapping_hash_mix64(u64::MAX));

        // Exhaustive verification of wrapping_mod_add_u8 across all 256x256 inputs for key moduli.
        for modulus in [0_u8, 1, 7, 12, 24, 60, 255] {
            for a in 0_u8..=255 {
                for b in 0_u8..=255 {
                    let got = wrapping_mod_add_u8(a, b, modulus);
                    let expected = if modulus == 0 {
                        a.wrapping_add(b)
                    } else {
                        ((u16::from(a) + u16::from(b)) % u16::from(modulus)) as u8
                    };
                    assert_eq!(got, expected, "a={a}, b={b}, modulus={modulus}");
                }
            }
        }
    }
}
