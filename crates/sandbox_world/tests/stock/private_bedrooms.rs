use sandbox_world::{
    Sandbox,
    stock::{ItemKind, ItemStack, StockContainer},
};
use worldgen::{
    Point, PropRole, RoomKind,
    regional::DOMESTIC_BEDROOM_PROGRAM_REGION_GENERATOR_VERSION as VERSION,
    storeys::StoreyPosition,
};

fn quantity(stacks: &[ItemStack], item: ItemKind) -> u16 {
    stacks
        .iter()
        .find(|stack| stack.item == item)
        .map_or(0, |stack| stack.quantity)
}

fn cabinet(world: &Sandbox, at: StoreyPosition) -> StockContainer {
    world
        .stock_within_reach()
        .into_iter()
        .find(|bin| bin.at == at)
        .unwrap()
}

fn take_and_cold_return(mut world: Sandbox, point: Point, stand: Point) -> Sandbox {
    let at = StoreyPosition {
        point,
        level: world.player_level(),
    };
    assert_eq!(world.player(), stand);
    assert!(!world.is_walkable(point));
    assert!(!world.can_step_between(stand, point));
    let before = cabinet(&world, at);
    assert_eq!(before.room, RoomKind::Rest);
    assert_eq!(before.role, PropRole::Shelf);
    assert_eq!(before.capacity(), 6);
    assert!(!before.wall_mounted);
    assert!(before.stacks.iter().all(|s| matches!(
        s.item,
        ItemKind::Notebook | ItemKind::Cloth | ItemKind::Pencil | ItemKind::Spool
    )));
    let stack = before.stacks[0];
    let carried = quantity(&world.inventory(), stack.item);
    assert!(world.take_item(at, stack.item));
    assert_eq!(quantity(&world.inventory(), stack.item), carried + 1);
    assert_eq!(
        quantity(&cabinet(&world, at).stacks, stack.item),
        stack.quantity - 1
    );
    let saved = world.to_json().unwrap();
    let mut loaded = Sandbox::from_json(&saved).unwrap();
    assert_eq!(loaded.to_json().unwrap(), saved);
    assert_eq!(cabinet(&loaded, at), cabinet(&world, at));
    assert!(loaded.put_item(at, stack.item));
    assert_eq!(cabinet(&loaded, at), before);
    assert_eq!(quantity(&loaded.inventory(), stack.item), carried);
    loaded
}

#[test]
fn a_grade_dressing_bay_and_upstairs_wardrobe_keep_stock_custody_at_their_signed_contacts() {
    let stand = Point::new(63026, -212319);
    let side = Point::new(63025, -212320);
    let mut world = Sandbox::new_region_at_version(42, VERSION, side).unwrap();
    let primary = StoreyPosition {
        point: Point::new(63025, -212319),
        level: 0,
    };
    assert!(world.is_walkable(side));
    assert!(
        world
            .stock_on_floor(0)
            .into_iter()
            .any(|bin| bin.at == primary)
    );
    assert!(
        !world
            .stock_within_reach()
            .into_iter()
            .any(|bin| bin.at == primary)
    );
    assert!(!world.take_item(primary, ItemKind::Cloth));
    assert!(world.step(1, 0));
    assert!(world.step(0, 1));
    let mut world = take_and_cold_return(world, Point::new(63025, -212319), stand);
    assert!(world.step(0, 1));
    let joined = StoreyPosition {
        point: Point::new(63025, -212318),
        level: 0,
    };
    assert_eq!(cabinet(&world, joined).capacity(), 6);
    assert!(!world.is_walkable(joined.point));

    let world =
        Sandbox::new_region_at_version(20261117, VERSION, Point::new(118811, 87790)).unwrap();
    let stand = Point::new(118816, 87777);
    let mut snap: serde_json::Value = serde_json::from_str(&world.to_json().unwrap()).unwrap();
    snap["player"] = serde_json::to_value(stand).unwrap();
    snap["player_level"] = 1.into();
    let upper = world.restore_json(&snap.to_string()).unwrap();
    let upper = take_and_cold_return(upper, Point::new(118816, 87778), stand);
    assert_eq!(upper.player_level(), 1);
}
