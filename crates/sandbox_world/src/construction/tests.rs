use super::*;
use crate::{ActionResult, SaveError, WORLD_TICK};
use worldgen::{
    regional::CONSTRUCTION_MATERIALS_REGION_GENERATOR_VERSION, storeys::StoreyPosition,
};

fn place(world: &mut Sandbox, point: Point) {
    assert!(world.restore_position(StoreyPosition { point, level: 0 }));
}

fn elapse(world: &mut Sandbox, ticks: u64) {
    world.advance_time(WORLD_TICK * u32::try_from(ticks).unwrap());
}

fn walk_to(world: &mut Sandbox, route: &mut impl Iterator<Item = Point>, goal: Point) {
    for next in route {
        let from = world.player();
        if from != next {
            if !world.can_step_between(from, next) {
                assert_eq!(world.interact(next), ActionResult::DoorOpened);
            }
            assert!(
                world.step(next.x - from.x, next.y - from.y),
                "{from:?} to {next:?}"
            );
        }
        if next == goal {
            return;
        }
    }
    panic!("route did not reach {goal:?}");
}

fn preserve(world: &Sandbox, site: Point) {
    let bytes = world.to_json().unwrap();
    let restored = world.restore_json(&bytes).unwrap();
    assert_eq!(restored.to_json().unwrap(), bytes);
    assert_eq!(
        restored.construction_status(site),
        world.construction_status(site)
    );
}

#[test]
fn fitted_aggregate_and_kerbs_preserve_custody_across_the_route_and_save() {
    let region = RegionalWorld::with_version(42, CONSTRUCTION_MATERIALS_REGION_GENERATOR_VERSION)
        .expect("ordinary v193 region");
    let pair = region.construction_pairs()[0].clone();
    let (yard, plant) = (&pair.reclamation, &pair.precast);
    let mut world = Sandbox::from_region_at(region, yard.staff_route[0]).unwrap();
    let source = |world: &Sandbox| world.construction_status(yard.id).unwrap();
    let works = |world: &Sandbox| world.construction_status(plant.id).unwrap();

    assert_eq!(
        world.operate_construction(yard.id, ConstructionStation::Process),
        ConstructionAction::NotAtStation
    );
    let mut quarry_walk = yard
        .staff_route
        .iter()
        .chain(&yard.operating_route)
        .copied();
    walk_to(&mut world, &mut quarry_walk, yard.machine.stand);
    assert_eq!(
        world.nearby_construction_station(),
        Some((yard.id, ConstructionStation::Process))
    );
    assert_eq!(
        world.operate_construction(plant.id, ConstructionStation::Process),
        ConstructionAction::NotAtStation
    );
    assert_eq!(
        world.operate_construction(yard.id, ConstructionStation::Process),
        ConstructionAction::CrushStarted
    );
    assert_eq!(
        world.operate_construction(yard.id, ConstructionStation::Process),
        ConstructionAction::Running
    );
    let cycle = source(&world).crush.unwrap();
    assert_eq!(source(&world).rubble, yard.intake.capacity - RUBBLE);
    assert_eq!(
        (source(&world).graded_aggregate, source(&world).fines),
        (0, 0)
    );
    elapse(&mut world, CRUSH_TICKS - 1);
    assert_eq!(source(&world).crush, Some(cycle));
    preserve(&world, yard.id);
    elapse(&mut world, 1);
    let dispatched = source(&world);
    let shipment = dispatched.shipment.expect("first crusher lot");
    assert_eq!(shipment.departed, cycle.due);
    assert_eq!(shipment.quantity, AGGREGATE);
    assert_eq!(dispatched.truck, Some(yard.dock));
    assert_eq!(dispatched.crush_batches, 1);
    assert_eq!(dispatched.fines, 1);
    assert_eq!(dispatched.graded_aggregate, 0);
    assert_eq!(works(&world).aggregate, 0);

    let outbound = world.to_json().unwrap();
    let mut resumed = Sandbox::from_json(&outbound).unwrap();
    assert_eq!(resumed.to_json().unwrap(), outbound);
    assert_eq!(source(&resumed), dispatched);
    let mut forged: serde_json::Value = serde_json::from_str(&outbound).unwrap();
    forged["stock"]["construction"][0]["shipment"]["due"] = serde_json::json!(shipment.due + 1);
    assert!(matches!(
        world.restore_json(&forged.to_string()),
        Err(SaveError::InvalidStock)
    ));

    let lead = shipment.onsite - shipment.departed;
    elapse(&mut world, lead);
    for _ in 0..lead {
        elapse(&mut resumed, 1);
    }
    assert_eq!(world.to_json().unwrap(), resumed.to_json().unwrap());
    assert_eq!(works(&world).truck, Some(plant.entrance));
    assert_eq!(works(&world).aggregate_received, 0);
    elapse(&mut world, shipment.due - shipment.onsite);
    let receipt = works(&world);
    assert_eq!(receipt.aggregate_received, AGGREGATE);
    assert_eq!(receipt.aggregate, AGGREGATE);
    assert_eq!(receipt.shipment, None);
    assert!(receipt.returning);
    assert_eq!(receipt.truck, Some(plant.dock));
    preserve(&world, plant.id);

    place(&mut world, plant.staff_route[0]);
    let mut plant_walk = plant
        .staff_route
        .iter()
        .chain(&plant.operating_route)
        .copied();
    walk_to(&mut world, &mut plant_walk, plant.intake.stand);
    assert_eq!(
        world.nearby_construction_station(),
        Some((plant.id, ConstructionStation::Intake))
    );
    assert_eq!(
        world.operate_construction(plant.id, ConstructionStation::Intake),
        ConstructionAction::Inspected
    );
    walk_to(&mut world, &mut plant_walk, plant.machine.stand);
    assert_eq!(
        world.operate_construction(plant.id, ConstructionStation::Process),
        ConstructionAction::CastStarted
    );
    let mixed = works(&world);
    let cast = mixed.cast.unwrap();
    assert_eq!(mixed.aggregate, 0);
    assert_eq!(mixed.allotments, plant.auxiliary.capacity - 1);
    assert_eq!(mixed.kerbs, 0);
    assert_eq!(mixed.cast_phase, Some(ConstructionCastPhase::Mixing));
    preserve(&world, plant.id);
    let curing = plant.curing.expect("precast curing bay");
    walk_to(&mut world, &mut plant_walk, curing.stand);
    assert_eq!(
        world.nearby_construction_station(),
        Some((plant.id, ConstructionStation::Curing))
    );
    assert_eq!(
        world.operate_construction(plant.id, ConstructionStation::Curing),
        ConstructionAction::Inspected
    );
    walk_to(&mut world, &mut plant_walk, plant.output.stand);
    assert_eq!(
        world.operate_construction(plant.id, ConstructionStation::Output),
        ConstructionAction::NotReady
    );
    elapse(&mut world, cast.mixed - cast.started);
    assert_eq!(
        works(&world).cast_phase,
        Some(ConstructionCastPhase::Curing)
    );
    preserve(&world, plant.id);
    elapse(&mut world, cast.due - cast.mixed);
    assert_eq!(works(&world).cast_phase, Some(ConstructionCastPhase::Ready));
    assert_eq!(works(&world).kerbs, 0);
    preserve(&world, plant.id);
    assert_eq!(
        world.operate_construction(plant.id, ConstructionStation::Output),
        ConstructionAction::Demoulded
    );
    assert_eq!(
        world.operate_construction(plant.id, ConstructionStation::Output),
        ConstructionAction::NotReady
    );
    assert_eq!(works(&world).kerbs, KERBS);
    assert_eq!(works(&world).cast_batches, 1);
    assert_eq!(works(&world).cast_phase, None);
    preserve(&world, plant.id);

    check_finite_buffers(pair);
}

fn check_finite_buffers(mut pair: ConstructionPair) {
    let haul = Haul::new(&pair).unwrap();
    let receipt = haul.exit_tick(haul.min_receipt(1));
    pair.reclamation.intake.capacity = RUBBLE * 3;
    pair.reclamation.output.capacity = AGGREGATE;
    pair.reclamation.auxiliary.capacity = 2;
    pair.precast.intake.capacity = AGGREGATE;
    pair.precast.auxiliary.capacity = 1;
    pair.precast.output.capacity = KERBS * 2;
    let haul = Haul::new(&pair).unwrap();

    let initial = ConstructionLedger::new(pair.reclamation.id);
    let mut state = ConstructionLedger {
        crush_batches: 2,
        aggregate_received: AGGREGATE,
        ..initial
    };
    assert!(state.valid(&pair, receipt));
    state.advance(&pair, haul, receipt);
    assert_eq!(state.shipment, None);
    assert_eq!(state.graded(), AGGREGATE);
    assert_eq!(
        state.start_crush(&pair, receipt),
        ConstructionAction::OutputFull
    );

    assert_eq!(
        state.start_cast(&pair, receipt),
        ConstructionAction::CastStarted
    );
    let next = receipt + 1;
    state.advance(&pair, haul, next);
    assert_eq!(state.aggregate(), 0);
    assert_eq!(state.graded(), 0);
    let ship = state.shipment.unwrap();
    assert_eq!(ship.quantity, pair.precast.intake.capacity);
    assert_eq!(
        state.start_crush(&pair, next),
        ConstructionAction::OutputFull
    );
    let cast = state.cast.unwrap();
    assert!(cast.due < ship.due);
    assert_eq!(state.demould(cast.due - 1), ConstructionAction::NotReady);
    assert_eq!(state.demould(cast.due), ConstructionAction::Demoulded);
    state.advance(&pair, haul, ship.due);
    assert_eq!(state.aggregate(), AGGREGATE);
    assert_eq!(
        state.start_cast(&pair, ship.due),
        ConstructionAction::AuxiliaryEmpty
    );

    pair.precast.auxiliary.capacity = 2;
    pair.precast.output.capacity = KERBS;
    assert_eq!(
        state.start_cast(&pair, ship.due),
        ConstructionAction::OutputFull
    );
    pair.reclamation.intake.capacity = RUBBLE * 2;
    assert_eq!(
        state.start_crush(&pair, ship.due),
        ConstructionAction::InputEmpty
    );
    assert!(
        !ConstructionLedger {
            cast_batches: u16::MAX,
            cast: Some(cast),
            ..state
        }
        .valid(&pair, ship.due)
    );
}
