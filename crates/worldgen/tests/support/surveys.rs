//! Read-only site surveys shared within one test binary.
//! Use direct constructors for independent generation, replay, cache and
//! cold-start checks. Those deliberately exercise a fresh build.
use parking_lot::Mutex;
use std::sync::{Arc, OnceLock};
use worldgen::regional::{REGION_GENERATOR_VERSION, RegionalWorld};

pub(super) fn current(seed: u64) -> Arc<RegionalWorld> {
    version(seed, REGION_GENERATOR_VERSION)
}

pub(super) fn version(seed: u64, version: u32) -> Arc<RegionalWorld> {
    type Slot = Arc<OnceLock<Arc<RegionalWorld>>>;
    type Entry = ((u64, u32), Slot);
    // Keep a small working set across read-only tests. Longer sweeps
    // must not leave every seed and historical version alive until exit.
    const KEEP: usize = 8;
    static MAPS: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
    let key = (seed, version);
    let mut maps = MAPS.lock();
    let slot = maps
        .iter()
        .position(|entry| entry.0 == key)
        .map(|i| maps.remove(i).1)
        .unwrap_or_default();
    maps.push((key, slot.clone()));
    let excess = maps.len().saturating_sub(KEEP);
    // A building or waiting thread holds the slot. Readers hold the
    // world. Leave both alone even when every survey is busy.
    let evicted: Vec<_> = maps
        .extract_if(.., |(_, s)| {
            Arc::strong_count(s) == 1 && s.get().is_none_or(|w| Arc::strong_count(w) == 1)
        })
        .take(excess)
        .collect();
    drop(maps);
    // Release whole regions outside the lock, before the next allocation.
    drop(evicted);

    slot.get_or_init(|| {
        Arc::new(
            RegionalWorld::with_version(seed, version).unwrap_or_else(|| {
                panic!("could not generate survey seed {seed}, world version {version}")
            }),
        )
    })
    .clone()
}
