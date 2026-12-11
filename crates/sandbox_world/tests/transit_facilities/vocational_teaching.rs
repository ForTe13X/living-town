use sandbox_world::{
    ActionResult, Sandbox, WORLD_TICK, inhabitants::Activity, pottery::PotteryStage,
    stock::ItemKind,
};
use std::collections::{BTreeMap, VecDeque};
use worldgen::{
    Feature, Point,
    regional::{
        RegionalWorld, TrainingFixture, VOCATIONAL_STUDIO_REGION_GENERATOR_VERSION as VERSION,
        VocationalProgram,
    },
    storeys::StoreyPosition,
};

fn grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn walk(world: &mut Sandbox, goal: Point) {
    let start = world.player();
    let mut from = BTreeMap::from([(start, start)]);
    let mut todo = VecDeque::from([start]);
    while let Some(at) = todo.pop_front() {
        if at == goal {
            break;
        }
        for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let next = Point::new(at.x + dx, at.y + dy);
            if next.x.abs_diff(start.x) + next.y.abs_diff(start.y) <= 36
                && !from.contains_key(&next)
                && (world.can_step_between(at, next)
                    || world.interaction_feature_between(at, next) == Some(Feature::Door))
            {
                from.insert(next, at);
                todo.push_back(next);
            }
        }
    }
    assert!(
        from.contains_key(&goal),
        "could not walk from {start:?} to {goal:?}"
    );
    let mut path = Vec::new();
    let mut at = goal;
    while at != start {
        path.push(at);
        at = from[&at];
    }
    for next in path.into_iter().rev() {
        let here = world.player();
        if world.interaction_feature_between(here, next) == Some(Feature::Door)
            && !world.door_open(next)
        {
            assert_eq!(world.interact(next), ActionResult::DoorOpened);
        }
        assert!(
            world.step(next.x - here.x, next.y - here.y),
            "{here:?} to {next:?}"
        );
    }
}

fn item(world: &Sandbox, kind: ItemKind) -> u16 {
    world
        .inventory()
        .iter()
        .find(|s| s.item == kind)
        .map_or(0, |s| s.quantity)
}

fn take(world: &mut Sandbox, fixture: TrainingFixture, kind: ItemKind) {
    walk(world, fixture.contact);
    assert!(!world.is_walkable(fixture.at));
    let units = |world: &Sandbox| {
        world
            .stock_on_floor(0)
            .iter()
            .find(|b| b.at == grade(fixture.at))
            .unwrap()
            .stacks
            .iter()
            .find(|s| s.item == kind)
            .map_or(0, |s| s.quantity)
    };
    let before = units(world);
    assert!(world.take_item(grade(fixture.at), kind));
    assert_eq!(units(world) + 1, before);
}

#[test]
fn ordinary_studios_teach_and_form_a_mug_using_conserved_supplies() {
    for (seed, program) in [
        (731, VocationalProgram::TeachingStudio),
        (702, VocationalProgram::CompactWorkshop),
    ] {
        let region = RegionalWorld::with_version(seed, VERSION).unwrap();
        let studio = region
            .vocational_sites()
            .find(|s| s.program == program)
            .unwrap()
            .clone();
        let mut world = Sandbox::from_region_at(region, studio.street_to_door[0]).unwrap();
        walk(&mut world, studio.entrance);
        world.advance_time(WORLD_TICK * 2);
        let people = world.inhabitants();
        assert!(people.iter().any(|p| p.occupation == "Ceramics instructor"
            && p.at == grade(studio.instructor.contact)
            && p.activity == Activity::Working));
        let open = *studio.wheels.last().unwrap();
        assert_eq!(
            people
                .iter()
                .filter(|p| p.occupation == "Ceramics student"
                    && p.activity == Activity::Working
                    && studio
                        .wheels
                        .iter()
                        .any(|w| w.contact != open.contact && p.at == grade(w.contact)))
                .count(),
            studio.wheels.len() - 1,
        );

        take(&mut world, studio.stock, ItemKind::Clay);
        take(&mut world, studio.wash[0], ItemKind::WaterMeasure);
        walk(&mut world, open.contact);
        let wheel = grade(open.at);
        assert_eq!(world.pottery_station_in_reach(), Some(wheel));
        assert!(world.operate_pottery(wheel));
        assert_eq!(
            (
                item(&world, ItemKind::Clay),
                item(&world, ItemKind::WaterMeasure)
            ),
            (0, 0)
        );
        world.advance_time(WORLD_TICK * 3);
        assert!(world.cancel_pottery(wheel));
        assert_eq!(
            (
                item(&world, ItemKind::Clay),
                item(&world, ItemKind::WaterMeasure)
            ),
            (1, 1)
        );
        assert!(world.operate_pottery(wheel));
        world.advance_time(WORLD_TICK * 4);
        let checkpoint = world.to_json().unwrap();
        let mut restored = Sandbox::from_json(&checkpoint).unwrap();
        assert_eq!(restored.to_json().unwrap(), checkpoint);
        assert_eq!(restored.pottery_machine(wheel).unwrap().remaining, 6);
        for active in [&mut world, &mut restored] {
            active.advance_time(WORLD_TICK * 6);
            assert_eq!(
                active.pottery_machine(wheel).unwrap().stage,
                PotteryStage::WheelReady
            );
            assert!(active.operate_pottery(wheel));
            assert_eq!(item(active, ItemKind::UnfiredMug), 1);
        }
        assert_eq!(world.to_json().unwrap(), restored.to_json().unwrap());
    }
}
