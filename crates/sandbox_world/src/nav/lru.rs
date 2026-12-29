//! O(1) capacity-bounded intrusive LRU cache (zero unsafe).

#![warn(clippy::unwrap_used)]

use rustc_hash::FxHashMap;
use std::hash::Hash;

const NONE: usize = usize::MAX;

#[derive(Clone, Debug)]
struct Slot<K, V> {
    key: K,
    value: V,
    prev: usize,
    next: usize,
}

/// Fixed-capacity O(1) LRU cache backed by a `Vec` and `FxHashMap`.
#[derive(Clone, Debug)]
pub struct BoundedLru<K, V> {
    cap: usize,
    map: FxHashMap<K, usize>,
    slots: Vec<Slot<K, V>>,
    head: usize, // Most recently used
    tail: usize, // Least recently used
}

impl<K: Copy + Eq + Hash, V> BoundedLru<K, V> {
    pub fn new(cap: usize) -> Self {
        let cap = cap.max(1);
        Self {
            cap,
            map: FxHashMap::with_capacity_and_hasher(cap, Default::default()),
            slots: Vec::with_capacity(cap),
            head: NONE,
            tail: NONE,
        }
    }

    pub fn capacity(&self) -> usize {
        self.cap
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    pub fn clear(&mut self) {
        self.map.clear();
        self.slots.clear();
        self.head = NONE;
        self.tail = NONE;
    }

    pub fn contains_key(&self, key: &K) -> bool {
        self.map.contains_key(key)
    }

    /// Evict selected entries while preserving the order of survivors.
    pub fn retain(&mut self, mut keep: impl FnMut(&K, &V) -> bool) {
        // take() swaps the last element into the vacated slot. Visit the
        // replacement next, without allocating a temporary list of keys.
        let mut i = 0;
        while let Some(slot) = self.slots.get(i) {
            if keep(&slot.key, &slot.value) {
                i += 1;
            } else {
                let key = slot.key;
                self.take(&key);
            }
        }
    }

    pub fn peek(&self, key: &K) -> Option<&V> {
        let &idx = self.map.get(key)?;
        Some(&self.slots[idx].value)
    }

    pub fn get(&mut self, key: &K) -> Option<&V> {
        let &idx = self.map.get(key)?;
        self.touch(idx);
        Some(&self.slots[idx].value)
    }

    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        let &idx = self.map.get(key)?;
        self.touch(idx);
        Some(&mut self.slots[idx].value)
    }

    /// Remove and return an entry in O(1) (swaps out without cloning `V`).
    pub fn take(&mut self, key: &K) -> Option<V> {
        let idx = self.map.remove(key)?;
        let prev = self.slots[idx].prev;
        let next = self.slots[idx].next;
        if prev != NONE {
            self.slots[prev].next = next;
        } else {
            self.head = next;
        }
        if next != NONE {
            self.slots[next].prev = prev;
        } else {
            self.tail = prev;
        }
        let last = self.slots.len() - 1;
        let removed = self.slots.swap_remove(idx);
        if idx != last {
            let moved_key = self.slots[idx].key;
            self.map.insert(moved_key, idx);
            let m_prev = self.slots[idx].prev;
            let m_next = self.slots[idx].next;
            if m_prev != NONE {
                self.slots[m_prev].next = idx;
            } else {
                self.head = idx;
            }
            if m_next != NONE {
                self.slots[m_next].prev = idx;
            } else {
                self.tail = idx;
            }
        }
        Some(removed.value)
    }

    pub fn insert(&mut self, key: K, value: V) -> Option<(K, V)> {
        if let Some(&idx) = self.map.get(&key) {
            let old = std::mem::replace(&mut self.slots[idx].value, value);
            self.touch(idx);
            return Some((key, old));
        }
        self.insert_absent(key, value)
    }

    // New and reused entries both become the head, including at capacity one.
    fn insert_absent(&mut self, key: K, value: V) -> Option<(K, V)> {
        if self.slots.len() < self.cap {
            let idx = self.slots.len();
            self.slots.push(Slot {
                key,
                value,
                prev: NONE,
                next: self.head,
            });
            if self.head != NONE {
                self.slots[self.head].prev = idx;
            }
            self.head = idx;
            if self.tail == NONE {
                self.tail = idx;
            }
            self.map.insert(key, idx);
            return None;
        }
        // Evict LRU (`self.tail`) and reuse its slot in O(1).
        let idx = self.tail;
        debug_assert!(idx != NONE);
        let old_key = self.slots[idx].key;
        self.map.remove(&old_key);
        let old_val = std::mem::replace(&mut self.slots[idx].value, value);
        self.slots[idx].key = key;
        self.map.insert(key, idx);
        self.touch(idx);
        Some((old_key, old_val))
    }

    /// Insert `value` at `key` (evicting LRU if full) and return a shared reference to the stored entry.
    pub fn insert_and_get(&mut self, key: K, value: V) -> &V {
        self.insert(key, value);
        &self.slots[self.head].value
    }

    /// Read or initialize a page in a single lookup on a hit.
    pub(crate) fn get_or_insert_with(&mut self, key: K, make: impl FnOnce() -> V) -> &mut V {
        if let Some(&idx) = self.map.get(&key) {
            self.touch(idx);
        } else {
            self.insert_absent(key, make());
        }
        &mut self.slots[self.head].value
    }

    /// Reuse an entry while its inputs still match.
    pub fn get_or_replace_with(
        &mut self,
        key: K,
        is_valid: impl FnOnce(&V) -> bool,
        make: impl FnOnce() -> V,
    ) -> &V {
        if let Some(&idx) = self.map.get(&key) {
            if !is_valid(&self.slots[idx].value) {
                self.slots[idx].value = make();
            }
            self.touch(idx);
            return &self.slots[idx].value;
        }
        self.insert_absent(key, make());
        &self.slots[self.head].value
    }

    fn touch(&mut self, idx: usize) {
        if self.head == idx {
            return;
        }
        let prev = self.slots[idx].prev;
        let next = self.slots[idx].next;
        if prev != NONE {
            self.slots[prev].next = next;
        }
        if next != NONE {
            self.slots[next].prev = prev;
        }
        if self.tail == idx {
            self.tail = prev;
        }
        self.slots[idx].prev = NONE;
        self.slots[idx].next = self.head;
        if self.head != NONE {
            self.slots[self.head].prev = idx;
        }
        self.head = idx;
        if self.tail == NONE {
            self.tail = idx;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writing_a_cached_page_refreshes_it_through_reuse_and_eviction() {
        for capacity in [1, 2, 8] {
            let mut pages = BoundedLru::new(capacity);
            for i in 0..capacity {
                assert_eq!(*pages.insert_and_get(i, i), i);
            }
            *pages.get_or_insert_with(0, || panic!("already populated")) = 7;
            assert_eq!(*pages.get_or_insert_with(capacity, || 8), 8);
            assert_eq!(pages.len(), capacity);
            if capacity > 1 {
                assert_eq!(pages.peek(&0), Some(&7));
            }
            assert!(!pages.contains_key(&(1 % capacity)));
            assert_eq!(*pages.get_or_replace_with(capacity, |&n| n == 9, || 9), 9);
            assert_eq!(*pages.insert_and_get(capacity, 10), 10);
            assert_eq!(pages.take(&capacity), Some(10));
            assert_eq!(*pages.get_or_insert_with(0, || 7), 7);
        }
    }
}
