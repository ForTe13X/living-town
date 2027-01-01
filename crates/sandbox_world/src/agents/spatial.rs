//! Zero-allocation 2 m flat spatial hash grid for 10,000+ agent proximity queries.

use super::{AgentId, AgentKinematic, FLAG_ALIVE};

pub const CELL_SIZE_M: i32 = 2;
const EMPTY_KEY: u64 = 0;
const NONE_IDX: u32 = u32::MAX;
const INITIAL_BUCKETS: usize = 4_096;

#[inline(always)]
fn hash_cell_shift(cell_x: i32, cell_y: i32, level: i8, shift: u32) -> usize {
    let key = ((cell_x as u32 as u64) | ((cell_y as u32 as u64) << 32))
        ^ ((level as u8 as u64).wrapping_mul(0x517c_c1b7_2722_0a95));
    (((key ^ (key >> 27)).wrapping_mul(0x9E37_79B9_7F4A_7C15)) >> shift) as usize
}

#[inline(always)]
const fn pack_cell_tag(cell_x: i32, cell_y: i32) -> u32 {
    ((cell_x as u16 as u32) << 16) | (cell_y as u16 as u32)
}

#[inline(always)]
fn pack_cell_key(cell_x: i32, cell_y: i32, level: i8) -> u64 {
    let kx = ((i64::from(cell_x) + (1i64 << 25)) as u64) & 0x03FF_FFFF;
    let ky = ((i64::from(cell_y) + (1i64 << 25)) as u64) & 0x03FF_FFFF;
    let kl = (level as u8) as u64;
    1u64 | (kx << 1) | (ky << 27) | (kl << 53)
}

#[inline(always)]
fn hash_key(key: u64) -> usize {
    // Fast single-multiply FxHash mix (avoids 3-stage SplitMix latency on hot queries).
    let h = key.wrapping_mul(0x517c_c1b7_2722_0a95);
    (h ^ (h >> 32)) as usize
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct SpatialNode {
    next: u32,
    tag: u32,
}

/// L1-cache-resident (`16–32 KiB`) adaptive 2 m spatial index (`pos >> 1`):
/// - Automatically uses a zero-hash, zero-collision flat 2D window inside `heads` whenever alive
///   agents fit on a single storey within `span_cx * span_cy <= heads.len()` (e.g. Tier-0 districts).
/// - Seamlessly falls back to direct-chained Fibonacci hashing with 32-bit `cell_tag` pre-filtering
///   on multi-storey or county-wide distributions without resizing `heads` (zero heap churn).
#[derive(Clone, Debug)]
pub struct SpatialHash2m {
    heads: Vec<u32>,
    nodes: Vec<SpatialNode>,
    used_heads: usize,
    has_any: bool,
    dense_mode: bool,
    origin_cx: i32,
    origin_cy: i32,
    span_cx: i32,
    span_cy: i32,
    dense_level: i8,
}

impl Default for SpatialHash2m {
    fn default() -> Self {
        Self::with_capacity(INITIAL_BUCKETS)
    }
}

impl SpatialHash2m {
    pub fn with_capacity(bucket_cap: usize) -> Self {
        let cap = bucket_cap.clamp(INITIAL_BUCKETS, 8_192).next_power_of_two();
        Self {
            heads: vec![NONE_IDX; cap],
            nodes: Vec::new(),
            used_heads: 0,
            has_any: false,
            dense_mode: false,
            origin_cx: 0,
            origin_cy: 0,
            span_cx: 0,
            span_cy: 0,
            dense_level: 0,
        }
    }

    pub fn clear(&mut self, slot_count: usize) {
        if self.has_any && self.used_heads > 0 {
            let end = self.used_heads.min(self.heads.len());
            self.heads[..end].fill(NONE_IDX);
        }
        self.used_heads = 0;
        self.has_any = false;
        self.dense_mode = false;
        if self.nodes.len() < slot_count {
            self.nodes.resize(
                slot_count,
                SpatialNode {
                    next: NONE_IDX,
                    tag: 0,
                },
            );
        }
    }

    fn ensure_bucket_capacity(&mut self, needed_slots: usize) {
        let target = (needed_slots.saturating_mul(2))
            .clamp(INITIAL_BUCKETS, 8_192)
            .next_power_of_two();
        if self.heads.len() < target {
            if self.has_any && self.used_heads > 0 {
                let end = self.used_heads.min(self.heads.len());
                self.heads[..end].fill(NONE_IDX);
            }
            self.heads.resize(target, NONE_IDX);
            self.used_heads = 0;
            self.has_any = false;
        }
    }

    /// Rebuild the grid in-place from all alive `AgentKinematic` slots (zero alloc after warmup).
    pub fn rebuild(&mut self, kinematics: &[AgentKinematic]) {
        let n = kinematics.len();
        self.ensure_bucket_capacity(n);
        self.clear(n);
        if n == 0 {
            return;
        }
        let mut min_cx = i32::MAX;
        let mut max_cx = i32::MIN;
        let mut min_cy = i32::MAX;
        let mut max_cy = i32::MIN;
        let mut first_level = 0_i8;
        let mut same_level = true;
        let mut any = false;
        // Once the occupied rectangle outgrows this grid, inspecting
        // more bounds cannot make it dense. The hash pass still
        // indexes every live slot, including the rest of the slice.
        let (mut sx, mut sy) = (0, 0);
        let fits = |w: i64, h: i64| w <= 256 && h <= 256 && w * h <= self.heads.len() as i64;
        for group in kinematics.chunks(64) {
            for k in group {
                if (k.flags & FLAG_ALIVE) == 0 {
                    continue;
                }
                let cx = k.pos_x >> 1;
                let cy = k.pos_y >> 1;
                min_cx = min_cx.min(cx);
                max_cx = max_cx.max(cx);
                min_cy = min_cy.min(cy);
                max_cy = max_cy.max(cy);
                if !any {
                    first_level = k.level;
                    any = true;
                } else if k.level != first_level {
                    same_level = false;
                }
            }
            if any {
                sx = i64::from(max_cx) - i64::from(min_cx) + 1;
                sy = i64::from(max_cy) - i64::from(min_cy) + 1;
                if !same_level || !fits(sx, sy) {
                    break;
                }
            }
        }
        if !any {
            return;
        }
        if same_level && fits(sx, sy) {
            let stride = sx as usize;
            let cells = (sx * sy) as usize;
            self.dense_mode = true;
            self.origin_cx = min_cx;
            self.origin_cy = min_cy;
            self.span_cx = sx as i32;
            self.span_cy = sy as i32;
            self.dense_level = first_level;
            self.used_heads = cells;
            for (idx, k) in kinematics.iter().enumerate() {
                if (k.flags & FLAG_ALIVE) == 0 {
                    continue;
                }
                let cx = k.pos_x >> 1;
                let cy = k.pos_y >> 1;
                let slot = ((cy - min_cy) as usize) * stride + ((cx - min_cx) as usize);
                self.nodes[idx] = SpatialNode {
                    next: self.heads[slot],
                    tag: pack_cell_tag(cx, cy),
                };
                self.heads[slot] = idx as u32;
            }
        } else {
            let buckets = self.heads.len();
            let shift = 64 - buckets.trailing_zeros();
            let mask = buckets - 1;
            self.used_heads = buckets;
            for (idx, k) in kinematics.iter().enumerate() {
                if (k.flags & FLAG_ALIVE) == 0 {
                    continue;
                }
                let cx = k.pos_x >> 1;
                let cy = k.pos_y >> 1;
                let slot = hash_cell_shift(cx, cy, k.level, shift) & mask;
                self.nodes[idx] = SpatialNode {
                    next: self.heads[slot],
                    tag: pack_cell_tag(cx, cy),
                };
                self.heads[slot] = idx as u32;
            }
        }
        self.has_any = true;
    }

    /// Rebuild the grid in-place for active Tier 0 / Tier 1 agents only (skipping Tier 2).
    pub fn rebuild_active_tiers(&mut self, kinematics: &[AgentKinematic]) {
        let n = kinematics.len();
        self.clear(n);
        if n == 0 {
            return;
        }
        let buckets = self.heads.len();
        let shift = 64 - buckets.trailing_zeros();
        let mask = buckets - 1;
        let mut any = false;
        for (idx, k) in kinematics.iter().enumerate() {
            if (k.flags & FLAG_ALIVE) == 0 || k.tier == 2 {
                continue;
            }
            let cx = k.pos_x >> 1;
            let cy = k.pos_y >> 1;
            let slot = hash_cell_shift(cx, cy, k.level, shift) & mask;
            self.nodes[idx] = SpatialNode {
                next: self.heads[slot],
                tag: pack_cell_tag(cx, cy),
            };
            self.heads[slot] = idx as u32;
            any = true;
        }
        if any {
            self.used_heads = buckets;
            self.has_any = true;
        }
    }

    /// Zero-allocation O(active) rebuild from pre-collected active slot indices (`Tier 0 / Tier 1`).
    pub fn rebuild_active_slots(&mut self, kinematics: &[AgentKinematic], active_slots: &[usize]) {
        self.ensure_bucket_capacity(active_slots.len());
        self.clear(kinematics.len());
        if active_slots.is_empty() {
            return;
        }
        let buckets = self.heads.len();
        let shift = 64 - buckets.trailing_zeros();
        let mask = buckets - 1;
        let mut any = false;
        for &idx in active_slots {
            if let Some(k) = kinematics.get(idx)
                && (k.flags & FLAG_ALIVE) != 0
            {
                let cx = k.pos_x >> 1;
                let cy = k.pos_y >> 1;
                let slot = hash_cell_shift(cx, cy, k.level, shift) & mask;
                self.nodes[idx] = SpatialNode {
                    next: self.heads[slot],
                    tag: pack_cell_tag(cx, cy),
                };
                self.heads[slot] = idx as u32;
                any = true;
            }
        }
        if any {
            self.used_heads = buckets;
            self.has_any = true;
        }
    }

    /// Check whether any alive agent occupies the exact tile `(x, y, level)`.
    #[inline]
    pub fn has_at(&self, kinematics: &[AgentKinematic], x: i32, y: i32, level: i8) -> bool {
        if !self.has_any || self.heads.is_empty() {
            return false;
        }
        let cx = x >> 1;
        let cy = y >> 1;
        let valid = kinematics.len().min(self.nodes.len());
        if self.dense_mode {
            if level != self.dense_level
                || cx < self.origin_cx
                || cx >= self.origin_cx + self.span_cx
                || cy < self.origin_cy
                || cy >= self.origin_cy + self.span_cy
            {
                return false;
            }
            let slot = ((cy - self.origin_cy) as usize) * (self.span_cx as usize)
                + ((cx - self.origin_cx) as usize);
            let mut cur = self.heads[slot];
            while cur != NONE_IDX {
                let idx = cur as usize;
                if idx >= valid {
                    break;
                }
                let k = &kinematics[idx];
                if (k.flags & FLAG_ALIVE) != 0 && k.pos_x == x && k.pos_y == y && k.level == level {
                    return true;
                }
                cur = self.nodes[idx].next;
            }
            return false;
        }
        let shift = 64 - self.heads.len().trailing_zeros();
        let slot = hash_cell_shift(cx, cy, level, shift) & (self.heads.len() - 1);
        let tag = pack_cell_tag(cx, cy);
        let mut cur = self.heads[slot];
        while cur != NONE_IDX {
            let idx = cur as usize;
            if idx >= valid {
                break;
            }
            let node = self.nodes[idx];
            if node.tag == tag {
                let k = &kinematics[idx];
                if (k.flags & FLAG_ALIVE) != 0 && k.pos_x == x && k.pos_y == y && k.level == level {
                    return true;
                }
            }
            cur = node.next;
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
        if radius_m < 0 || !self.has_any || self.heads.is_empty() {
            return;
        }
        let r2 = i64::from(radius_m) * i64::from(radius_m);
        let heads = &self.heads;
        let nodes = &self.nodes;
        let valid = kinematics.len().min(nodes.len());

        if self.dense_mode {
            if level != self.dense_level {
                return;
            }
            let min_cx = ((cx.saturating_sub(radius_m)) >> 1).max(self.origin_cx);
            let max_cx =
                ((cx.saturating_add(radius_m)) >> 1).min(self.origin_cx + self.span_cx - 1);
            let min_cy = ((cy.saturating_sub(radius_m)) >> 1).max(self.origin_cy);
            let max_cy =
                ((cy.saturating_add(radius_m)) >> 1).min(self.origin_cy + self.span_cy - 1);
            if min_cx > max_cx || min_cy > max_cy {
                return;
            }
            let stride = self.span_cx as usize;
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
                let row_base = ((cell_y - self.origin_cy) as usize) * stride;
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
                    let mut cur = heads[row_base + ((cell_x - self.origin_cx) as usize)];
                    while cur != NONE_IDX {
                        let idx = cur as usize;
                        if idx >= valid {
                            break;
                        }
                        let nxt = nodes[idx].next;
                        let k = &kinematics[idx];
                        if (k.flags & FLAG_ALIVE) != 0 {
                            let dx = i64::from(k.pos_x) - i64::from(cx);
                            let dy = i64::from(k.pos_y) - i64::from(cy);
                            if dx * dx + dy * dy <= r2 {
                                f(AgentId(cur), k);
                            }
                        }
                        cur = nxt;
                    }
                }
            }
            return;
        }

        let min_cx = (cx.saturating_sub(radius_m)) >> 1;
        let max_cx = (cx.saturating_add(radius_m)) >> 1;
        let min_cy = (cy.saturating_sub(radius_m)) >> 1;
        let max_cy = (cy.saturating_add(radius_m)) >> 1;
        let shift = 64 - heads.len().trailing_zeros();
        let mask = heads.len() - 1;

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
                let slot = hash_cell_shift(cell_x, cell_y, level, shift) & mask;
                let mut cur = heads[slot];
                if cur == NONE_IDX {
                    continue;
                }
                let target_tag = pack_cell_tag(cell_x, cell_y);
                while cur != NONE_IDX {
                    let idx = cur as usize;
                    if idx >= valid {
                        break;
                    }
                    let node = nodes[idx];
                    if node.tag == target_tag {
                        let k = &kinematics[idx];
                        if (k.flags & FLAG_ALIVE) != 0
                            && k.level == level
                            && (k.pos_x >> 1) == cell_x
                            && (k.pos_y >> 1) == cell_y
                        {
                            let dx = i64::from(k.pos_x) - i64::from(cx);
                            let dy = i64::from(k.pos_y) - i64::from(cy);
                            if dx * dx + dy * dy <= r2 {
                                f(AgentId(cur), k);
                            }
                        }
                    }
                    cur = node.next;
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
        self.heads.capacity() * std::mem::size_of::<u32>()
            + self.nodes.capacity() * std::mem::size_of::<SpatialNode>()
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
