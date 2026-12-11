use sandbox_world::{ActionResult, Sandbox, WORLD_TICK, inhabitants::Activity, stock::ItemKind};
use std::collections::BTreeMap;
use worldgen::{
    Point, PropRole, RoomKind,
    regional::{RegionalWorld, TRACT_COMPOUND_REGION_GENERATOR_VERSION},
    storeys::FloorCellKind,
};

#[allow(unused_imports)]
use crate::common::venue_walk;

#[test]
fn a_tract_shop_employee_eats_staff_food_with_the_sales_apple_left_in_place() {
    let region = RegionalWorld::with_version(42, TRACT_COMPOUND_REGION_GENERATOR_VERSION).unwrap();
    let compound = region
        .tract_compounds()
        .find(|c| c.id == Point::new(31212, 293550))
        .expect("north-facing seed-42 compound");
    let shop = compound.produce;
    let [dx, dy] = compound.forward;
    let before_door = Point::new(shop.entrance.x - dx, shop.entrance.y - dy);
    let mut world = Sandbox::from_region_at(region, before_door).unwrap();
    assert_eq!(world.interact(shop.entrance), ActionResult::DoorOpened);
    assert!(world.step(dx, dy));
    assert_eq!(world.active_building_plan().unwrap().id, shop.entrance);

    let floor = world.active_interior().unwrap().floor(0).unwrap().clone();
    let staff_door = floor
        .cells
        .iter()
        .find(|c| {
            c.kind == FloorCellKind::Door && c.point != shop.entrance && c.point != shop.receiving
        })
        .expect("interior stockroom threshold")
        .point;
    // Open the real stockroom door and leave the receiving aisle clear while
    // the normal clock advances the employee's work and meal schedule.
    venue_walk::walk(&mut world, &floor, staff_door);
    venue_walk::walk(&mut world, &floor, shop.entrance);
    assert!(world.door_open(staff_door));

    let initial = world.active_stock();
    let sales = initial
        .iter()
        .find(|c| c.at.point == shop.counter && c.room == RoomKind::Retail)
        .expect("signed produce counter");
    assert!(
        sales
            .stacks
            .iter()
            .any(|s| s.item == ItemKind::Apple && s.quantity > 0)
    );
    let provisions = initial
        .iter()
        .find(|c| c.room == RoomKind::Staff && c.role == PropRole::Counter)
        .expect("staff food counter");
    let staff_side = venue_walk::adjacent(provisions.at.point)[usize::from(provisions.facing)];
    let food_units = |stock: &sandbox_world::stock::StockContainer| {
        stock
            .stacks
            .iter()
            .filter(|s| s.item.is_food())
            .map(|s| u32::from(s.quantity))
            .sum::<u32>()
    };
    let before = food_units(provisions);
    assert!(before > 0);

    let mut employee_meal = false;
    for _ in 0..96 {
        let previous_meals: BTreeMap<_, _> = world
            .inhabitants()
            .into_iter()
            .map(|person| (person.id, person.meals))
            .collect();
        world.advance_time(WORLD_TICK);
        let stock = world.active_stock();
        let counter = stock.iter().find(|c| c.at == sales.at).unwrap();
        assert_eq!(
            counter.stacks,
            sales.stacks,
            "sales stock at tick {}",
            world.inhabitant_tick()
        );

        let current = stock.iter().find(|c| c.at == provisions.at).unwrap();
        if food_units(current) < before {
            assert_eq!(food_units(current), before - 1);
            let employees = world.inhabitants();
            assert!(
                employees.iter().any(|employee| {
                    employee.at.point == staff_side
                        && employee.at.level == provisions.at.level
                        && employee.activity == Activity::Eating
                        && employee.meals
                            == previous_meals.get(&employee.id).copied().unwrap_or(0) + 1
                }),
                "staff food left its counter without an employee meal: {employees:?}",
            );
            employee_meal = true;
            break;
        }
    }
    assert!(
        employee_meal,
        "ordinary shift never consumed the staff provisions"
    );
    assert!(world.inventory().is_empty());
}
