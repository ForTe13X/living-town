use sandbox_world::{Sandbox, stock::ItemKind};
use worldgen::{
    Point, regional::FARM_WORK_COURT_REGION_GENERATOR_VERSION as VERSION, storeys::StoreyPosition,
};

fn visit(seed: u64, bench: Point, stand: Point, item: ItemKind, quantity: u16) {
    let at = StoreyPosition {
        point: bench,
        level: 0,
    };
    let mut world = Sandbox::new_region_at_version(seed, VERSION, stand).unwrap();
    assert!(world.active_building_plan().is_none());
    let read = |world: &Sandbox| {
        world
            .farm_workbench_stock(bench)
            .unwrap()
            .stacks
            .iter()
            .find(|stack| stack.item == item)
            .map_or(0, |stack| stack.quantity)
    };
    assert_eq!(world.nearby_stock().unwrap().at, at);
    assert_eq!(read(&world), quantity);
    let (dx, dy) = (bench.x - stand.x, bench.y - stand.y);
    assert!(!world.step(dx, dy));
    assert!(world.step(dy, -dx));
    assert!(!world.take_item(at, item));
    assert!(world.step(-dy, dx));
    assert!(world.take_item(at, item));
    assert_eq!(read(&world), quantity - 1);
    let saved = world.to_json().unwrap();
    let mut cold = Sandbox::from_json(&saved).unwrap();
    assert_eq!(cold.to_json().unwrap(), saved);
    assert!(
        cold.inventory()
            .iter()
            .any(|stack| stack.item == item && stack.quantity == 1)
    );
    assert!(cold.put_item(at, item));
    assert_eq!(read(&cold), quantity);
    assert!(cold.inventory().is_empty());

    let mut altered: serde_json::Value = serde_json::from_str(&saved).unwrap();
    altered["stock"]["changes"][0]["at"]["level"] = 1.into();
    assert!(Sandbox::from_json(&altered.to_string()).is_err());
}

#[test]
fn outdoor_workbenches_keep_finite_custody_across_a_cold_save() {
    visit(
        42,
        Point::new(-106380, -299197),
        Point::new(-106380, -299196),
        ItemKind::Apple,
        2,
    );
    visit(
        731,
        Point::new(-116424, -298125),
        Point::new(-116423, -298125),
        ItemKind::Wrench,
        1,
    );
    let mut archived =
        Sandbox::new_region_at_version(42, VERSION - 1, Point::new(-106380, -299196)).unwrap();
    assert!(archived.nearby_stock().is_none());
    assert!(archived.step(0, -1));
}
