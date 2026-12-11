use super::*;
use crate::WORLD_TICK;
use serde_json::{Value, json};
use worldgen::regional::{IndustrialSite, RegionalWorld, WorksDistrictKind};

fn bin(world: &Sandbox, fixture: Point) -> StockContainer {
    world
        .active_stock()
        .into_iter()
        .find(|s| s.at == grade(fixture))
        .unwrap()
}

fn boards(world: &Sandbox, fixture: Point) -> u16 {
    bin(world, fixture)
        .stacks
        .iter()
        .find(|s| s.item == ItemKind::Board)
        .map_or(0, |s| s.quantity)
}

fn accessible(world: &Sandbox, at: StoreyPosition) -> StoreyPosition {
    let floor = world.active_interior().unwrap().floor(0).unwrap();
    (0..4)
        .map(|side| grade(offset(at.point, side)))
        .find(|&s| world.is_walkable(s.point) && world.fixture_accessible(floor, at.point, s))
        .unwrap()
}

fn fill(world: &mut Sandbox, station: Station, reserved: &[Point]) {
    let fixture = grade(station.fixture);
    let current = bin(world, station.fixture);
    let occupied: u16 = current.stacks.iter().map(|s| s.quantity).sum();
    let mut remaining = current.capacity() - occupied;
    for other in world.active_stock().into_iter().filter(|s| {
        s.role == PropRole::Shelf && s.room == RoomKind::Storage && !reserved.contains(&s.at.point)
    }) {
        let stand = accessible(world, other.at);
        for stack in other.stacks {
            for _ in 0..remaining.min(stack.quantity) {
                assert!(world.restore_position(stand));
                assert!(world.take_item(other.at, stack.item));
                assert!(world.restore_position(grade(station.stand)));
                assert!(world.put_item(fixture, stack.item));
                remaining -= 1;
            }
        }
        if remaining == 0 {
            break;
        }
    }
    assert_eq!(remaining, 0);
    assert!(!bin(world, station.fixture).has_space());
}

fn make_space(world: &mut Sandbox, station: Station) {
    let item = bin(world, station.fixture)
        .stacks
        .iter()
        .find(|stack| stack.item != ItemKind::Board)
        .unwrap()
        .item;
    assert!(world.restore_position(grade(station.stand)));
    assert!(world.take_item(grade(station.fixture), item));
    assert!(bin(world, station.fixture).has_space());
}

fn advance_to(world: &mut Sandbox, tick: u64) {
    world.advance_time(WORLD_TICK * u32::try_from(tick - world.inhabitant_tick()).unwrap());
}

fn deliver(world: &mut Sandbox, mill: IndustrialSite, start: Point, road: Point, source: Station) {
    assert!(world.restore_position(grade(start)));
    world.order_produce(mill.id, world.inhabitant_tick());
    let order = world.produce_in_transit()[0];
    assert!(world.restore_position(grade(road)));
    advance_to(world, order.due);
    assert!(world.produce_received().contains(&order));
    assert!(world.restore_position(grade(start)));
    let output = world
        .active_stock()
        .into_iter()
        .find(|s| s.room == RoomKind::Storage && s.role == PropRole::Shelf && s.at != order.rack)
        .unwrap()
        .at;
    let input_side = accessible(world, order.rack);
    let output_side = accessible(world, output);
    for _ in 0..3 {
        assert!(world.withdraw_stock(mill.id, order.rack, input_side, ItemKind::Timber));
        let mut parcel = Some(ItemKind::Timber);
        assert!(world.operate_machine(crate::stock::Process::Saw, &mut parcel));
        assert!(world.operate_machine(crate::stock::Process::Plane, &mut parcel));
        assert_eq!(parcel, Some(ItemKind::Board));
        assert!(world.deposit_stock(mill.id, output, output_side, ItemKind::Board));
    }
    let tick = world.inhabitant_tick();
    world.dispatch_finished(mill.id, output, output_side, ItemKind::Board, tick);
    let freight = world.freight_in_transit()[0].clone();
    assert_eq!(freight.receiver, grade(source.fixture));
    assert_eq!(freight.quantity, 2);
    assert!(world.restore_position(grade(road)));
    advance_to(world, freight.due);
    assert!(world.freight_in_transit().is_empty());
    assert_eq!(world.freight_delivered().get(&ItemKind::Board), Some(&2));
}

fn keeper(world: &Sandbox) -> super::super::Resident {
    world
        .inhabitants()
        .into_iter()
        .find(|person| person.warehouse_work.is_some())
        .expect("the generated keeper runs the fitted timetable")
}

fn until_event(
    world: &mut Sandbox,
    required: WarehouseAction,
    after: u64,
    mut resumed: Option<&mut Sandbox>,
) -> WarehouseEvent {
    for _ in 0..320 {
        world.advance_inhabitants();
        let resident = keeper(world);
        if let Some(copy) = &mut resumed {
            copy.advance_inhabitants();
            assert_eq!(resident, keeper(copy));
            assert_eq!(world.to_json().unwrap(), copy.to_json().unwrap());
        }
        if let Some(event) = resident.warehouse_work.unwrap().last_event
            && event.tick > after
            && event.contact.action == required
        {
            assert_eq!(resident.at, event.contact.stand);
            return event;
        }
    }
    panic!(
        "keeper did not {required:?} after tick {after}: {:?}",
        keeper(world)
    );
}

#[test]
fn warehouse_keeper_preserves_board_custody_across_meal_backpressure_and_cold_reload() {
    let region =
        RegionalWorld::with_version(57241, WAREHOUSE_KEEPER_REGION_GENERATOR_VERSION).unwrap();
    let district = region
        .works_visit(WorksDistrictKind::ArterialBlock)
        .unwrap();
    let address = district
        .tenants
        .iter()
        .find(|a| a.receiving_routes().count() == 2)
        .unwrap();
    let building = address.plan().clone();
    let floor = building
        .resolved_storeys
        .as_deref()
        .unwrap()
        .floor(0)
        .unwrap();
    let key = super::super::Address {
        building: building.id,
        level: 0,
        home: None,
    };
    let road = district.road;
    let mill = *region
        .industrial_sites()
        .iter()
        .find(|s| s.id == district.mill)
        .unwrap();
    let mill_plan = mill.plan();
    let mill_floor = mill_plan
        .resolved_storeys
        .as_deref()
        .unwrap()
        .floor(0)
        .unwrap();
    let start = mill_floor
        .cells
        .iter()
        .find(|c| {
            matches!(c.kind, FloorCellKind::Room(RoomKind::Storage))
                && mill_floor.props.iter().all(|s| s.point != c.point)
        })
        .unwrap()
        .point;

    let mut world = Sandbox::from_region_at(region, start).unwrap();
    let plan = Plan::build(&building, floor, key, &world, &[]);
    let post = plan
        .warehouse
        .as_ref()
        .expect("warehouse has real shelf and meal contacts");
    let [primary, source] = post.receiving[..] else {
        panic!("two receiving routes")
    };
    let storage = post.storage;
    let safe = *plan
        .cells
        .iter()
        .find(|&&p| {
            floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Service))
                && !plan.starts.contains(&p)
                && !plan.stations.iter().any(|s| s.stand == p)
        })
        .expect("front service room has space for an observer");
    let reserved = [primary.fixture, source.fixture, storage.fixture];

    assert!(world.restore_position(grade(primary.stand)));
    fill(&mut world, primary, &reserved);
    deliver(&mut world, mill, start, road, source);
    assert!(world.restore_position(grade(safe)));
    assert_eq!(boards(&world, source.fixture), 2);
    let started = world.inhabitant_tick();
    let collected = until_event(&mut world, WarehouseAction::Collect, started, None);
    assert_eq!(
        collected,
        WarehouseEvent {
            tick: collected.tick,
            contact: contact(WarehouseAction::Collect, source),
            item: ItemKind::Board,
        }
    );
    let id = keeper(&world).id;
    let after_pickup = world.to_json().unwrap();
    assert_eq!(keeper(&world).carrying, Some(ItemKind::Board));
    assert_eq!(boards(&world, source.fixture), 1);

    fill(&mut world, storage, &reserved);
    fill(&mut world, source, &reserved);
    assert!(world.restore_position(grade(safe)));
    let blocked = world.to_json().unwrap();
    let mut restored = Sandbox::from_json(&blocked).unwrap();
    assert_eq!(restored.to_json().unwrap(), blocked);
    assert_eq!(keeper(&restored), keeper(&world));

    let mut forged: Value = serde_json::from_str(&blocked).unwrap();
    let mut people = forged["life"]["sites"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .flat_map(|s| s["people"].as_array_mut().unwrap());
    let forged_state = people.find(|p| p["warehouse"].is_object()).unwrap();
    forged_state["warehouse"]["order"]["stock"] = json!(safe);
    assert!(world.restore_json(&forged.to_string()).is_err());

    let staff = post.staff_food[0].fixture;
    let provisions = |world: &Sandbox| {
        bin(world, staff)
            .stacks
            .iter()
            .filter(|s| s.item.is_food())
            .map(|s| s.quantity)
            .sum::<u16>()
    };
    let before_meal = provisions(&world);
    let meal = until_event(
        &mut world,
        WarehouseAction::Eat,
        collected.tick,
        Some(&mut restored),
    );
    let after_meal = keeper(&world);
    assert_eq!(after_meal.id, id);
    assert_eq!(after_meal.carrying, Some(ItemKind::Board));
    assert_eq!(
        after_meal.warehouse_work.unwrap().source,
        Some(grade(source.fixture))
    );
    assert!(meal.item.is_food());
    assert!(provisions(&world) < before_meal);
    assert!(
        post.staff_food
            .iter()
            .any(|s| contact(WarehouseAction::Eat, *s) == meal.contact)
    );
    assert_eq!(boards(&world, source.fixture), 1);

    for w in [&mut world, &mut restored] {
        make_space(w, source);
        assert!(w.restore_position(grade(safe)));
    }
    let returned = until_event(
        &mut world,
        WarehouseAction::Return,
        meal.tick,
        Some(&mut restored),
    );
    assert_eq!(returned.contact, contact(WarehouseAction::Return, source));
    assert_eq!(keeper(&world).carrying, None);
    assert_eq!(boards(&world, source.fixture), 2);
    let storage_start = boards(&world, storage.fixture);

    make_space(&mut world, storage);
    assert!(world.restore_position(grade(safe)));
    let second = until_event(&mut world, WarehouseAction::Collect, returned.tick, None);
    let stocked = until_event(&mut world, WarehouseAction::Stock, second.tick, None);
    assert_eq!(stocked.contact, contact(WarehouseAction::Stock, storage));
    assert_eq!(keeper(&world).id, id);
    assert_eq!(boards(&world, source.fixture), 1);
    assert_eq!(boards(&world, storage.fixture), storage_start + 1);
    assert_eq!(keeper(&world).deliveries, 1);
    let final_save = world.to_json().unwrap();
    assert_eq!(
        world.restore_json(&final_save).unwrap().to_json().unwrap(),
        final_save
    );

    if let Some(path) = std::env::var_os("SURVIVAL_LAB_WAREHOUSE_KEEPER_TRACE") {
        let path = std::path::PathBuf::from(path);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("carry.json"), after_pickup).unwrap();
        std::fs::write(path.join("blocked.json"), blocked).unwrap();
        std::fs::write(path.join("terminal.json"), final_save).unwrap();
        let trace = json!({
            "seed": 57241, "generator": world.generation_version(), "observer": safe,
            "building": building.id, "resident": id,
            "source": source.fixture, "storage": storage.fixture,
            "events": [collected, meal, returned, second, stocked],
        });
        std::fs::write(
            path.join("keeper.json"),
            serde_json::to_vec_pretty(&trace).unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn keeper_uses_the_existing_roster_on_single_bay_warehouses_and_leaves_archives_plain() {
    use worldgen::regional::DUAL_BAY_WAREHOUSE_REGION_GENERATOR_VERSION;

    let mut ids = Vec::new();
    for version in [
        DUAL_BAY_WAREHOUSE_REGION_GENERATOR_VERSION,
        WAREHOUSE_KEEPER_REGION_GENERATOR_VERSION,
    ] {
        let region = RegionalWorld::with_version(170219, version).unwrap();
        let district = region
            .works_visit(WorksDistrictKind::ArterialBlock)
            .unwrap();
        let address = district
            .tenants
            .iter()
            .find(|a| a.tenant.kind == WorksTenantKind::Warehouse)
            .unwrap();
        assert_eq!(address.receiving_routes().count(), 1);
        let start = address.loading_bay().unwrap().contact;
        let mut world = Sandbox::from_region_at(region, start).unwrap();
        let portions: u16 = world
            .active_stock()
            .iter()
            .filter(|station| station.room == RoomKind::Staff && station.role == PropRole::Counter)
            .flat_map(|station| &station.stacks)
            .filter(|item| item.item.is_food())
            .map(|item| item.quantity)
            .sum();
        let enabled = version >= WAREHOUSE_KEEPER_REGION_GENERATOR_VERSION;
        if enabled {
            assert_eq!(portions, 8);
        } else {
            assert!((1..=4).contains(&portions));
        }

        world.advance_inhabitants();
        let resident = world
            .inhabitants()
            .into_iter()
            .find(|r| r.occupation == "Warehouse keeper")
            .expect("existing keeper slot");
        ids.push(resident.id);
        assert_eq!(resident.warehouse_work.is_some(), enabled);
        let save = world.to_json().unwrap();
        let snapshot: Value = serde_json::from_str(&save).unwrap();
        let plans = snapshot["life"]["sites"].as_array().unwrap();
        let contains_commitment = plans
            .iter()
            .flat_map(|s| s["people"].as_array().unwrap())
            .any(|p| p.get("warehouse").is_some());
        assert_eq!(contains_commitment, enabled);
        assert_eq!(world.restore_json(&save).unwrap().to_json().unwrap(), save);
    }
    assert_eq!(ids[0], ids[1]);
}
