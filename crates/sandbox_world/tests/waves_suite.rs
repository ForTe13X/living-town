//! Residents share a procedural map, never a live simulation. Keep the
//! timing checks in step_budget so the long walks cannot contend with them.
#[path = "common/lifetime.rs"]
mod lifetime;
#[path = "waves_suite/wave4_routines_and_long_horizon.rs"]
mod wave4_routines_and_long_horizon;
#[path = "waves_suite/wave5_living_economy_and_routines.rs"]
mod wave5_living_economy_and_routines;
#[path = "waves_suite/wave6_deep_needs_and_laboring_world.rs"]
mod wave6_deep_needs_and_laboring_world;

use sandbox_world::{Sandbox, WorldSource};
use std::sync::{Arc, LazyLock};
use worldgen::regional::{PCG_V3_REGION_GENERATOR_VERSION, WorldFeatures};

/// Reuse the v300 county across independent household calendars. The
/// single-use v300 seeds can release their maps when their walks finish.
fn county() -> Sandbox {
    static SOURCE: LazyLock<Arc<WorldSource>> = LazyLock::new(|| {
        Sandbox::new_region_v2(42)
            .expect("v300 regional world")
            .shared_worldgen()
    });
    Sandbox::from_source(Arc::clone(&SOURCE))
}

fn v400(seed: u64, megaprojects: bool) -> Sandbox {
    let mut features = WorldFeatures::for_version(PCG_V3_REGION_GENERATOR_VERSION);
    features.megaprojects = megaprojects;
    Sandbox::new_region_with_features(seed, PCG_V3_REGION_GENERATOR_VERSION, features)
        .expect("v400 non-grid regional world")
}
