use sandbox_world::{ActionResult, Sandbox, stock::ItemKind};
use std::collections::{BTreeMap, VecDeque};
use worldgen::{
    BuildingKind, Feature, Point,
    regional::{GUEST_SUITE_REGION_GENERATOR_VERSION, MedicalExamFixture, RegionalWorld},
    storeys::StoreyPosition,
};

fn at(point: Point, level: i8) -> StoreyPosition {
    StoreyPosition { point, level }
}

fn walk_to(world: &mut Sandbox, target: Point) {
    let start = world.player();
    let level = world.player_level();
    let floor = world.active_interior().unwrap().floor(level).unwrap();
    let mut visited = BTreeMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    loop {
        let p = queue.pop_front().expect("reachable working square");
        if p == target {
            break;
        }
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let next = Point::new(p.x + dx, p.y + dy);
            if !visited.contains_key(&next)
                && floor.cell(next).is_some_and(|cell| cell.walkable())
                && (world.can_step_between(p, next)
                    || (world.interaction_feature_between(p, next) == Some(Feature::Door)
                        && !world.door_locked_at(at(next, level))))
            {
                visited.insert(next, p);
                queue.push_back(next);
            }
        }
    }
    let mut path = vec![target];
    while *path.last().unwrap() != start {
        path.push(visited[path.last().unwrap()]);
    }
    for next in path.into_iter().rev().skip(1) {
        let p = world.player();
        if !world.can_step_between(p, next) {
            assert_eq!(world.interact(next), ActionResult::DoorOpened);
        }
        assert!(world.step(next.x - p.x, next.y - p.y));
    }
}

fn blocks_ordinary_step(world: &mut Sandbox, fixture: MedicalExamFixture) {
    let working = fixture.working.point;
    let occupied = fixture.at.point;
    assert_eq!(world.player(), working);
    assert_eq!(world.player_level(), fixture.at.level);
    assert_eq!(world.active_building_kind(), Some(BuildingKind::Hospital));
    assert!(world.is_walkable(working));
    assert!(!world.is_walkable(occupied));
    assert!(!world.can_step_between(working, occupied));
    assert!(!world.step(occupied.x - working.x, occupied.y - working.y));
    assert_eq!(world.player(), working);
}

#[test]
fn an_exam_panel_blocks_only_its_crossing_and_keeps_the_open_air_fraction() {
    let region = RegionalWorld::new(42).unwrap();
    let campus = &region.medical_campuses()[0];
    let group = region
        .medical_exam_workgroups(campus.entrance)
        .iter()
        .find(|group| group.room_door == at(Point::new(55632, -192127), 0))
        .unwrap();
    let [a, b] = group.privacy.as_ref().unwrap().edges[0].map(|p| p.point);
    let records = group.records.working.point;
    let mut world = Sandbox::from_region_at(region, a).unwrap();
    let mut archived =
        Sandbox::new_region_at_version(42, GUEST_SUITE_REGION_GENERATOR_VERSION, a).unwrap();
    assert_eq!(world.active_building_kind(), Some(BuildingKind::Hospital));
    assert!(world.is_walkable(a) && world.is_walkable(b));
    assert_eq!(
        world.clinical_inside_fraction(),
        archived.clinical_inside_fraction()
    );
    assert!(archived.step(b.x - a.x, b.y - a.y));
    assert!(!world.can_step_between(a, b));
    assert!(!world.step(b.x - a.x, b.y - a.y));
    assert_eq!(world.player(), a);
    walk_to(&mut world, b);
    assert!(!world.can_step_between(b, a));
    walk_to(&mut world, records);
    let saved = world.to_json().unwrap();
    assert_eq!(
        world.restore_json(&saved).unwrap().to_json().unwrap(),
        saved
    );
}

#[test]
fn active_grade_preparation_is_solid_and_the_original_wash_counter_retains_stock() {
    let region = RegionalWorld::new(42).unwrap();
    let site = region.medical_campuses()[0].entrance;
    let room = region
        .medical_exam_workgroups(site)
        .iter()
        .find(|group| group.room_door == at(Point::new(55665, -192162), 0))
        .unwrap();
    let prep = room.prep.unwrap();
    let wash = room.wash;
    assert_eq!(prep.at, at(Point::new(55667, -192163), 0));
    assert_eq!(wash.at, at(Point::new(55666, -192163), 0));

    let mut world = Sandbox::from_region_at(region, prep.working.point).unwrap();
    blocks_ordinary_step(&mut world, prep);
    walk_to(&mut world, wash.working.point);
    blocks_ordinary_step(&mut world, wash);
    let stocked = |world: &Sandbox| {
        world
            .stock_within_reach()
            .into_iter()
            .find(|bin| bin.at == wash.at)
            .unwrap()
            .stacks
    };
    let before = stocked(&world);
    let unchanged = world.to_json().unwrap();
    assert!(
        before
            .iter()
            .any(|s| s.item == ItemKind::Bandage && s.quantity == 1)
    );
    assert!(world.take_item(wash.at, ItemKind::Bandage));
    assert!(!stocked(&world).iter().any(|s| s.item == ItemKind::Bandage));
    let carried = world.to_json().unwrap();
    let mut world = world.restore_json(&carried).unwrap();
    blocks_ordinary_step(&mut world, wash);
    assert!(world.put_item(wash.at, ItemKind::Bandage));
    assert_eq!(stocked(&world), before);
    assert_eq!(world.to_json().unwrap(), unchanged);

    let mut archived = Sandbox::new_region_at_version(42, 85, prep.working.point).unwrap();
    assert_eq!(
        archived.active_building_kind(),
        Some(BuildingKind::Hospital)
    );
    let [dx, dy] = [
        prep.at.point.x - prep.working.point.x,
        prep.at.point.y - prep.working.point.y,
    ];
    assert!(archived.step(dx, dy));
    assert_eq!(archived.player(), prep.at.point);
}

#[test]
fn the_active_upper_compact_workgroup_blocks_its_fixtures_after_a_real_stair_crossing() {
    let region = RegionalWorld::new(13781).unwrap();
    let campus = &region.medical_campuses()[0];
    let workgroup = region
        .medical_exam_workgroups(campus.entrance)
        .iter()
        .find(|group| group.room_door == at(Point::new(38196, -220448), 1))
        .unwrap();
    let wash = workgroup.wash;
    let records = workgroup.records;
    assert!(workgroup.prep.is_none());
    let flight = campus
        .building()
        .resolved_storeys
        .as_ref()
        .unwrap()
        .stairs
        .iter()
        .find(|flight| flight.lower.level == 0 && flight.upper.level == 1)
        .copied()
        .unwrap();
    let mut world = Sandbox::from_region_at(region, flight.lower.point).unwrap();
    assert!(world.use_stairs(true));
    assert_eq!(world.player(), flight.upper.point);

    for fixture in [wash, records] {
        walk_to(&mut world, fixture.working.point);
        blocks_ordinary_step(&mut world, fixture);
    }
}
