use std::collections::{HashMap, HashSet, VecDeque};
use worldgen::{
    BuildingKind, BuildingPlan, CHUNK_SIZE, ChunkCoord, Feature, Outpost, Point, PropRole,
    RoomKind, Terrain, WORLD_LIMIT, WorldGen,
};

#[test]
fn interior_templates_leave_every_unoccupied_floor_reachable() {
    for seed in (0..96).chain([0xdead_beef, u64::MAX]) {
        let world = WorldGen::new(seed);
        for sector in [0, 1] {
            let outpost = world.outpost(sector, 0).unwrap();
            let plan = find_plan(world, outpost);
            let rooms: HashMap<_, _> = plan.room_tiles.iter().copied().collect();
            let occupied: HashSet<_> = plan.props.iter().map(|slot| slot.point).collect();
            assert_eq!(plan.kind, BuildingKind::Outpost(outpost.kind));
            assert_eq!(plan.supply, outpost.supply);
            assert_eq!(rooms[&plan.door], RoomKind::Circulation);
            assert_eq!(rooms[&plan.supply], RoomKind::Storage);
            assert_eq!(occupied.len(), 7, "seed {seed}, sector {sector}");
            for slot in &plan.props {
                let room = match slot.role {
                    PropRole::Cot | PropRole::Lamp => RoomKind::Rest,
                    PropRole::Shelf => RoomKind::Storage,
                    PropRole::Table | PropRole::Chair | PropRole::Counter => RoomKind::Workshop,
                    other => panic!("unexpected outpost fixture {other:?}"),
                };
                assert_eq!(rooms[&slot.point], room);
                assert_eq!(world.tile(slot.point).feature, None);
                assert!(slot.facing < 4);
            }

            let mut reachable = HashSet::from([plan.door]);
            let mut queue = VecDeque::from([plan.door]);
            while let Some(point) = queue.pop_front() {
                for next in neighbors(point) {
                    if rooms.contains_key(&next)
                        && !occupied.contains(&next)
                        && reachable.insert(next)
                    {
                        queue.push_back(next);
                    }
                }
            }
            assert!(reachable.contains(&plan.supply));
            assert_eq!(reachable.len() + occupied.len(), rooms.len());
        }
    }
}

#[test]
fn cross_chunk_plans_match_tile_ownership_on_both_sides_of_zero() {
    let mut crosses_signed_seam = false;
    for seed in 0..40 {
        let world = WorldGen::new(seed);
        for outpost in [(0, 0), (-1, 0), (-1, -1), (1, 0)]
            .into_iter()
            .filter_map(|(x, y)| world.outpost(x, y))
        {
            let plan = find_plan(world, outpost);
            let chunks: HashSet<_> = plan.tiles.iter().map(|point| point.chunk()).collect();
            crosses_signed_seam |=
                chunks.iter().any(|chunk| chunk.y == -1) && chunks.iter().any(|chunk| chunk.y == 0);
            for coord in chunks {
                let plans = world.buildings_in_chunk(coord);
                assert!(plans.contains(&plan));
                check_chunk_ownership(world, coord, &plans);
            }
        }
    }
    assert!(crosses_signed_seam);
}

#[test]
fn building_queries_respect_world_limits() {
    for seed in [0, 14, 37, u64::MAX] {
        let world = WorldGen::new(seed);
        for point in [
            Point::new(WORLD_LIMIT, 0),
            Point::new(-WORLD_LIMIT, 0),
            Point::new(WORLD_LIMIT, -WORLD_LIMIT),
            Point::new(-WORLD_LIMIT, WORLD_LIMIT),
        ] {
            let coord = point.chunk();
            check_chunk_ownership(world, coord, &world.buildings_in_chunk(coord));
        }
        let outside = Point::new(i32::MIN, i32::MAX);
        assert_eq!(world.building_id_at(outside), None);
        assert!(world.buildings_in_chunk(outside.chunk()).is_empty());
    }
}

fn check_chunk_ownership(world: WorldGen, coord: ChunkCoord, plans: &[BuildingPlan]) {
    let mut ownership = HashMap::new();
    for plan in plans {
        assert!(plan.tiles.iter().any(|point| point.chunk() == coord));
        for point in plan.tiles.iter().filter(|point| point.chunk() == coord) {
            assert!(ownership.insert(*point, plan.id).is_none());
        }
    }

    let origin = coord.origin();
    for y in 0..CHUNK_SIZE {
        for x in 0..CHUNK_SIZE {
            let point = Point::new(origin.x + x, origin.y + y);
            let id = ownership.get(&point).copied();
            assert_eq!(world.building_id_at(point), id);
            let tile = world.tile(point);
            assert_eq!(tile.terrain == Terrain::Floor, id.is_some());
            if tile.feature == Some(Feature::Door) {
                assert_eq!(id, Some(point));
            }
        }
    }
}

fn find_plan(world: WorldGen, outpost: Outpost) -> BuildingPlan {
    world
        .buildings_in_chunk(outpost.door.chunk())
        .into_iter()
        .find(|plan| plan.door == outpost.door)
        .unwrap()
}

fn neighbors(point: Point) -> [Point; 4] {
    [
        Point::new(point.x + 1, point.y),
        Point::new(point.x - 1, point.y),
        Point::new(point.x, point.y + 1),
        Point::new(point.x, point.y - 1),
    ]
}
