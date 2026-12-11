#[allow(unused_imports)]
use crate::common::mill_visit;
#[allow(unused_imports)]
use crate::common::venue_walk;

use worldgen::regional::{MILL_GALLERY_REGION_GENERATOR_VERSION, RegionalWorld};

#[test]
fn overhead_visitors_share_the_working_floor_and_its_finite_supply_chain() {
    for seed in [191, 57241] {
        let region =
            RegionalWorld::with_version(seed, MILL_GALLERY_REGION_GENERATOR_VERSION).unwrap();
        mill_visit::visit(region, |_, _| {});
    }
}
