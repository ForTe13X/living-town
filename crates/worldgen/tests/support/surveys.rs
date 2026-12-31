//! Read-only site surveys shared within one integration test binary.
//! Use direct constructors for independent generation, replay, cache and
//! cold-start checks. Those deliberately exercise a fresh build.
use parking_lot::Mutex;
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};
use worldgen::regional::{REGION_GENERATOR_VERSION, RegionalWorld};

pub(super) fn current(seed: u64) -> Arc<RegionalWorld> {
    version(seed, REGION_GENERATOR_VERSION)
}

pub(super) fn version(seed: u64, version: u32) -> Arc<RegionalWorld> {
    type Slot = Arc<OnceLock<Arc<RegionalWorld>>>;
    static MAPS: Mutex<BTreeMap<(u64, u32), Slot>> = Mutex::new(BTreeMap::new());
    // Release the table before building. Unrelated surveys can run in parallel.
    let slot = MAPS.lock().entry((seed, version)).or_default().clone();
    slot.get_or_init(|| {
        Arc::new(
            RegionalWorld::with_version(seed, version).unwrap_or_else(|| {
                panic!("could not generate survey seed {seed}, world version {version}")
            }),
        )
    })
    .clone()
}
