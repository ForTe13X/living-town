use std::collections::{BTreeMap, VecDeque};

use sandbox_world::{Sandbox, stock::ItemKind};
use worldgen::{
    Point, PublicCourt,
    regional::{
        MARKET_PAVILION_REGION_GENERATOR_VERSION, MarketStall, MarketStallKind, RegionalWorld,
    },
    storeys::StoreyPosition,
};

fn walk(world: &mut Sandbox, court: PublicCourt, target: Point) {
    let start = world.player();
    let mut pending = VecDeque::from([start]);
    let mut previous = BTreeMap::from([(start, start)]);
    while let Some(at) = pending.pop_front() {
        if at == target {
            let mut route = Vec::new();
            let mut point = target;
            while point != start {
                route.push(point);
                point = previous[&point];
            }
            for step in route.into_iter().rev() {
                let at = world.player();
                assert!(world.step(step.x - at.x, step.y - at.y));
            }
            return;
        }
        for (dx, dy) in [(1, 0), (0, -1), (-1, 0), (0, 1)] {
            let next = Point::new(at.x + dx, at.y + dy);
            if court.tile(next).is_some()
                && !previous.contains_key(&next)
                && world.can_step_between(at, next)
            {
                previous.insert(next, at);
                pending.push_back(next);
            }
        }
    }
    panic!("Unreachable court tile {target:?} from {start:?}");
}

#[test]
fn market_pavilion_counters_keep_finite_stock_on_their_signed_worktops() {
    use ItemKind::{Apple, Bread, GlazedBowl, Preserves, StonewareMug};
    use MarketStallKind::{Craft, Pantry, Produce};

    let region = RegionalWorld::with_version(42, MARKET_PAVILION_REGION_GENERATOR_VERSION).unwrap();
    let pavilion = region.market_pavilions().first().expect("ordinary market");
    let court = pavilion.court;
    let stalls = [Produce, Pantry, Craft].map(|kind| {
        *pavilion
            .stalls
            .iter()
            .find(|stall| stall.kind == kind)
            .unwrap()
    });
    let other_produce = pavilion
        .stalls
        .iter()
        .rev()
        .find(|stall| stall.kind == Produce)
        .unwrap()
        .point;
    assert_ne!(stalls[0].point, other_produce);
    let mut world = Sandbox::from_region_at(region, court.entrances[0]).unwrap();
    let original = stalls.map(|stall| world.outdoor_stock(stall.point).unwrap());
    let address = |stall: MarketStall| StoreyPosition {
        point: stall.point,
        level: 0,
    };
    let expected = [
        &[(Apple, 4)][..],
        &[(Bread, 2), (Preserves, 2)],
        &[(StonewareMug, 2), (GlazedBowl, 2)],
    ];
    for ((bin, stall), goods) in original.iter().zip(stalls).zip(expected) {
        assert_eq!(bin.at, address(stall));
        assert_eq!(bin.facing, stall.facing);
        assert_eq!(bin.capacity(), 4);
        assert_eq!(
            bin.stacks
                .iter()
                .map(|s| (s.item, s.quantity))
                .collect::<Vec<_>>(),
            goods
        );
    }

    let [produce, pantry, craft] = stalls.map(address);
    let [shop_produce, shop_pantry, shop_craft] = stalls.map(|stall| stall.stand);
    walk(&mut world, court, stalls[0].back);
    assert!(!world.take_item(produce, Apple));
    walk(&mut world, court, shop_produce);
    assert_eq!(world.nearby_stock().unwrap(), original[0]);
    assert!(!world.step(
        produce.point.x - shop_produce.x,
        produce.point.y - shop_produce.y
    ));
    for _ in 0..4 {
        assert!(world.take_item(produce, Apple));
    }
    assert!(!world.take_item(produce, Apple));
    assert!(
        world
            .outdoor_stock(produce.point)
            .unwrap()
            .stacks
            .is_empty()
    );
    assert_eq!(world.outdoor_stock(pantry.point).unwrap(), original[1]);
    assert_eq!(world.outdoor_stock(craft.point).unwrap(), original[2]);
    assert_eq!(
        world.outdoor_stock(other_produce).unwrap().stacks,
        original[0].stacks
    );
    assert!(world.eat_item(Apple));

    walk(&mut world, court, shop_pantry);
    assert!(world.take_item(pantry, Bread));
    assert!(!world.put_item(pantry, Apple));
    walk(&mut world, court, shop_craft);
    assert!(world.take_item(craft, StonewareMug));
    assert!(!world.put_item(craft, Bread));

    let saved = world.to_json().unwrap();
    drop(world);
    let mut cold = Sandbox::from_json(&saved).unwrap();
    assert_eq!(cold.to_json().unwrap(), saved);
    assert_eq!(cold.meals_eaten(), 1);
    assert!(cold.put_item(craft, StonewareMug));
    walk(&mut cold, court, shop_pantry);
    assert!(cold.put_item(pantry, Bread));
    walk(&mut cold, court, shop_produce);
    for _ in 0..3 {
        assert!(cold.put_item(produce, Apple));
    }
    assert!(cold.inventory().is_empty());
    assert_eq!(
        cold.outdoor_stock(produce.point).unwrap().stacks[0].quantity,
        3
    );
    assert_eq!(cold.outdoor_stock(pantry.point).unwrap(), original[1]);
    assert_eq!(cold.outdoor_stock(craft.point).unwrap(), original[2]);

    let mut forged: serde_json::Value = serde_json::from_str(&saved).unwrap();
    forged["stock"]["changes"][0]["building"] = serde_json::to_value(court.min).unwrap();
    assert!(cold.restore_json(&forged.to_string()).is_err());
    let mut forged: serde_json::Value = serde_json::from_str(&saved).unwrap();
    forged["stock"]["pocket"][0]["quantity"] = 99.into();
    assert!(cold.restore_json(&forged.to_string()).is_err());
}
