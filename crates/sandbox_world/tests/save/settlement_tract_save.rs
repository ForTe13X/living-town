use std::collections::{BTreeMap, BTreeSet, VecDeque};

use sandbox_world::{ActionResult, Sandbox};
use worldgen::{
    BuildingKind, Feature, Point, RoomKind,
    region::SettlementKind,
    regional::{
        HOUSING_MIX_REGION_GENERATOR_VERSION, RegionalWorld, TRACT_REGION_GENERATOR_VERSION,
        TractParcelKind, TractTile, URBAN_DENSITY_REGION_GENERATOR_VERSION,
        URBAN_LINK_REGION_GENERATOR_VERSION,
    },
    storeys::{FloorCellKind, FloorPlan},
};

#[test]
fn two_addresses_and_a_park_use_the_same_public_street_after_reload() {
    let region = RegionalWorld::with_version(731, TRACT_REGION_GENERATOR_VERSION).unwrap();
    let tract = region
        .settlement_tracts()
        .iter()
        .find(|site| site.settlement == 410)
        .unwrap()
        .clone();
    let house = tract
        .parcels
        .iter()
        .find(|parcel| parcel.kind == TractParcelKind::Home && parcel.plan().unwrap().storeys == 2)
        .unwrap();
    let service = tract
        .parcels
        .iter()
        .find(|parcel| parcel.kind == TractParcelKind::Service)
        .unwrap();
    let commons = tract
        .parcels
        .iter()
        .find(|parcel| parcel.kind == TractParcelKind::Commons)
        .unwrap();
    let mut world = Sandbox::from_region_at(region, tract.access).unwrap();
    for point in tract.street_centerline() {
        assert!(world.drive_step(point));
    }
    let public = |p| {
        matches!(
            tract.tile(p),
            Some(TractTile::Street | TractTile::Sidewalk | TractTile::Path)
        )
    };
    follow(&mut world, commons.approach, public);
    follow(&mut world, service.approach, public);
    assert!(!world.is_walkable(service.id));
    step(&mut world, service.id);
    let service_plan = service.plan().unwrap().resolved_storeys.unwrap();
    let grade = service_plan.floor(0).unwrap();
    let meeting = room(grade, RoomKind::Meeting);
    follow(&mut world, meeting, |p| passable(grade, p));
    assert_eq!(world.active_building_plan().unwrap().id, service.id);
    follow(&mut world, service.id, |p| passable(grade, p));
    step(&mut world, service.approach);

    follow(&mut world, house.approach, public);
    assert!(!world.is_walkable(house.id));
    step(&mut world, house.id);
    let plan = house.plan().unwrap().resolved_storeys.unwrap();
    let stairs = plan.stairs[0];
    let grade = plan.floor(0).unwrap();
    assert!(
        grade
            .props
            .iter()
            .all(|prop| !world.is_walkable(prop.point))
    );
    follow(&mut world, stairs.lower.point, |p| passable(grade, p));
    assert!(world.use_stairs(true));
    let upper = plan.floor(1).unwrap();
    let bedroom = room(upper, RoomKind::Rest);
    follow(&mut world, bedroom, |p| passable(upper, p));
    let saved = world.to_json().unwrap();
    let mut restored = Sandbox::from_json(&saved).unwrap();
    assert_eq!(
        restored.generation_version(),
        TRACT_REGION_GENERATOR_VERSION
    );
    assert_eq!(restored.to_json().unwrap(), saved);
    assert_eq!((restored.player(), restored.player_level()), (bedroom, 1));
    assert_eq!(restored.active_storeys(), Some(plan.as_ref()));
    assert!(restored.door_open(house.id));
    assert!(restored.door_open(service.id));
    assert!(!restored.open_storey_doors().is_empty());
    follow(&mut restored, stairs.upper.point, |p| passable(upper, p));
    assert!(restored.use_stairs(false));
    follow(&mut restored, house.id, |p| passable(grade, p));
    step(&mut restored, house.approach);
    follow(&mut restored, commons.approach, public);
}

#[test]
fn urban_drive_uses_both_existing_taps_and_restores_an_upper_address() {
    let region = RegionalWorld::with_version(42, URBAN_LINK_REGION_GENERATOR_VERSION).unwrap();
    let site = region
        .urban_districts()
        .iter()
        .find(|site| site.tier == SettlementKind::Metro)
        .unwrap()
        .clone();
    let home = site
        .parcels
        .iter()
        .find(|parcel| parcel.kind == TractParcelKind::Home && parcel.plan().unwrap().storeys == 2)
        .unwrap();
    let service = site
        .parcels
        .iter()
        .find(|parcel| parcel.kind == TractParcelKind::Service)
        .unwrap();
    let commons = site
        .parcels
        .iter()
        .find(|parcel| parcel.kind == TractParcelKind::Commons)
        .unwrap();
    assert_ne!(home.forward, service.forward);
    let left = site.road_connection(0).unwrap();
    let right = site.road_connection(1).unwrap();
    let circuit = site.street_loop();
    assert_eq!(left.last(), circuit.first());
    let mut world = Sandbox::from_region_at(region, site.accesses[0]).unwrap();
    for &next in left.iter().chain(circuit.iter().skip(1)) {
        assert!(world.drive_step(next));
    }
    for &next in circuit.iter().skip(1) {
        assert!(world.drive_step(next));
        if Some(&next) == right.last() {
            break;
        }
    }
    for next in right
        .iter()
        .rev()
        .skip(1)
        .copied()
        .chain([site.accesses[1]])
    {
        assert!(world.drive_step(next));
    }
    assert_eq!(world.player(), site.accesses[1]);
    for &next in &right {
        assert!(world.drive_step(next));
    }
    let public = |p| {
        matches!(
            site.tile(p),
            Some(TractTile::Street | TractTile::Sidewalk | TractTile::Path)
        )
    };
    follow(&mut world, service.approach, public);
    assert!(!world.is_walkable(service.id));
    step(&mut world, service.id);
    let service_stack = service.plan().unwrap().resolved_storeys.unwrap();
    let service_floor = service_stack.floor(0).unwrap();
    let meeting = room(service_floor, RoomKind::Meeting);
    follow(&mut world, meeting, |p| passable(service_floor, p));
    follow(&mut world, service.id, |p| passable(service_floor, p));
    step(&mut world, service.approach);
    follow(&mut world, commons.approach, public);
    follow(&mut world, home.approach, public);
    assert!(!world.is_walkable(home.id));
    step(&mut world, home.id);
    let stack = home.plan().unwrap().resolved_storeys.unwrap();
    let lower = stack.floor(0).unwrap();
    let stairs = stack.stairs[0];
    follow(&mut world, stairs.lower.point, |p| passable(lower, p));
    assert!(world.use_stairs(true));
    let upper = stack.floor(1).unwrap();
    let bedroom = room(upper, RoomKind::Rest);
    follow(&mut world, bedroom, |p| passable(upper, p));
    assert!(
        upper
            .props
            .iter()
            .all(|prop| !world.is_walkable(prop.point))
    );
    let saved = world.to_json().unwrap();
    let mut restored = Sandbox::from_json(&saved).unwrap();
    assert_eq!(
        restored.generation_version(),
        URBAN_LINK_REGION_GENERATOR_VERSION
    );
    assert_eq!(restored.to_json().unwrap(), saved);
    assert_eq!(restored.urban_district_at(home.id), Some(&site));
    assert_eq!(restored.active_building_plan().unwrap().id, home.id);
    assert_eq!((restored.player(), restored.player_level()), (bedroom, 1));
    assert!(restored.door_open(home.id));
    assert!(restored.door_open(service.id));
    assert!(!restored.open_storey_doors().is_empty());
    follow(&mut restored, stairs.upper.point, |p| passable(upper, p));
    assert!(restored.use_stairs(false));
    follow(&mut restored, home.id, |p| passable(lower, p));
    step(&mut restored, home.approach);
    follow(&mut restored, commons.approach, public);
}

#[test]
fn dense_walkup_restores_one_private_address_without_unlocking_neighbors() {
    let region = RegionalWorld::with_version(42, URBAN_DENSITY_REGION_GENERATOR_VERSION).unwrap();
    let site = region
        .urban_districts()
        .iter()
        .find(|site| site.dense_block().is_some())
        .unwrap()
        .clone();
    let (parcel, plan) = site
        .parcels
        .iter()
        .filter_map(|p| p.plan().map(|plan| (p, plan)))
        .find(|(_, plan)| plan.kind == BuildingKind::Apartment)
        .unwrap();
    let unit = plan
        .dwellings
        .iter()
        .find(|unit| unit.entrance.level == 1)
        .unwrap();
    let neighbors: BTreeSet<_> = plan
        .dwellings
        .iter()
        .filter(|other| other.entrance != unit.entrance)
        .map(|other| other.entrance)
        .collect();
    assert!(neighbors.iter().any(|at| at.level == 1));
    let stack = plan.resolved_storeys.as_ref().unwrap();
    let stairs = stack.stairs[0];
    let grade = stack.floor(0).unwrap();
    let upper = stack.floor(1).unwrap();
    let public_walk: Vec<_> = site.dense_walk().collect();
    let mut world = Sandbox::from_region_at(region, public_walk[0]).unwrap();
    for &point in &public_walk[1..] {
        step(&mut world, point);
    }
    follow(&mut world, parcel.approach, |p| {
        matches!(
            site.tile(p),
            Some(TractTile::Street | TractTile::Sidewalk | TractTile::Path)
        )
    });
    step(&mut world, parcel.id);
    let grade_passable =
        |p| passable(grade, p) && !neighbors.iter().any(|at| at.level == 0 && at.point == p);
    follow(&mut world, stairs.lower.point, grade_passable);
    assert!(world.use_stairs(true));
    let upper_passable =
        |p| passable(upper, p) && !neighbors.iter().any(|at| at.level == 1 && at.point == p);
    assert!(!world.is_walkable(unit.entrance.point));
    follow(&mut world, unit.entrance.point, upper_passable);
    assert!(world.door_open_at(unit.entrance));
    let bedroom = unit
        .cells
        .iter()
        .copied()
        .find(|&p| upper.cell(p) == Some(FloorCellKind::Room(RoomKind::Rest)) && upper_passable(p))
        .unwrap();
    follow(&mut world, bedroom, upper_passable);
    let saved = world.to_json().unwrap();
    let mut restored = Sandbox::from_json(&saved).unwrap();
    assert_eq!(
        restored.generation_version(),
        URBAN_DENSITY_REGION_GENERATOR_VERSION
    );
    assert_eq!(restored.to_json().unwrap(), saved);
    assert_eq!(restored.active_building_plan(), Some(&plan));
    assert_eq!((restored.player(), restored.player_level()), (bedroom, 1));
    assert!(restored.door_open(parcel.id));
    assert!(restored.door_open_at(unit.entrance));
    assert!(neighbors.iter().all(|&at| !restored.door_open_at(at)));
    follow(&mut restored, stairs.upper.point, upper_passable);
    assert!(restored.use_stairs(false));
    follow(&mut restored, parcel.id, grade_passable);
    step(&mut restored, parcel.approach);
}

#[test]
fn redistributed_homes_keep_grade_fixture_collision_after_entry_and_upstairs_reload() {
    let district = RegionalWorld::with_version(42, HOUSING_MIX_REGION_GENERATOR_VERSION).unwrap();
    let pair = district.housing_mix_at(Point::new(52266, -212894)).unwrap();
    assert_eq!(pair.buildings.map(|b| b.units), [2, 13]);
    let [small, large] = pair.buildings;
    let mut world = Sandbox::from_region_at(district, small.approach).unwrap();
    for address in [small, large] {
        step(&mut world, address.door);
        let plan = world.active_building_plan().unwrap().clone();
        assert_eq!(plan.id, address.door);
        assert_eq!(plan.dwellings.len(), usize::from(address.units));
        let floors = plan.resolved_storeys.as_ref().unwrap();
        let grade = floors.floor(0).unwrap();
        assert!(!grade.props.is_empty());
        assert!(
            grade
                .props
                .iter()
                .all(|prop| !world.is_walkable(prop.point))
        );
        let flight = floors.stairs[0];
        let open = |point| passable(grade, point);
        follow(&mut world, flight.lower.point, open);
        assert!(world.use_stairs(true));
        let bytes = world.to_json().unwrap();
        let mut restored = Sandbox::from_json(&bytes).unwrap();
        assert_eq!(restored.to_json().unwrap(), bytes);
        assert_eq!(restored.active_building_plan(), Some(&plan));
        assert!(
            plan.dwellings
                .iter()
                .all(|unit| !restored.door_open_at(unit.entrance))
        );
        assert!(restored.use_stairs(false));
        assert!(
            grade
                .props
                .iter()
                .all(|prop| !restored.is_walkable(prop.point))
        );
        follow(&mut restored, address.door, open);
        step(&mut restored, address.approach);
        world = restored;
        if address == small {
            // The two porches share this straight public sidewalk on the study seed.
            for y in small.approach.y + 1..=small.sidewalk.y {
                step(&mut world, Point::new(small.sidewalk.x, y));
            }
            for tile in pair.street_route().into_iter().skip(1) {
                step(&mut world, tile);
            }
            for y in (large.approach.y..large.sidewalk.y).rev() {
                step(&mut world, Point::new(large.approach.x, y));
            }
        }
    }
}

fn room(floor: &FloorPlan, kind: RoomKind) -> Point {
    floor
        .cells
        .iter()
        .find(|cell| cell.kind == FloorCellKind::Room(kind) && passable(floor, cell.point))
        .unwrap()
        .point
}

#[test]
fn attached_homes_keep_the_stepped_kitchen_and_two_private_stairs_after_reload() {
    let region = RegionalWorld::with_version(
        42,
        worldgen::regional::ATTACHED_HOMES_REGION_GENERATOR_VERSION,
    )
    .unwrap();
    let first = region.attached_bay_at(Point::new(52004, -213124)).unwrap();
    let row = region.attached_homes_at(first.door).unwrap();
    let west = first.rear_wall_offsets[0] < 0;
    let neighbor = row
        .bays
        .iter()
        .copied()
        .find(|b| {
            if west {
                b.max.x == first.min.x
            } else {
                b.min.x == first.max.x
            }
        })
        .unwrap();
    let mut world = Sandbox::from_region_at(region, first.sidewalk).unwrap();
    let street_y = first.sidewalk.y;
    for bay in [first, neighbor] {
        let from = world.player().x;
        for dx in 1..=(bay.sidewalk.x - from).abs() {
            step(
                &mut world,
                Point::new(from + dx * (bay.sidewalk.x - from).signum(), street_y),
            );
        }
        assert!(!world.is_walkable(bay.door));
        let toward = (bay.door.y - street_y).signum();
        for dy in 1..=(bay.door.y - street_y).abs() {
            step(&mut world, Point::new(bay.door.x, street_y + dy * toward));
        }
        let plan = world.active_building_plan().unwrap().clone();
        assert_eq!(plan.id, bay.door);
        let stack = plan.resolved_storeys.as_ref().unwrap();
        let stairs = stack.stairs[0];
        let grade = stack.floor(0).unwrap();
        let upper = stack.floor(1).unwrap();
        let in_borrowed = |p: Point| p.x < first.min.x || p.x >= first.max.x;
        let bed = if bay == first {
            let search = |f: &FloorPlan, kind| {
                f.cells
                    .iter()
                    .find(|c| {
                        c.kind == FloorCellKind::Room(kind)
                            && in_borrowed(c.point)
                            && passable(f, c.point)
                    })
                    .unwrap()
                    .point
            };
            let kitchen = search(grade, RoomKind::Kitchen);
            follow(&mut world, kitchen, |p| passable(grade, p));
            assert_eq!(world.active_building_plan().unwrap().id, first.door);
            let wall = Point::new(kitchen.x + if west { -1 } else { 1 }, kitchen.y);
            assert!(!world.is_walkable(wall));
            search(upper, RoomKind::Rest)
        } else {
            room(upper, RoomKind::Rest)
        };
        assert!(grade.props.iter().all(|p| !world.is_walkable(p.point)));
        follow(&mut world, bay.rear_door, |p| passable(grade, p));
        follow(&mut world, stairs.lower.point, |p| passable(grade, p));
        assert!(world.use_stairs(true));
        follow(&mut world, bed, |p| passable(upper, p));
        let bytes = world.to_json().unwrap();
        world = Sandbox::from_json(&bytes).unwrap();
        assert_eq!(world.to_json().unwrap(), bytes);
        assert_eq!((world.player(), world.player_level()), (bed, 1));
        assert_eq!(world.active_building_plan(), Some(&plan));
        assert!(upper.props.iter().all(|p| !world.is_walkable(p.point)));
        if bay == first {
            assert!(!world.door_open(neighbor.door));
        }
        follow(&mut world, stairs.upper.point, |p| passable(upper, p));
        assert!(world.use_stairs(false));
        follow(&mut world, bay.door, |p| passable(grade, p));
        for dy in 1..=(bay.door.y - street_y).abs() {
            step(&mut world, Point::new(bay.door.x, bay.door.y - dy * toward));
        }
    }
    assert_eq!(world.player(), neighbor.sidewalk);
}

fn passable(floor: &FloorPlan, p: Point) -> bool {
    floor.cell(p).is_some_and(FloorCellKind::walkable)
        && floor.props.iter().all(|prop| prop.point != p)
}

fn step(world: &mut Sandbox, target: Point) {
    if world.interaction_feature(target) == Some(Feature::Door) && !world.is_walkable(target) {
        assert_eq!(world.interact(target), ActionResult::DoorOpened);
    }
    let start = world.player();
    assert!(
        world.step(target.x - start.x, target.y - start.y),
        "{start:?} -> {target:?}"
    );
}

fn follow(world: &mut Sandbox, destination: Point, allowed: impl Fn(Point) -> bool) {
    let start = world.player();
    let mut previous = BTreeMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        if p == destination {
            break;
        }
        for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let next = Point::new(p.x + dx, p.y + dy);
            if let std::collections::btree_map::Entry::Vacant(edge) = previous.entry(next)
                && allowed(next)
            {
                edge.insert(p);
                queue.push_back(next);
            }
        }
    }
    assert!(
        previous.contains_key(&destination),
        "missing path from {start:?} to {destination:?}"
    );
    let mut path = Vec::new();
    let mut at = destination;
    while at != start {
        path.push(at);
        at = previous[&at];
    }
    for at in path.into_iter().rev() {
        step(world, at);
    }
}

#[test]
fn saved_v39_village_door_reopens_at_its_original_address() {
    let version = worldgen::regional::GALLERY_LIVING_ENTRY_REGION_GENERATOR_VERSION;
    let region = RegionalWorld::with_version(731, version).unwrap();
    let (approach, door) = region
        .settlement_tracts()
        .iter()
        .find(|s| s.id == Point::new(-11_642, -52_072))
        .unwrap()
        .parcels
        .iter()
        .find(|p| p.kind == TractParcelKind::Home)
        .map(|p| (p.approach, p.id))
        .unwrap();
    let mut world = Sandbox::from_region_at(region, approach).unwrap();
    assert_eq!(world.interact(door), ActionResult::DoorOpened);
    let bytes = world.to_json().unwrap();
    drop(world);
    let loaded = Sandbox::from_json(&bytes).unwrap();
    assert_eq!(loaded.generation_version(), version);
    assert_eq!(loaded.player(), approach);
    assert!(loaded.door_open(door));
    assert!(
        loaded
            .buildings_in_chunk(door.chunk())
            .iter()
            .any(|p| p.id == door)
    );
}
