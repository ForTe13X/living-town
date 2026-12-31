use std::{
    hash::Hash,
    sync::{Arc, OnceLock},
};

use parking_lot::Mutex;
use rustc_hash::FxHashMap;

use super::RegionalWorld;
use crate::{
    BuildingPlan, Point, district::BuildingLot, furnishing::room_fit, storeys::plan_building,
};

const NONE: usize = usize::MAX;
const MAX_HOUSE_PLANS: usize = 512;
const MAX_CACHED_BLOCKS: usize = 16_384;

struct LruNode<K, V> {
    key: K,
    val: V,
    prev: usize,
    next: usize,
}

pub(crate) struct LruCache<K, V> {
    cap: usize,
    map: FxHashMap<K, usize>,
    nodes: Vec<LruNode<K, V>>,
    head: usize,
    tail: usize,
}

impl<K: Eq + Hash + Clone, V> LruCache<K, V> {
    pub(crate) fn new(cap: usize) -> Self {
        assert!(cap > 0);
        Self {
            cap,
            map: FxHashMap::with_capacity_and_hasher(cap, Default::default()),
            nodes: Vec::with_capacity(cap),
            head: NONE,
            tail: NONE,
        }
    }

    fn unlink(&mut self, idx: usize) {
        let prev = self.nodes[idx].prev;
        let next = self.nodes[idx].next;
        if prev != NONE {
            self.nodes[prev].next = next;
        } else {
            self.head = next;
        }
        if next != NONE {
            self.nodes[next].prev = prev;
        } else {
            self.tail = prev;
        }
        self.nodes[idx].prev = NONE;
        self.nodes[idx].next = NONE;
    }

    fn push_front(&mut self, idx: usize) {
        self.nodes[idx].prev = NONE;
        self.nodes[idx].next = self.head;
        if self.head != NONE {
            self.nodes[self.head].prev = idx;
        } else {
            self.tail = idx;
        }
        self.head = idx;
    }

    pub(crate) fn clear(&mut self) {
        self.map.clear();
        self.nodes.clear();
        self.head = NONE;
        self.tail = NONE;
    }

    pub(crate) fn remove(&mut self, key: &K) -> Option<V> {
        let idx = self.map.remove(key)?;
        self.unlink(idx);
        let removed = self.nodes.swap_remove(idx);
        if idx < self.nodes.len() {
            if let Some(slot) = self.map.get_mut(&self.nodes[idx].key) {
                *slot = idx;
            }
            let prev = self.nodes[idx].prev;
            let next = self.nodes[idx].next;
            if prev != NONE {
                self.nodes[prev].next = idx;
            } else {
                self.head = idx;
            }
            if next != NONE {
                self.nodes[next].prev = idx;
            } else {
                self.tail = idx;
            }
        }
        Some(removed.val)
    }

    pub(crate) fn get(&mut self, key: &K) -> Option<&V> {
        let &idx = self.map.get(key)?;
        if idx != self.head {
            self.unlink(idx);
            self.push_front(idx);
        }
        Some(&self.nodes[idx].val)
    }

    pub(crate) fn insert(&mut self, key: K, val: V) {
        if let Some(&idx) = self.map.get(&key) {
            self.nodes[idx].val = val;
            if idx != self.head {
                self.unlink(idx);
                self.push_front(idx);
            }
            return;
        }
        if self.nodes.len() < self.cap {
            let idx = self.nodes.len();
            self.nodes.push(LruNode {
                key: key.clone(),
                val,
                prev: NONE,
                next: NONE,
            });
            self.map.insert(key, idx);
            self.push_front(idx);
        } else {
            let idx = self.tail;
            debug_assert_ne!(idx, NONE);
            self.unlink(idx);
            self.map.remove(&self.nodes[idx].key);
            self.nodes[idx].key = key.clone();
            self.nodes[idx].val = val;
            self.map.insert(key, idx);
            self.push_front(idx);
        }
    }
}

type PlanSlot<T> = Arc<OnceLock<Arc<T>>>;

/// Concurrent readers of a resident key share one immutable result. Only
/// finding the slot needs the global lock. Building a value may in turn
/// query a lower layer, never the same key. Eviction leaves readers intact.
pub(super) struct SharedPlanCache<K, T: ?Sized> {
    slots: Mutex<LruCache<K, PlanSlot<T>>>,
}

impl<K: Eq + Hash + Clone, T: ?Sized> SharedPlanCache<K, T> {
    pub(super) fn new(capacity: usize) -> Self {
        Self {
            slots: Mutex::new(LruCache::new(capacity)),
        }
    }

    pub(super) fn get_or_init(&self, key: K, build: impl FnOnce() -> Arc<T>) -> Arc<T> {
        let slot = {
            let mut slots = self.slots.lock();
            if let Some(slot) = slots.get(&key) {
                Arc::clone(slot)
            } else {
                let slot = PlanSlot::default();
                slots.insert(key, Arc::clone(&slot));
                slot
            }
        };
        Arc::clone(slot.get_or_init(build))
    }
}

type HousePlanEntry = (BuildingLot, bool, Arc<BuildingPlan>);

const HOUSE_PLAN_SHARDS: usize = 32;
const HOUSE_PLANS_PER_SHARD: usize = MAX_HOUSE_PLANS / HOUSE_PLAN_SHARDS;
const BLOCK_CACHE_SHARDS: usize = 64;
const BLOCKS_PER_SHARD: usize = MAX_CACHED_BLOCKS / BLOCK_CACHE_SHARDS;

#[inline]
fn point_shard(p: Point) -> usize {
    (p.x.wrapping_mul(31) ^ p.y.wrapping_mul(17)) as usize & (HOUSE_PLAN_SHARDS - 1)
}

// A region carries many caches and crosses several by-value boundaries
// during generation and restore. Keep the mutexes and the LRU headers on
// the heap too, so tuning the number of shards cannot grow caller stacks.
type Shards<K, V> = Box<[Mutex<LruCache<K, V>>]>;

fn shards<K: Eq + Hash + Clone, V>(count: usize, capacity: usize) -> Shards<K, V> {
    (0..count)
        .map(|_| Mutex::new(LruCache::new(capacity)))
        .collect()
}

pub(super) struct HousePlans(Shards<Point, HousePlanEntry>);

impl Default for HousePlans {
    fn default() -> Self {
        Self(shards(HOUSE_PLAN_SHARDS, HOUSE_PLANS_PER_SHARD))
    }
}

impl HousePlans {
    pub(super) fn get(
        &self,
        world: &RegionalWorld,
        lot: BuildingLot,
        cellar: bool,
    ) -> Arc<BuildingPlan> {
        let shard = &self.0[point_shard(lot.door)];
        if let Some((old, had_cellar, plan)) = shard.lock().get(&lot.door)
            && *old == lot
            && *had_cellar == cellar
        {
            return Arc::clone(plan);
        }
        let mut plan = world.base_lot(lot, cellar);
        if plan.resolved_storeys.is_none() {
            plan.resolved_storeys = Some(Box::new(plan_building(&plan)));
        }
        // District rasterization owns grade walls. Furnish grade and upstairs
        // here; new partitions on these lots belong on independently resolved uppers.
        if lot.is_single_house_candidate() {
            room_fit::furnish(
                world.seed,
                world.version(),
                &mut plan,
                false,
                world.version() >= super::UPPER_HOME_REGION_GENERATOR_VERSION
                    && lot.is_attached_row(),
            );
        }
        if lot.is_attached_row() {
            crate::furnishing::upper_home::fit_row(world.seed, world.version(), &mut plan);
        }
        if world.version() >= super::UPPER_FRONTAGE_REGION_GENERATOR_VERSION
            && (lot.is_attached_row()
                || !plan.dwellings.is_empty()
                    && (lot.has_fitted_shop() || plan.storefront.is_some()))
        {
            crate::furnishing::upper_home::fit_shop(world.version(), &mut plan);
            if plan
                .resolved_storeys
                .as_deref()
                .is_some_and(|s| !s.upper_home.is_empty())
            {
                let neighbors = neighboring_upper_cells(world, &plan);
                let approach = lot.outward_from_door(1);
                let street = (approach.x - lot.door.x, approach.y - lot.door.y);
                crate::furnishing::upper_home::frontage::fit(&mut plan, &neighbors, street);
            }
        }
        crate::furnishing::seating::furnish(world.seed, world.version(), &mut plan);
        if plan.detached_family.is_some() || plan.kind == crate::BuildingKind::Apartment {
            crate::furnishing::kitchen::fit(world.seed, world.version(), &mut plan, false);
        }
        crate::furnishing::domestic::fit(world.seed, world.version(), &mut plan);
        crate::furnishing::domestic::fit_bedrooms(world.seed, world.version(), &mut plan);
        world.fit_roof_service(&mut plan);
        let plan = Arc::new(plan);
        self.0[point_shard(lot.door)]
            .lock()
            .insert(lot.door, (lot, cellar, Arc::clone(&plan)));
        plan
    }
}

/// Frontages in one district block are bounded by public streets. Read the
/// adjacent lots' structural upper plans before any furniture is generated.
fn neighboring_upper_cells(
    world: &RegionalWorld,
    b: &BuildingPlan,
) -> std::collections::BTreeSet<crate::storeys::StoreyPosition> {
    let mut cells = std::collections::BTreeSet::new();
    let Some(anchor) = world.atlas.sample(b.door).and_then(|s| s.settlement) else {
        return cells;
    };
    let district = world.district(anchor);
    let mut min = b.door;
    let mut max = b.door;
    for p in &b.tiles {
        min.x = min.x.min(p.x);
        min.y = min.y.min(p.y);
        max.x = max.x.max(p.x);
        max.y = max.y.max(p.y);
    }
    let min = Point::new(min.x - 2, min.y - 2);
    let max = Point::new(max.x + 3, max.y + 3);
    for neighbor in world
        .live_lots_in(district, district.block_at(b.door), anchor, min, max)
        .filter(|n| n.door != b.door)
    {
        let mut neighbor = neighbor.plan();
        if neighbor.storeys < 2 {
            continue;
        }
        let floors = neighbor
            .resolved_storeys
            .take()
            .unwrap_or_else(|| Box::new(plan_building(&neighbor)));
        for f in floors.floors.into_iter().filter(|f| f.level > 0) {
            cells.extend(f.cells.into_iter().map(|c| crate::storeys::StoreyPosition {
                level: f.level,
                point: c.point,
            }));
        }
    }
    cells
}

type Key = (u32, Point);

pub(super) struct BlockCache<T> {
    shards: Shards<Key, Option<T>>,
}

impl<T: Clone> BlockCache<T> {
    #[inline]
    fn shard(&self, key: Key) -> &Mutex<LruCache<Key, Option<T>>> {
        let idx = (key.0.wrapping_mul(131) ^ (key.1.x as u32).wrapping_mul(31) ^ key.1.y as u32)
            as usize
            & (BLOCK_CACHE_SHARDS - 1);
        &self.shards[idx]
    }

    pub(super) fn fit(&self, key: Key, compute: impl FnOnce() -> Option<T>) -> Option<T> {
        let shard = self.shard(key);
        if let Some(fit) = shard.lock().get(&key) {
            return fit.clone();
        }
        let fit = compute();
        let mut cache = shard.lock();
        if let Some(existing) = cache.get(&key) {
            return existing.clone();
        }
        cache.insert(key, fit.clone());
        fit
    }

    pub(super) fn get_or_insert(&self, key: Key, compute: impl FnOnce() -> T) -> T {
        let shard = self.shard(key);
        if let Some(Some(hit)) = shard.lock().get(&key) {
            return hit.clone();
        }
        let value = compute();
        let mut cache = shard.lock();
        if let Some(Some(existing)) = cache.get(&key) {
            return existing.clone();
        }
        cache.insert(key, Some(value.clone()));
        value
    }

    pub(super) fn remove(&self, key: Key) -> bool {
        self.shard(key).lock().remove(&key).is_some()
    }

    pub(super) fn clear(&self) {
        for shard in &self.shards {
            shard.lock().clear();
        }
    }
}

impl<T> Default for BlockCache<T> {
    fn default() -> Self {
        Self {
            shards: shards(BLOCK_CACHE_SHARDS, BLOCKS_PER_SHARD),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_plan_only_builds_a_resident_key_once_and_readers_survive_eviction() {
        use std::sync::{
            Barrier,
            atomic::{AtomicUsize, Ordering},
        };
        let plans: SharedPlanCache<u32, [usize]> = SharedPlanCache::new(1);
        let barrier = Barrier::new(8);
        let builds = AtomicUsize::new(0);
        std::thread::scope(|s| {
            let threads = (0..8)
                .map(|_| {
                    s.spawn(|| {
                        barrier.wait();
                        plans.get_or_init(1, || Arc::from([builds.fetch_add(1, Ordering::Relaxed)]))
                    })
                })
                .collect::<Vec<_>>();
            let views = threads
                .into_iter()
                .map(|t| t.join().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(builds.load(Ordering::Relaxed), 1);
            assert!(views.iter().all(|v| Arc::ptr_eq(v, &views[0])));
            plans.get_or_init(2, || Arc::from([2]));
            let rebuilt = plans.get_or_init(1, || Arc::from([3]));
            assert_eq!(&*views[0], &[0]);
            assert_eq!(&*rebuilt, &[3]);
        });
    }

    #[test]
    fn moving_a_region_does_not_move_or_resize_its_cache_shards() {
        use std::mem::size_of;
        assert_eq!(size_of::<HousePlans>(), size_of::<Box<[u8]>>());
        assert_eq!(size_of::<BlockCache<u32>>(), size_of::<Box<[u8]>>());
        let houses = HousePlans::default();
        assert_eq!(houses.0.len(), HOUSE_PLAN_SHARDS);
        assert_eq!(
            houses.0.iter().map(|s| s.lock().cap).sum::<usize>(),
            MAX_HOUSE_PLANS
        );
        let cache = BlockCache::<u32>::default();
        assert_eq!(cache.shards.len(), BLOCK_CACHE_SHARDS);
        assert_eq!(
            cache.shards.iter().map(|s| s.lock().cap).sum::<usize>(),
            MAX_CACHED_BLOCKS
        );
        let key = (12, Point::new(-37, 54));
        let slot = std::ptr::from_ref(cache.shard(key));
        assert_eq!(cache.fit(key, || Some(10)), Some(10));
        let moved = Box::new(cache);
        assert!(std::ptr::eq(slot, moved.shard(key)));
        assert_eq!(moved.fit(key, || panic!("lost a resident block")), Some(10));
        let empty = (13, key.1);
        assert_eq!(moved.fit(empty, || None), None);
        assert_eq!(moved.fit(empty, || panic!("lost an empty block")), None);
        moved.clear();
        assert!(std::ptr::eq(slot, moved.shard(key)));
        assert_eq!(moved.fit(key, || Some(11)), Some(11));
        assert_eq!(moved.fit(empty, || Some(13)), Some(13));
        assert_eq!(moved.get_or_insert(key, || panic!("lost cached value")), 11);
        let fresh = (14, key.1);
        assert_eq!(moved.get_or_insert(fresh, || 99), 99);
        assert_eq!(
            moved.get_or_insert(fresh, || panic!("recomputed cached value")),
            99
        );
    }

    #[test]
    fn lru_cache_evicts_least_recently_used_in_o1() {
        let mut cache = LruCache::new(2);
        cache.insert(1, "a");
        cache.insert(2, "b");
        // Touch key 1 so key 2 becomes LRU.
        assert_eq!(cache.get(&1), Some(&"a"));
        cache.insert(3, "c");
        assert_eq!(cache.get(&2), None);
        assert_eq!(cache.get(&1), Some(&"a"));
        assert_eq!(cache.get(&3), Some(&"c"));
        // Update existing key 1 and touch it.
        cache.insert(1, "a2");
        cache.insert(4, "d");
        assert_eq!(cache.get(&3), None);
        assert_eq!(cache.get(&1), Some(&"a2"));
        assert_eq!(cache.get(&4), Some(&"d"));
    }

    #[test]
    fn lru_cache_remove_preserves_order_and_reclaims_capacity() {
        let mut cache = LruCache::new(3);
        assert_eq!(cache.remove(&1), None);

        cache.insert(1, "a");
        assert_eq!(cache.remove(&1), Some("a"));
        assert_eq!(cache.get(&1), None);

        // Fill to capacity: LRU order head -> 3 -> 2 -> 1 <- tail.
        cache.insert(1, "a");
        cache.insert(2, "b");
        cache.insert(3, "c");

        // Remove middle node (idx 1, swap_remove moves idx 2 -> idx 1).
        assert_eq!(cache.remove(&2), Some("b"));
        assert_eq!(cache.remove(&2), None);
        assert_eq!(cache.get(&1), Some(&"a"));
        assert_eq!(cache.get(&3), Some(&"c"));

        // Reclaimed slot must allow inserting a 3rd entry without evicting 1 or 3.
        cache.insert(4, "d");
        assert_eq!(cache.get(&1), Some(&"a"));
        assert_eq!(cache.get(&3), Some(&"c"));
        assert_eq!(cache.get(&4), Some(&"d"));

        // Touch 1 so LRU order is head -> 1 -> 4 -> 3 <- tail; inserting 5 evicts 3.
        assert_eq!(cache.get(&1), Some(&"a"));
        cache.insert(5, "e");
        assert_eq!(cache.get(&3), None);
        assert_eq!(cache.get(&1), Some(&"a"));
        assert_eq!(cache.get(&4), Some(&"d"));
        assert_eq!(cache.get(&5), Some(&"e"));

        // Drain all entries from a full cache and verify fresh inserts work cleanly.
        assert_eq!(cache.remove(&1), Some("a"));
        assert_eq!(cache.remove(&5), Some("e"));
        assert_eq!(cache.remove(&4), Some("d"));
        assert_eq!(cache.get(&4), None);

        cache.insert(10, "x");
        cache.insert(11, "y");
        cache.insert(12, "z");
        assert_eq!(cache.get(&10), Some(&"x"));
        assert_eq!(cache.get(&11), Some(&"y"));
        assert_eq!(cache.get(&12), Some(&"z"));
    }

    #[test]
    fn block_cache_remove_invalidates_only_targeted_block() {
        let cache = BlockCache::<u32>::default();
        let target = (7, Point::new(3, -5));
        // Shares the exact same shard as `target` because `64 == BLOCK_CACHE_SHARDS`.
        let same_shard = (7, Point::new(3, -5 + BLOCK_CACHE_SHARDS as i32));
        let sibling_block = (7, Point::new(4, -5));
        let other_settlement = (8, Point::new(3, -5));
        assert!(std::ptr::eq(cache.shard(target), cache.shard(same_shard)));

        assert_eq!(cache.get_or_insert(target, || 100), 100);
        assert_eq!(cache.get_or_insert(same_shard, || 200), 200);
        assert_eq!(cache.get_or_insert(sibling_block, || 300), 300);
        assert_eq!(cache.get_or_insert(other_settlement, || 400), 400);

        assert!(cache.remove(target));
        assert!(!cache.remove(target));

        // Targeted block recomputes; unrelated blocks (including same-shard) stay resident.
        assert_eq!(cache.get_or_insert(target, || 101), 101);
        assert_eq!(
            cache.get_or_insert(same_shard, || panic!("same-shard block evicted")),
            200
        );
        assert_eq!(
            cache.get_or_insert(sibling_block, || panic!("sibling block evicted")),
            300
        );
        assert_eq!(
            cache.get_or_insert(other_settlement, || panic!("other settlement evicted")),
            400
        );
    }
}
