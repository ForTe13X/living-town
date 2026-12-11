use sandbox_world::{Sandbox, WorldSource};
use worldgen::{
    Point,
    regional::{FRONTAGE_OPERATIONS_REGION_GENERATOR_VERSION as VERSION, FrontageOperationKind},
    storeys::StoreyPosition,
};

#[test]
fn signed_frontage_fixtures_keep_stock_at_their_operator_through_a_cold_save() {
    use FrontageOperationKind::{ServiceBench, ShopCounter};

    for (seed, stand, kind) in [
        (21911, Point::new(7076, -296558), ServiceBench),
        (42, Point::new(116875, 292924), ShopCounter),
    ] {
        let mut world = Sandbox::new_region_at_version(seed, VERSION, stand).unwrap();
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("ordinary regional frontage");
        };
        let operation = region.frontage_operation_at(stand).unwrap();
        assert_eq!(operation.kind, kind);
        assert_eq!(operation.approach, stand);
        assert!(world.active_building_plan().is_none());
        assert!(
            world
                .buildings_in_chunk(operation.yard.operator.chunk())
                .iter()
                .any(|plan| plan.id == operation.yard.operator)
        );

        let original = world.nearby_stock().unwrap();
        let at = StoreyPosition {
            point: operation.fixture,
            level: 0,
        };
        assert_eq!(original.at, at);
        assert_eq!(original.facing, operation.facing);
        let item = original.stacks[0].item;
        let quantity = original.stacks[0].quantity;
        let read = |world: &Sandbox| {
            world
                .outdoor_stock(at.point)
                .unwrap()
                .stacks
                .iter()
                .find(|stack| stack.item == item)
                .map_or(0, |stack| stack.quantity)
        };

        let (dx, dy) = (stand.x - at.point.x, stand.y - at.point.y);
        assert!(!world.step(-dx, -dy));
        assert!(world.step(dx, dy));
        assert!(!world.take_item(at, item));
        assert!(world.step(-dx, -dy));
        assert!(world.take_item(at, item));
        assert_eq!(read(&world), quantity - 1);
        let saved = world.to_json().unwrap();
        let mut cold = Sandbox::from_json(&saved).unwrap();
        assert_eq!(cold.to_json().unwrap(), saved);
        assert!(cold.put_item(at, item));
        assert_eq!(read(&cold), quantity);
        assert!(cold.inventory().is_empty());

        let mut mislabeled: serde_json::Value = serde_json::from_str(&saved).unwrap();
        mislabeled["stock"]["changes"][0]["at"]["level"] = 1.into();
        assert!(cold.restore_json(&mislabeled.to_string()).is_err());
    }
}
