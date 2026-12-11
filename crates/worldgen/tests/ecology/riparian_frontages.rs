use std::collections::BTreeMap;
use worldgen::{
    BuildingPlan, Point, Terrain,
    regional::{
        RESIDENTIAL_LANDING_REGION_GENERATOR_VERSION as EARLIER,
        RIPARIAN_FRONTAGE_REGION_GENERATOR_VERSION as RESERVE, RegionalWorld,
    },
};

fn plan_at(world: &RegionalWorld, door: Point) -> Option<BuildingPlan> {
    world
        .buildings_in_chunk(door.chunk())
        .into_iter()
        .find(|plan| plan.door == door)
}

fn compare_frontages(seed: u64, released: Point, retained: Point, curb: [Point; 2]) {
    let earlier = RegionalWorld::with_version(seed, EARLIER).unwrap();
    let world = RegionalWorld::with_version(seed, RESERVE).unwrap();
    for (old, new) in [
        (earlier.spawn(), world.spawn()),
        (earlier.supply(), world.supply()),
        (earlier.relay(), world.relay()),
    ] {
        assert_eq!(old, new);
    }
    assert_eq!(earlier.atlas().roads(), world.atlas().roads());
    assert_eq!(earlier.atlas().rivers(), world.atlas().rivers());

    let previous = plan_at(&earlier, released).expect("occupied ordinary frontage");
    assert!(
        previous
            .tiles
            .iter()
            .any(|&point| world.atlas().is_riparian_reserve(point))
    );
    assert!(plan_at(&world, released).is_none());
    assert_eq!(world.building_id_at(released), None);
    assert!(previous.tiles.iter().any(|&point| {
        world.atlas().is_riparian_reserve(point)
            && matches!(
                world.tile(point).terrain,
                Terrain::Sand | Terrain::Grass | Terrain::Forest
            )
    }));

    let retained_plan = plan_at(&world, retained).expect("remaining dry frontage");
    assert_eq!(Some(&retained_plan), plan_at(&earlier, retained).as_ref());
    assert!(
        retained_plan
            .tiles
            .iter()
            .all(|&point| !world.atlas().is_riparian_reserve(point))
    );

    let [from, to] = curb;
    let dx = (to.x - from.x).signum();
    let dy = (to.y - from.y).signum();
    assert_eq!(dx.abs() + dy.abs(), 1);
    let length = from.x.abs_diff(to.x) + from.y.abs_diff(to.y);
    let mut chunks = BTreeMap::new();
    for offset in 0..=length as i32 {
        let p = Point::new(from.x + dx * offset, from.y + dy * offset);
        let tile = earlier.tile(p);
        assert!(matches!(tile.terrain, Terrain::Road | Terrain::Pavement));
        assert_eq!(world.tile(p), tile, "public contact {p:?}");
        let chunk = chunks
            .entry(p.chunk())
            .or_insert_with(|| world.chunk(p.chunk()));
        assert_eq!(chunk.tile(p), Some(tile));
    }
}

#[test]
fn footprint_and_private_lead_leave_the_town_bank_clear() {
    compare_frontages(
        731,
        Point::new(-101411, 29664),
        Point::new(-101436, 29663),
        [Point::new(-101411, 29659), Point::new(-101436, 29659)],
    );
}

#[test]
fn footprint_setback_respects_an_existing_road_crossing() {
    compare_frontages(
        20261117,
        Point::new(31913, -27661),
        Point::new(31913, -27644),
        [Point::new(31913, -27657), Point::new(31913, -27649)],
    );
}
