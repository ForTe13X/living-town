use super::*;
use crate::{ActionResult, WORLD_TICK};
use serde_json::{Value, json};
use worldgen::regional::{
    DUAL_BAY_WAREHOUSE_REGION_GENERATOR_VERSION, IndustrialSite, RegionalWorld, WorksDistrictKind,
    WorksLoadingBay,
};

fn grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn advance_to(world: &mut Sandbox, tick: u64) {
    let steps = u32::try_from(tick - world.inhabitant_tick()).unwrap();
    world.advance_time(WORLD_TICK * steps);
}

fn stock_side(world: &Sandbox, building: Point, at: StoreyPosition) -> StoreyPosition {
    [(1, 0), (0, 1), (-1, 0), (0, -1)]
        .map(|(dx, dy)| grade(Point::new(at.point.x + dx, at.point.y + dy)))
        .into_iter()
        .find(|&p| world.is_walkable(p.point) && world.stock_from(building, at, p).is_some())
        .expect("fixture has a clear stand")
}

fn fill_primary(
    world: &mut Sandbox,
    building: Point,
    rack: StoreyPosition,
    bay: WorksLoadingBay,
    overflow: StoreyPosition,
) {
    let contact = grade(bay.contact);
    assert!(world.restore_position(contact));
    let bin = world.regional_bin(building, rack).unwrap();
    let occupied = bin.stacks.iter().map(|s| s.quantity).sum::<u16>();
    let mut needed = bin.capacity() - occupied;
    assert!(needed >= 2);
    for donor in world.active_stock().into_iter().filter(|bin| {
        bin.at != rack
            && bin.at != overflow
            && bin.room == RoomKind::Storage
            && bin.role == PropRole::Shelf
    }) {
        let side = stock_side(world, building, donor.at);
        for stack in donor.stacks {
            for _ in 0..stack.quantity.min(needed) {
                assert!(world.restore_position(side));
                assert!(world.take_item(donor.at, stack.item));
                assert!(world.restore_position(contact));
                assert!(world.put_item(rack, stack.item));
                needed -= 1;
            }
        }
        if needed == 0 {
            break;
        }
    }
    assert_eq!(needed, 0);
    assert!(!world.regional_bin(building, rack).unwrap().has_space());
}

fn produce_boards(
    world: &mut Sandbox,
    mill: IndustrialSite,
    start: StoreyPosition,
    road: StoreyPosition,
) -> (StoreyPosition, StoreyPosition) {
    assert!(world.restore_position(start));
    world.order_produce(mill.id, world.inhabitant_tick());
    let order = world.produce_in_transit()[0];
    assert!(world.restore_position(road));
    advance_to(world, order.due);
    assert!(world.produce_received().contains(&order));
    assert!(world.restore_position(start));
    let output = world
        .active_stock()
        .into_iter()
        .find(|bin| {
            bin.room == RoomKind::Storage
                && bin.role == PropRole::Shelf
                && bin.admits(ItemKind::Board)
        })
        .unwrap()
        .at;
    let input_side = stock_side(world, mill.id, order.rack);
    let output_side = stock_side(world, mill.id, output);
    for _ in 0..3 {
        assert!(world.withdraw_stock(mill.id, order.rack, input_side, ItemKind::Timber));
        let mut parcel = Some(ItemKind::Timber);
        assert!(world.operate_machine(Process::Saw, &mut parcel));
        assert!(world.operate_machine(Process::Plane, &mut parcel));
        assert_eq!(parcel, Some(ItemKind::Board));
        assert!(world.deposit_stock(mill.id, output, output_side, ItemKind::Board));
    }
    (output, output_side)
}

#[test]
fn warehouse_overflow_uses_its_own_shutter_shelf_and_persisted_return() {
    let region =
        RegionalWorld::with_version(57241, DUAL_BAY_WAREHOUSE_REGION_GENERATOR_VERSION).unwrap();
    let (district, address) = region
        .works_districts()
        .iter()
        .filter(|d| d.kind == WorksDistrictKind::ArterialBlock)
        .find_map(|d| {
            d.tenants
                .iter()
                .find(|a| a.receiving_routes().count() == 2)
                .map(|a| (d, a))
        })
        .expect("seed has a fitted second bay in an arterial warehouse");
    let (primary, overflow) = {
        let mut receiving = address.receiving_routes();
        (receiving.next().unwrap(), receiving.next().unwrap())
    };
    let primary_rack = grade(primary.receiver);
    let overflow_rack = grade(overflow.receiver);
    let primary = *primary.bay.unwrap();
    let alternate = *overflow.bay.unwrap();
    let route = overflow.route.to_vec();
    let customer = address.tenant.door;
    let road = grade(district.road);
    let mill = *region
        .industrial_sites()
        .iter()
        .find(|site| site.id == district.mill)
        .unwrap();
    let plan = mill.plan();
    let floor = plan.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
    let start = grade(
        floor
            .cells
            .iter()
            .find(|c| {
                matches!(c.kind, FloorCellKind::Room(RoomKind::Storage))
                    && floor.props.iter().all(|p| p.point != c.point)
            })
            .unwrap()
            .point,
    );
    let mut world = Sandbox::from_region_at(region, start.point).unwrap();

    let control = alternate.control.unwrap_or(alternate.anchor);
    let [dx, dy] = alternate.inward;
    let control_stand = grade(Point::new(control.x - dx, control.y - dy));
    assert!(world.restore_position(control_stand));
    assert_eq!(world.interact(control), ActionResult::DoorOpened);
    assert!(alternate.leaves.iter().all(|p| world.door_open(*p)));
    assert!(primary.leaves.iter().all(|p| !world.door_open(*p)));
    assert_eq!(world.interact(control), ActionResult::DoorClosed);
    assert!(alternate.leaves.iter().all(|p| !world.door_open(*p)));
    assert_eq!(
        world.customer(mill.id, ItemKind::Board, 2),
        Some((customer, primary_rack))
    );
    fill_primary(&mut world, customer, primary_rack, primary, overflow_rack);
    assert_eq!(
        world.customer(mill.id, ItemKind::Board, 2),
        Some((customer, overflow_rack))
    );

    let units = |world: &Sandbox, at| {
        world
            .regional_bin(customer, at)
            .unwrap()
            .stacks
            .into_iter()
            .find(|stack| stack.item == ItemKind::Board)
            .map_or(0, |s| s.quantity)
    };
    let primary_before = units(&world, primary_rack);
    let overflow_before = units(&world, overflow_rack);
    let (output, stand) = produce_boards(&mut world, mill, start, road);
    let departed = world.inhabitant_tick();
    world.dispatch_finished(mill.id, output, stand, ItemKind::Board, departed);
    let shipment = world.freight_in_transit()[0].clone();
    assert_eq!(
        (shipment.customer, shipment.receiver),
        (customer, overflow_rack)
    );
    assert_eq!(shipment.due - departed, local_duration(&route));

    assert!(world.restore_position(grade(alternate.staging[2])));
    advance_to(&mut world, shipment.due - 9);
    assert!(!world.door_open(primary.anchor) && !world.door_open(alternate.anchor));
    assert_eq!(world.works_freight_carts()[0].bay, Some(alternate.anchor));
    let start_save = world.to_json().unwrap();
    let mut cold = Sandbox::from_json(&start_save).unwrap();
    assert_eq!(cold.to_json().unwrap(), start_save);
    assert_eq!(cold.works_freight_carts(), world.works_freight_carts());
    let mut changed: Value = serde_json::from_str(&start_save).unwrap();
    changed["stock"]["freight"][0]["receiver"]["point"] = json!(alternate.anchor);
    assert!(world.restore_json(&changed.to_string()).is_err());

    advance_to(&mut world, shipment.due - 8);
    assert!(world.loading_bay_freight_busy(alternate.anchor));
    assert!(!world.loading_bay_freight_busy(primary.anchor));
    assert!(world.door_open(alternate.anchor) && !world.door_open(primary.anchor));
    let mut visitor = world.restore_json(&world.to_json().unwrap()).unwrap();
    assert!(visitor.restore_position(control_stand));
    assert_eq!(visitor.interact(control), ActionResult::DoorOccupied);
    advance_to(&mut world, shipment.due - 6);
    let cart = &world.works_freight_carts()[0];
    let apron = alternate.approaches[1];
    assert_eq!(cart.position, [apron.x as f32, apron.y as f32]);
    assert!(cart.at_receiving && cart.walking);

    advance_to(&mut world, shipment.due);
    advance_to(&mut cold, shipment.due);
    assert!(world.freight_in_transit().is_empty());
    assert_eq!(world.freight_delivered().get(&ItemKind::Board), Some(&2));
    assert_eq!(units(&world, primary_rack), primary_before);
    assert_eq!(units(&world, overflow_rack), overflow_before + 2);
    let at_return = world.to_json().unwrap();
    assert_eq!(at_return, cold.to_json().unwrap());
    let mut cold_return = Sandbox::from_json(&at_return).unwrap();
    let mut returning: Value = serde_json::from_str(&at_return).unwrap();
    assert_eq!(
        returning["stock"]["returning"][0]["alternate_receiver"],
        json!(overflow_rack.point)
    );
    returning["stock"]["returning"][0]["alternate_receiver"] = json!(primary_rack.point);
    assert!(world.restore_json(&returning.to_string()).is_err());
    let cart = &world.works_freight_carts()[0];
    assert_eq!((cart.bay, cart.quantity), (Some(alternate.anchor), 0));
    assert_eq!(
        cart.position,
        [alternate.anchor.x as f32, alternate.anchor.y as f32]
    );

    advance_to(&mut world, shipment.due + 4);
    advance_to(&mut cold_return, shipment.due + 4);
    assert_eq!(
        world.works_freight_carts(),
        cold_return.works_freight_carts()
    );
    assert_eq!(world.to_json().unwrap(), cold_return.to_json().unwrap());
    assert!(!world.loading_bay_freight_busy(alternate.anchor));
    assert!(world.restore_position(grade(apron)));
    assert!(world.step(dx, dy));
    assert!(world.step(dx, dy));
    assert_eq!(world.player(), alternate.contact);
    assert!(world.take_item(overflow_rack, ItemKind::Board));
    assert!(world.put_item(overflow_rack, ItemKind::Board));
    assert_eq!(units(&world, overflow_rack), overflow_before + 2);
    assert_eq!(
        Sandbox::from_json(&world.to_json().unwrap())
            .unwrap()
            .to_json()
            .unwrap(),
        world.to_json().unwrap()
    );

    if let Some(folder) = std::env::var_os("SURVIVAL_LAB_OVERFLOW_TRACE") {
        let folder = std::path::PathBuf::from(folder);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("start.json"), start_save).unwrap();
        std::fs::write(folder.join("empty-return.json"), at_return).unwrap();
        let witness = json!({
            "seed": 57241,
            "generator": world.generation_version(),
            "shipment": shipment,
            "route": route,
            "primary_anchor": primary.anchor,
            "alternate_anchor": alternate.anchor,
            "alternate_control": alternate.control,
            "alternate_apron": apron,
            "rack": overflow_rack,
            "contact": alternate.contact,
            "staging": alternate.staging,
            "rack_board_count": units(&world, overflow_rack),
            "rack_unit_count": world.regional_bin(customer, overflow_rack).unwrap().stacks.iter().map(|s| s.quantity).sum::<u16>()
        });
        std::fs::write(
            folder.join("overflow.json"),
            serde_json::to_vec_pretty(&witness).unwrap(),
        )
        .unwrap();
    }
}
