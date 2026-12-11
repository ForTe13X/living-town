use std::collections::{BTreeMap, HashSet, VecDeque};
use worldgen::{CHUNK_SIZE, ChunkCoord, Feature, Point, Terrain, WORLD_LIMIT, WorldGen};

#[test]
fn chunks_agree_with_absolute_samples_and_load_order_across_signed_seams() {
    let generator = WorldGen::new(0xf1ce_008e);
    let coordinates = [
        ChunkCoord::new(-3, -1),
        ChunkCoord::new(-1, -1),
        ChunkCoord::new(0, -1),
        ChunkCoord::new(-1, 0),
        ChunkCoord::new(0, 0),
        ChunkCoord::new(1, 0),
        Point::new(WORLD_LIMIT, WORLD_LIMIT).chunk(),
    ];
    let mut snapshots = BTreeMap::new();
    for coord in coordinates {
        let chunk = generator.chunk(coord);
        let origin = coord.origin();
        assert_eq!(chunk.tiles.len() as i32, CHUNK_SIZE * CHUNK_SIZE);
        for (index, tile) in chunk.tiles.iter().enumerate() {
            let point = Point::new(
                origin.x + index as i32 % CHUNK_SIZE,
                origin.y + index as i32 / CHUNK_SIZE,
            );
            assert_eq!(point.chunk(), coord);
            assert_eq!(chunk.tile(point), Some(*tile));
            assert_eq!(*tile, generator.tile(point));
        }
        assert_eq!(
            chunk.tile(Point::new(origin.x + CHUNK_SIZE, origin.y)),
            None
        );
        snapshots.insert(coord, chunk);
    }
    for coord in coordinates.into_iter().rev() {
        assert_eq!(generator.chunk(coord), snapshots[&coord]);
    }
}

#[test]
fn distant_signed_roads_connect_both_axes_through_regular_junctions() {
    for seed in [0, 17, u64::MAX] {
        let generator = WorldGen::new(seed);
        for center in [
            Point::new(-104, -104),
            Point::new(104, -104),
            Point::new(0, 0),
        ] {
            let visited = flood(&generator, center, 124, 124, None);
            for (x, y) in [(0, 104), (0, -104), (104, 0), (-104, 0)] {
                assert!(
                    visited.contains(&Point::new(center.x + x, center.y + y)),
                    "seed {seed}, junction {center:?}, direction ({x}, {y})"
                );
            }
        }
    }
}

#[test]
fn first_trip_has_a_closed_door_then_connected_supply_and_relay_for_many_seeds() {
    for seed in (0..96).chain([0xdead_beef, u64::MAX]) {
        let generator = WorldGen::new(seed);
        let spawn = generator.spawn();
        let door = generator.first_outpost();
        let supply = generator.supply();
        let relay = generator.relay();
        assert_ne!(
            generator.outpost(0, 0).unwrap().kind,
            generator.outpost(1, 0).unwrap().kind
        );
        assert_eq!(generator.tile(door).feature, Some(Feature::Door));
        assert!(!generator.tile(door).walkable());
        assert_eq!(generator.tile(supply).feature, Some(Feature::Supply));
        assert_eq!(generator.tile(relay).feature, Some(Feature::Relay));
        assert!(relay.x - spawn.x >= 65);
        assert_ne!(relay.chunk(), spawn.chunk());

        let closed = flood(&generator, spawn, 104, 49, None);
        assert!(
            neighbors(door).any(|point| closed.contains(&point)),
            "door approach, seed {seed}"
        );
        assert!(
            !closed.contains(&supply),
            "closed door did not gate supply, seed {seed}"
        );
        assert!(closed.contains(&relay), "relay, seed {seed}");

        let open = flood(&generator, spawn, 104, 49, Some(door));
        assert!(open.contains(&door), "open door, seed {seed}");
        assert!(open.contains(&supply), "supply, seed {seed}");
        assert!(open.contains(&relay), "relay, seed {seed}");
    }
}

#[test]
fn terrain_and_layout_vary_by_seed_without_assets() {
    let a = WorldGen::new(11);
    let b = WorldGen::new(312);
    let points = (-128..=128)
        .step_by(2)
        .flat_map(|y| (-128..=128).step_by(2).map(move |x| Point::new(x, y)));
    let mut kinds = [false; 7];
    let mut changed = 0;
    for point in points {
        let tile_a = a.tile(point);
        let tile_b = b.tile(point);
        kinds[tile_a.terrain as usize] = true;
        if tile_a != tile_b {
            changed += 1;
        }
    }
    assert_eq!(kinds, [true; 7]);
    assert!(changed > 12_000, "only {changed} samples changed");
    assert_ne!(a.first_outpost(), b.first_outpost());
    assert!(!a.tile(Point::new(WORLD_LIMIT + 1, 0)).walkable());
}

fn neighbors(point: Point) -> impl Iterator<Item = Point> {
    [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .into_iter()
        .map(move |(dx, dy)| Point::new(point.x + dx, point.y + dy))
}

fn flood(
    generator: &WorldGen,
    from: Point,
    radius_x: i32,
    radius_y: i32,
    open_door: Option<Point>,
) -> HashSet<Point> {
    let mut visited = HashSet::from([from]);
    let mut queue = VecDeque::from([from]);
    while let Some(point) = queue.pop_front() {
        for next in neighbors(point) {
            if (next.x - from.x).abs() > radius_x
                || (next.y - from.y).abs() > radius_y
                || visited.contains(&next)
            {
                continue;
            }
            let tile = generator.tile(next);
            if (matches!(tile.terrain, Terrain::Road | Terrain::Floor) && tile.walkable())
                || Some(next) == open_door
            {
                visited.insert(next);
                queue.push_back(next);
            }
        }
    }
    visited
}
