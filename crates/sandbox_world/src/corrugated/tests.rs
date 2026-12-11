use super::*;
use crate::{SaveError, WORLD_TICK, stock::ItemKind};
use worldgen::{regional::CORRUGATED_REGION_GENERATOR_VERSION, storeys::StoreyPosition};

fn place(world: &mut Sandbox, point: Point) {
    assert!(world.restore_position(StoreyPosition { point, level: 0 }));
}

fn elapse(world: &mut Sandbox, ticks: u64) {
    world.advance_time(WORLD_TICK * u32::try_from(ticks).unwrap());
}

fn rack_preserves(world: &Sandbox, link: &CorrugatedLink) -> u16 {
    world
        .stock_on_floor(0)
        .into_iter()
        .find(|bin| bin.at.point == link.preserves)
        .and_then(|bin| {
            bin.stacks
                .into_iter()
                .find(|stack| stack.item == ItemKind::Preserves)
        })
        .map_or(0, |stack| stack.quantity)
}

#[test]
fn finite_conversion_and_signed_packing_conserve_real_factory_goods() {
    let region = RegionalWorld::with_version(42, CORRUGATED_REGION_GENERATOR_VERSION)
        .expect("ordinary v194 world");
    let link = region
        .corrugated_links()
        .next()
        .expect("fitted converter and factory")
        .clone();
    let mut world = Sandbox::from_region_at(region, link.line.stand).unwrap();
    let status = |world: &Sandbox| world.corrugated_status(link.converter).unwrap();
    let exact = |world: &Sandbox| {
        let save = world.to_json().unwrap();
        let restored = world.restore_json(&save).unwrap();
        assert!(
            restored.to_json().unwrap() == save,
            "exact warm restore at tick {}",
            world.inhabitant_tick()
        );
        assert_eq!(status(&restored), status(world));
    };

    assert_eq!(
        world.nearby_corrugated_station(),
        Some((link.converter, CorrugatedStation::Line))
    );
    assert_eq!(
        world.operate_corrugated(link.factory, CorrugatedStation::Line),
        CorrugatedAction::NotAtStation
    );
    assert_eq!(
        world.operate_corrugated(link.converter, CorrugatedStation::Line),
        CorrugatedAction::Started
    );
    assert_eq!(
        world.operate_corrugated(link.converter, CorrugatedStation::Line),
        CorrugatedAction::Running
    );
    assert_eq!(status(&world).sheets, link.intake.capacity - SHEETS);
    assert_eq!((status(&world).flat_cases, status(&world).trim), (0, 0));
    elapse(&mut world, LINE_TICKS - 1);
    assert!(status(&world).cycle.is_some());
    exact(&world);
    elapse(&mut world, 1);
    let sent = status(&world);
    let load = sent.shipment.expect("a full three-carton load");
    assert_eq!(load.quantity, CARTONS);
    assert_eq!(sent.truck, link.truck_route.first().copied());
    assert_eq!(
        (sent.trim, sent.converted_batches, sent.flat_cases),
        (1, 1, 0)
    );
    assert_eq!(sent.received_cases, 0);
    assert_eq!(world.corrugated_status(link.factory), Some(sent));

    place(&mut world, link.truck_route[0]);
    let outbound = world.to_json().unwrap();
    let mut resumed = Sandbox::from_json(&outbound).unwrap();
    assert_eq!(resumed.to_json().unwrap(), outbound);
    assert_eq!(status(&resumed), sent);
    let mut forged: serde_json::Value = serde_json::from_str(&outbound).unwrap();
    forged["stock"]["corrugated"][0]["shipment"]["due"] = serde_json::json!(load.due + 1);
    assert!(matches!(
        world.restore_json(&forged.to_string()),
        Err(SaveError::InvalidStock)
    ));

    let elapsed = load.due - load.departed;
    elapse(&mut world, elapsed);
    for _ in 0..elapsed {
        elapse(&mut resumed, 1);
    }
    assert_eq!(world.to_json().unwrap(), resumed.to_json().unwrap());
    let received = status(&world);
    assert_eq!(
        (received.available_cases, received.received_cases),
        (CARTONS, CARTONS)
    );
    assert_eq!(received.shipment, None);
    assert_eq!(received.truck, link.truck_route.last().copied());
    assert!(received.returning);
    exact(&world);

    place(&mut world, link.receiver.stand);
    assert_eq!(
        world.nearby_corrugated_station(),
        Some((link.converter, CorrugatedStation::Receiver))
    );
    assert_eq!(
        world.operate_corrugated(link.converter, CorrugatedStation::Receiver),
        CorrugatedAction::PickedUp
    );
    assert_eq!(
        world.operate_corrugated(link.converter, CorrugatedStation::Receiver),
        CorrugatedAction::HandsFull
    );
    assert_eq!(status(&world).available_cases, CARTONS - 1);
    assert!(status(&world).hand_case);
    exact(&world);
    place(&mut world, link.packing.stand);
    assert_eq!(
        world.nearby_corrugated_station(),
        Some((link.converter, CorrugatedStation::Packing))
    );
    assert_eq!(
        world.operate_corrugated(link.converter, CorrugatedStation::Packing),
        CorrugatedAction::NeedPreserves
    );
    assert!(status(&world).hand_case);

    // The existing shift orders, cooks, fills and stocks these jars. Advance the
    // orchard haul outside, then resume the ordinary shift from the carton bay.
    place(&mut world, link.receiver.stand);
    let produce = loop {
        if let Some(order) = world
            .produce_in_transit()
            .iter()
            .find(|load| load.factory == link.factory)
        {
            break *order;
        }
        assert!(
            world.inhabitant_tick() < load.due + 24,
            "the preserves factory must place an orchard order"
        );
        elapse(&mut world, 1);
    };
    place(&mut world, link.truck_route[0]);
    let to_orchard_receipt = produce.due - world.inhabitant_tick();
    elapse(&mut world, to_orchard_receipt);
    assert!(world.produce_received().contains(&produce));
    place(&mut world, link.receiver.stand);
    let production = world.inhabitant_tick();
    while rack_preserves(&world, &link) < PRESERVES_PER_CASE
        || world
            .inhabitants()
            .iter()
            .any(|person| person.at.point == link.packing.stand)
    {
        assert!(
            world.inhabitant_tick() < production + 450,
            "the selected finished shelf never held two factory jars: {:?}; shelf {:?}; workers {:?}",
            world.production_totals(),
            link.preserves,
            world.inhabitants()
        );
        elapse(&mut world, 1);
    }
    assert!(
        world
            .production_totals()
            .get(&crate::stock::Process::Fill)
            .copied()
            .unwrap_or(0)
            >= 2
    );
    let before = rack_preserves(&world, &link);
    place(&mut world, link.packing.stand);
    let inventory = world.inventory();
    assert_eq!(
        world.operate_corrugated(link.converter, CorrugatedStation::Packing),
        CorrugatedAction::Packed
    );
    let packed = status(&world);
    assert_eq!(packed.packed_cases, 1);
    assert_eq!(packed.consumed_preserves, u32::from(PRESERVES_PER_CASE));
    assert_eq!(rack_preserves(&world, &link), before - PRESERVES_PER_CASE);
    assert!(!packed.hand_case);
    assert_eq!(world.inventory(), inventory);
    assert_eq!(
        world.operate_corrugated(link.converter, CorrugatedStation::Packing),
        CorrugatedAction::NeedCase
    );
    exact(&world);
    let mut forged: serde_json::Value = serde_json::from_str(&world.to_json().unwrap()).unwrap();
    forged["stock"]["corrugated"][0]["packed_cases"] = serde_json::json!(2);
    assert!(matches!(
        world.restore_json(&forged.to_string()),
        Err(SaveError::InvalidStock)
    ));

    check_capacity(link);
}

fn check_capacity(mut link: CorrugatedLink) {
    link.intake.capacity = SHEETS * 3;
    link.dispatch.capacity = CARTONS;
    link.trim.capacity = 2;
    link.receiver.capacity = CARTONS;
    let tick = earliest_receipt(&link.truck_route, 1) + return_ticks(&link.truck_route);
    let mut state = CorrugatedLedger {
        converted_batches: 2,
        received_cases: CARTONS,
        ..CorrugatedLedger::new(link.converter)
    };
    assert!(state.valid(&link, tick));
    assert_eq!(state.start(&link, tick), CorrugatedAction::OutputFull);
    state.advance(&link, tick);
    assert_eq!(state.shipment, None);
    assert_eq!(state.flat_cases(), CARTONS);

    state.packed_cases = 1;
    state.hand_case = true;
    state.advance(&link, tick + 1);
    assert_eq!(state.available_cases(), 1);
    assert_eq!(state.shipment, None);
    state.packed_cases = 2;
    state.advance(&link, tick + 2);
    assert_eq!(state.available_cases(), 0);
    assert_eq!(state.shipment.unwrap().quantity, CARTONS);
    assert_eq!(state.flat_cases(), 0);
    assert_eq!(state.start(&link, tick + 2), CorrugatedAction::OutputFull);

    link.intake.capacity = SHEETS * 2;
    assert_eq!(state.start(&link, tick + 2), CorrugatedAction::NoSheets);
    assert!(
        !CorrugatedLedger {
            packed_cases: u16::MAX,
            ..state
        }
        .valid(&link, tick + 2)
    );
}
