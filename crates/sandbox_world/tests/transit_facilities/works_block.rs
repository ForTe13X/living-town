#[allow(unused_imports)]
use crate::common::venue_walk;
#[allow(unused_imports)]
use crate::common::works_block_visit;

#[test]
fn mill_workers_deliver_boards_along_the_same_lane_that_a_player_can_walk() {
    let region = worldgen::regional::RegionalWorld::with_version(170219, 52).unwrap();
    works_block_visit::visit(region, |_, _| {});
    works_block_visit::sparse_visit(
        worldgen::regional::RegionalWorld::with_version(191, 52).unwrap(),
        |_, _| {},
    );
}

#[test]
fn receiving_mesh_blocks_crossing_and_the_fitted_gate_stays_walkable() {
    use sandbox_world::Sandbox;
    use worldgen::{
        Point,
        regional::{CLINICAL_PRIVACY_REGION_GENERATOR_VERSION, RegionalWorld},
    };

    let region = RegionalWorld::new(57241).unwrap();
    let warehouse = region.works_tenant_at(Point::new(100877, 291558)).unwrap();
    let layout = warehouse.warehouse_layout().unwrap();
    let [a, b] = layout.partition[0];
    let [c, d] = layout.openings[0];
    let mut world = Sandbox::from_region_at(region, a).unwrap();
    let mut before =
        Sandbox::new_region_at_version(57241, CLINICAL_PRIVACY_REGION_GENERATOR_VERSION, a)
            .unwrap();
    assert!(before.step(b.x - a.x, b.y - a.y));
    assert!(world.is_walkable(a) && world.is_walkable(b));
    assert!(!world.step(b.x - a.x, b.y - a.y));
    assert!(world.can_step_between(c, d) && world.can_step_between(d, c));
    let saved = world.to_json().unwrap();
    let loaded = world.restore_json(&saved).unwrap();
    assert_eq!(loaded.to_json().unwrap(), saved);
    assert!(!loaded.can_step_between(a, b));
}
