//! Shared immutable geography, one independent game per client scenario.
use std::sync::{Arc, OnceLock};

use sandbox_world::{Sandbox, WorldSource};
use worldgen::regional::{PCG_V2_REGION_GENERATOR_VERSION, RegionalWorld};

pub fn region_v2() -> Sandbox {
    static REGION: OnceLock<Arc<WorldSource>> = OnceLock::new();
    let source = REGION.get_or_init(|| {
        let region = RegionalWorld::load_or_build_cached(42, PCG_V2_REGION_GENERATOR_VERSION)
            .expect("v300 test world");
        Arc::new(WorldSource::Region(Box::new(region)))
    });
    Sandbox::from_source(Arc::clone(source))
}
