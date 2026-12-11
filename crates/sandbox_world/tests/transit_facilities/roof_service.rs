use std::collections::{BTreeMap, VecDeque};

use sandbox_world::Sandbox;
use worldgen::{
    Point,
    regional::{CORNER_COMMONS_REGION_GENERATOR_VERSION, ROOF_SERVICE_REGION_GENERATOR_VERSION},
    storeys::{
        FloorEdgeKind, StoreyPosition,
        roof_service::{RoofService, fit},
    },
};

const SEED: u64 = 42;
const ENTRANCE: Point = Point::new(62972, -212471);
const SIDEWALK: Point = Point::new(62972, -212469);

#[test]
fn the_maintenance_roof_has_a_playable_stair_and_cold_save() {
    let world =
        Sandbox::new_region_at_version(SEED, ROOF_SERVICE_REGION_GENERATOR_VERSION, SIDEWALK)
            .unwrap();
    let building = world
        .buildings_in_chunk(ENTRANCE.chunk())
        .into_iter()
        .find(|plan| plan.door == ENTRANCE)
        .unwrap();
    let roof = fit(&building).expect("ordinary tower admits a service roof");
    let mut world = at_storey(&world, roof.stair.lower);
    assert_eq!(world.stair_destination(true), Some(roof.stair.upper));
    assert!(world.use_stairs(true));
    assert!(world.on_service_roof());

    for unit in &roof.units {
        walk(&mut world, &roof, unit.service);
        assert!(!world.step(unit.point.x - unit.service.x, unit.point.y - unit.service.y));
    }
    walk(&mut world, &roof, roof.drain);
    let saved = world.to_json().unwrap();
    let mut restored = Sandbox::from_json(&saved).unwrap();
    assert!(restored.on_service_roof());
    assert_eq!(restored.to_json().unwrap(), saved);
    walk(&mut restored, &roof, roof.stair.upper.point);
    assert!(restored.use_stairs(false));
    assert_eq!(restored.player(), roof.stair.lower.point);
    assert_eq!(restored.player_level(), roof.stair.lower.level);
    assert!(!restored.on_service_roof());

    let old =
        Sandbox::new_region_at_version(SEED, CORNER_COMMONS_REGION_GENERATOR_VERSION, SIDEWALK)
            .unwrap();
    let old = at_storey(&old, roof.stair.lower);
    assert!(old.stair_destination(true).is_none());
}

fn at_storey(world: &Sandbox, position: StoreyPosition) -> Sandbox {
    let mut saved: serde_json::Value = serde_json::from_str(&world.to_json().unwrap()).unwrap();
    saved["player"] = serde_json::to_value(position.point).unwrap();
    saved["player_level"] = serde_json::to_value(position.level).unwrap();
    world.restore_json(&saved.to_string()).unwrap()
}

fn walk(world: &mut Sandbox, roof: &RoofService, target: Point) {
    let start = world.player();
    let mut previous = BTreeMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    while let Some(point) = queue.pop_front() {
        if point == target {
            break;
        }
        for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
            let next = Point::new(point.x + dx, point.y + dy);
            if roof.walk.binary_search(&next).is_ok()
                && !matches!(
                    roof.deck.edge_between(point, next).map(|edge| edge.kind),
                    Some(FloorEdgeKind::Wall)
                )
                && let std::collections::btree_map::Entry::Vacant(slot) = previous.entry(next)
            {
                slot.insert(point);
                queue.push_back(next);
            }
        }
    }
    let mut next = target;
    let mut route = Vec::new();
    while next != start {
        route.push(next);
        next = previous[&next];
    }
    for point in route.into_iter().rev() {
        let from = world.player();
        assert!(
            world.step(point.x - from.x, point.y - from.y),
            "{from:?} to {point:?}"
        );
    }
}
