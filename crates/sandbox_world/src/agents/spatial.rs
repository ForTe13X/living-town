//! Zero-allocation 2 m flat spatial hash grid for 10,000+ agent proximity queries.

use super::{AgentId, AgentKinematic, FLAG_ALIVE};

pub const CELL_SIZE_M: i32 = 2;
const EMPTY_KEY: u64 = 0;
const NONE_IDX: u32 = u32::MAX;
const INITIAL_BUCKETS: usize = 4_096;
const SPATIAL_KEY_MASK: u64 = (1u64 << 47) - 1;

#[inline(always)]
fn pack_spatial_key(cell_x: i32, cell_y: i32, level: i8) -> u64 {
    let kx = ((i64::from(cell_x) + (1i64 << 19)) as u64) & 0xF_FFFF;
    let ky = ((i64::from(cell_y) + (1i64 << 19)) as u64) & 0xF_FFFF;
    let kl = ((i16::from(level).clamp(-64, 63) + 64) as u64) & 0x7F;
    kx | (ky << 20) | (kl << 40)
}

#[inline(always)]
fn pack_cell_key(cell_x: i32, cell_y: i32, level: i8) -> u64 {
    let kx = ((i64::from(cell_x) + (1i64 << 25)) as u64) & 0x03FF_FFFF;
    let ky = ((i64::from(cell_y) + (1i64 << 25)) as u64) & 0x03FF_FFFF;
    let kl = (level as u8) as u64;
    1u64 | (kx << 1) | (ky << 27) | (kl << 53)
}

#[inline(always)]
fn fib_slot(key: u64, shift: u32) -> usize {
    (key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> shift) as usize
}

#[inline(always)]
fn hash_key(key: u64) -> usize {
    // Fast single-multiply FxHash mix (avoids 3-stage SplitMix latency on hot queries).
    let h = key.wrapping_mul(0x517c_c1b7_2722_0a95);
    (h ^ (h >> 32)) as usize
}

/// Flat open-addressed spatial hash with 8-byte single-word `u64` buckets
/// (fits 4,096 buckets in 32 KiB L1 cache) and intrusive agent chains.
/// Cell size is 2 metres (`pos >> 1`).
#[derive(Clone, Debug)]
pub struct SpatialHash2m {
    buckets: Vec<u64>,
    next: Vec<u32>,
    occupied_buckets: usize,
}

impl Default for SpatialHash2m {
    fn default() -> Self {
        Self::with_capacity(INITIAL_BUCKETS)
    }
}

impl SpatialHash2m {
    pub fn with_capacity(bucket_cap: usize) -> Self {
        let cap = bucket_cap.max(64).next_power_of_two();
        Self {
            buckets: vec![0; cap],
            next: Vec::new(),
            occupied_buckets: 0,
        }
    }

    pub fn clear(&mut self, slot_count: usize) {
        self.buckets.fill(0);
        self.occupied_buckets = 0;
        if self.next.len() < slot_count {
            self.next.resize(slot_count, NONE_IDX);
        } else {
            self.next[..slot_count].fill(NONE_IDX);
        }
    }

    fn ensure_bucket_capacity(&mut self, needed_slots: usize) {
        let target = (needed_slots.saturating_mul(4))
            .max(INITIAL_BUCKETS)
            .next_power_of_two();
        if self.buckets.len() < target {
            self.buckets.resize(target, 0);
        }
    }

    fn rehash_to(&mut self, new_cap: usize, kinematics: &[AgentKinematic], skip_tier2: bool) {
        let cap = new_cap.next_power_of_two();
        self.buckets = vec![0; cap];
        self.occupied_buckets = 0;
        if self.next.len() < kinematics.len() {
            self.next.resize(kinematics.len(), NONE_IDX);
        } else {
            self.next[..kinematics.len()].fill(NONE_IDX);
        }
        for (idx, k) in kinematics.iter().enumerate() {
            if k.flags & FLAG_ALIVE != 0 && (!skip_tier2 || k.tier != 2) {
                self.insert_unchecked(idx as u32, k.pos_x, k.pos_y, k.level);
            }
        }
    }

    #[inline(always)]
    fn find_or_insert_bucket(&mut self, key: u64) -> Option<usize> {
        let len = self.buckets.len();
        let mask = len - 1;
        let shift = 64 - len.trailing_zeros();
        let mut slot = fib_slot(key, shift) & mask;
        for _ in 0..len {
            let entry = self.buckets[slot];
            if entry == 0 {
                self.occupied_buckets += 1;
                return Some(slot);
            }
            if (entry & SPATIAL_KEY_MASK) == key {
                return Some(slot);
            }
            slot = (slot + 1) & mask;
        }
        None
    }

    #[inline(always)]
    fn find_bucket_head(&self, key: u64) -> u32 {
        let len = self.buckets.len();
        let mask = len - 1;
        let shift = 64 - len.trailing_zeros();
        let mut slot = fib_slot(key, shift) & mask;
        loop {
            let entry = self.buckets[slot];
            if entry == 0 {
                return NONE_IDX;
            }
            if (entry & SPATIAL_KEY_MASK) == key {
                return ((entry >> 47) as u32) - 1;
            }
            slot = (slot + 1) & mask;
        }
    }

    #[inline(always)]
    fn insert_unchecked(&mut self, slot_idx: u32, pos_x: i32, pos_y: i32, level: i8) {
        let key = pack_spatial_key(pos_x >> 1, pos_y >> 1, level);
        if let Some(bucket) = self.find_or_insert_bucket(key) {
            let idx = slot_idx as usize;
            if idx >= self.next.len() {
                self.next.resize(idx + 1, NONE_IDX);
            }
            let prev_entry = self.buckets[bucket];
            let prev_head = if prev_entry == 0 {
                NONE_IDX
            } else {
                ((prev_entry >> 47) as u32) - 1
            };
            self.next[idx] = prev_head;
            self.buckets[bucket] = key | (u64::from(slot_idx + 1) << 47);
        }
    }

    /// Rebuild the grid in-place from all alive `AgentKinematic` slots (zero alloc after warmup).
    pub fn rebuild(&mut self, kinematics: &[AgentKinematic]) {
        self.rebuild_filtered(kinematics, false);
    }

    /// Rebuild the grid in-place for active Tier 0 / Tier 1 agents only (skipping Tier 2).
    pub fn rebuild_active_tiers(&mut self, kinematics: &[AgentKinematic]) {
        self.rebuild_filtered(kinematics, true);
    }

    fn rebuild_filtered(&mut self, kinematics: &[AgentKinematic], skip_tier2: bool) {
        let est = if skip_tier2 {
            kinematics
                .iter()
                .filter(|k| k.flags & FLAG_ALIVE != 0 && k.tier != 2)
                .count()
        } else {
            kinematics.len()
        };
        self.ensure_bucket_capacity(est);
        self.clear(kinematics.len());
        for (idx, k) in kinematics.iter().enumerate() {
            if k.flags & FLAG_ALIVE == 0 || (skip_tier2 && k.tier == 2) {
                continue;
            }
            if (self.occupied_buckets + 1) * 3 > self.buckets.len() {
                let new_cap = self.buckets.len() * 2;
                self.rehash_to(new_cap, kinematics, skip_tier2);
                return;
            }
            self.insert_unchecked(idx as u32, k.pos_x, k.pos_y, k.level);
        }
    }

    /// Check whether any alive agent occupies the exact tile `(x, y, level)`.
    #[inline]
    pub fn has_at(&self, kinematics: &[AgentKinematic], x: i32, y: i32, level: i8) -> bool {
        let key = pack_spatial_key(x >> 1, y >> 1, level);
        let mut cur = self.find_bucket_head(key);
        while cur != NONE_IDX {
            if let Some(k) = kinematics.get(cur as usize)
                && k.flags & FLAG_ALIVE != 0
                && k.pos_x == x
                && k.pos_y == y
                && k.level == level
            {
                return true;
            }
            cur = self.next.get(cur as usize).copied().unwrap_or(NONE_IDX);
        }
        false
    }

    /// Visit every alive agent within `radius_m` (Euclidean tile distance) of `(cx, cy, level)`.
    #[inline]
    pub fn for_each_neighbor(
        &self,
        kinematics: &[AgentKinematic],
        cx: i32,
        cy: i32,
        level: i8,
        radius_m: i32,
        mut f: impl FnMut(AgentId, &AgentKinematic),
    ) {
        if radius_m < 0 || self.occupied_buckets == 0 {
            return;
        }
        let min_cx = (cx.saturating_sub(radius_m)) >> 1;
        let max_cx = (cx.saturating_add(radius_m)) >> 1;
        let min_cy = (cy.saturating_sub(radius_m)) >> 1;
        let max_cy = (cy.saturating_add(radius_m)) >> 1;
        let r2 = i64::from(radius_m) * i64::from(radius_m);
        let len = self.buckets.len();
        let mask = len - 1;
        let shift = 64 - len.trailing_zeros();
        let kl = ((i16::from(level).clamp(-64, 63) + 64) as u64) & 0x7F;
        let level_bits = kl << 40;
        let buckets = &self.buckets;
        let next = &self.next;

        for cell_y in min_cy..=max_cy {
            let cy0 = cell_y << 1;
            let dy_min = if cy < cy0 {
                i64::from(cy0 - cy)
            } else if cy > cy0 + 1 {
                i64::from(cy - (cy0 + 1))
            } else {
                0
            };
            let rem_r2 = r2 - dy_min * dy_min;
            if rem_r2 < 0 {
                continue;
            }
            let ky_bits =
                ((((i64::from(cell_y) + (1i64 << 19)) as u64) & 0xF_FFFF) << 20) | level_bits;

            for cell_x in min_cx..=max_cx {
                let cx0 = cell_x << 1;
                let dx_min = if cx < cx0 {
                    i64::from(cx0 - cx)
                } else if cx > cx0 + 1 {
                    i64::from(cx - (cx0 + 1))
                } else {
                    0
                };
                if dx_min * dx_min > rem_r2 {
                    continue;
                }
                let kx_bits = ((i64::from(cell_x) + (1i64 << 19)) as u64) & 0xF_FFFF;
                let key = kx_bits | ky_bits;
                let mut slot = fib_slot(key, shift) & mask;
                let mut cur = loop {
                    let entry = buckets[slot];
                    if entry == 0 {
                        break NONE_IDX;
                    }
                    if (entry & SPATIAL_KEY_MASK) == key {
                        break ((entry >> 47) as u32) - 1;
                    }
                    slot = (slot + 1) & mask;
                };
                while cur != NONE_IDX {
                    let idx = cur as usize;
                    if let (Some(k), Some(&nxt)) = (kinematics.get(idx), next.get(idx)) {
                        if k.flags & FLAG_ALIVE != 0 && k.level == level {
                            let dx = i64::from(k.pos_x) - i64::from(cx);
                            let dy = i64::from(k.pos_y) - i64::from(cy);
                            if dx * dx + dy * dy <= r2 {
                                f(AgentId(cur), k);
                            }
                        }
                        cur = nxt;
                    } else {
                        break;
                    }
                }
            }
        }
    }

    /// Populate `out` with all alive agent IDs within `radius_m` of `(cx, cy, level)`.
    /// Reuses `out`'s buffer without allocation.
    #[inline]
    pub fn query_radius(
        &self,
        kinematics: &[AgentKinematic],
        cx: i32,
        cy: i32,
        level: i8,
        radius_m: i32,
        out: &mut Vec<AgentId>,
    ) {
        out.clear();
        self.for_each_neighbor(kinematics, cx, cy, level, radius_m, |id, _| {
            out.push(id);
        });
    }

    /// Estimated heap memory footprint in bytes.
    pub fn memory_bytes(&self) -> usize {
        self.buckets.capacity() * std::mem::size_of::<u64>()
            + self.next.capacity() * std::mem::size_of::<u32>()
    }
}

/// Standalone 2 m spatial hash for `StoreyPosition` occupancy sets (e.g., replacing `BTreeSet` hot-paths).
#[derive(Clone, Debug, Default)]
pub struct TileOccupancyGrid {
    bucket_keys: Vec<u64>,
    /// Bitmask of occupied tiles inside each 2x2 cell (bits 0..3: (x&1) | ((y&1) << 1)).
    bucket_masks: Vec<u8>,
    count: usize,
}

impl TileOccupancyGrid {
    pub fn new() -> Self {
        let cap = 256;
        Self {
            bucket_keys: vec![EMPTY_KEY; cap],
            bucket_masks: vec![0; cap],
            count: 0,
        }
    }

    #[inline]
    fn sub_bit(x: i32, y: i32) -> u8 {
        1u8 << (((x & 1) as u8) | (((y & 1) as u8) << 1))
    }

    pub fn clear(&mut self) {
        self.bucket_keys.fill(EMPTY_KEY);
        self.bucket_masks.fill(0);
        self.count = 0;
    }

    fn ensure_cap(&mut self) {
        if self.bucket_keys.is_empty() {
            self.bucket_keys.resize(256, EMPTY_KEY);
            self.bucket_masks.resize(256, 0);
            return;
        }
        if (self.count + 1) * 2 > self.bucket_keys.len() {
            let new_cap = self.bucket_keys.len() * 2;
            let old_keys = std::mem::replace(&mut self.bucket_keys, vec![EMPTY_KEY; new_cap]);
            let old_masks = std::mem::replace(&mut self.bucket_masks, vec![0; new_cap]);
            self.count = 0;
            let mask = new_cap - 1;
            for (k, m) in old_keys.into_iter().zip(old_masks) {
                if k != EMPTY_KEY && m != 0 {
                    let mut slot = hash_key(k) & mask;
                    while self.bucket_keys[slot] != EMPTY_KEY {
                        slot = (slot + 1) & mask;
                    }
                    self.bucket_keys[slot] = k;
                    self.bucket_masks[slot] = m;
                    self.count += 1;
                }
            }
        }
    }

    pub fn insert(&mut self, x: i32, y: i32, level: i8) -> bool {
        self.ensure_cap();
        let key = pack_cell_key(x >> 1, y >> 1, level);
        let bit = Self::sub_bit(x, y);
        let mask = self.bucket_keys.len() - 1;
        let mut slot = hash_key(key) & mask;
        loop {
            let existing = self.bucket_keys[slot];
            if existing == key {
                let was_set = self.bucket_masks[slot] & bit != 0;
                self.bucket_masks[slot] |= bit;
                return !was_set;
            }
            if existing == EMPTY_KEY {
                self.bucket_keys[slot] = key;
                self.bucket_masks[slot] = bit;
                self.count += 1;
                return true;
            }
            slot = (slot + 1) & mask;
        }
    }

    pub fn remove(&mut self, x: i32, y: i32, level: i8) -> bool {
        if self.bucket_keys.is_empty() || self.count == 0 {
            return false;
        }
        let key = pack_cell_key(x >> 1, y >> 1, level);
        let bit = Self::sub_bit(x, y);
        let mask = self.bucket_keys.len() - 1;
        let mut slot = hash_key(key) & mask;
        for _ in 0..self.bucket_keys.len() {
            let existing = self.bucket_keys[slot];
            if existing == key {
                let was_set = self.bucket_masks[slot] & bit != 0;
                self.bucket_masks[slot] &= !bit;
                return was_set;
            }
            if existing == EMPTY_KEY {
                return false;
            }
            slot = (slot + 1) & mask;
        }
        false
    }

    #[inline]
    pub fn contains(&self, x: i32, y: i32, level: i8) -> bool {
        if self.bucket_keys.is_empty() || self.count == 0 {
            return false;
        }
        let key = pack_cell_key(x >> 1, y >> 1, level);
        let bit = Self::sub_bit(x, y);
        let mask = self.bucket_keys.len() - 1;
        let mut slot = hash_key(key) & mask;
        for _ in 0..self.bucket_keys.len() {
            let existing = self.bucket_keys[slot];
            if existing == key {
                return self.bucket_masks[slot] & bit != 0;
            }
            if existing == EMPTY_KEY {
                return false;
            }
            slot = (slot + 1) & mask;
        }
        false
    }
}
