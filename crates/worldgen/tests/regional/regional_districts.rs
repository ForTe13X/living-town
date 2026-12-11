use std::collections::{BTreeMap, HashSet, VecDeque};
use worldgen::{
    BuildingKind, CHUNK_SIZE, ChunkCoord, Feature, Point, Terrain,
    regional::{RegionalWorld, ShopAccessKind},
};

#[test]
fn district_tiles_match_plans_and_absolute_queries() {
    for seed in [42, 731, 20261117] {
        let world = RegionalWorld::new(seed).expect("a serviced district near the metro anchor");
        let center = world.spawn().chunk();
        let coords: Vec<_> = (-2..=2)
            .flat_map(|dy| (-2..=2).map(move |dx| ChunkCoord::new(center.x + dx, center.y + dy)))
            .collect();
        let mut buildings = BTreeMap::new();
        let mut floors = 0;
        for coord in coords {
            let chunk = world.chunk(coord);
            let plans = world.buildings_in_chunk(coord);
            let mut owners = BTreeMap::new();
            for plan in plans {
                for point in plan.tiles.iter().copied().filter(|p| p.chunk() == coord) {
                    assert!(owners.insert(point, plan.id).is_none());
                }
                if let Some(previous) = buildings.get(&plan.id) {
                    assert_eq!(previous, &plan);
                } else {
                    buildings.insert(plan.id, plan);
                }
            }
            let origin = coord.origin();
            for (index, tile) in chunk.tiles.iter().copied().enumerate() {
                let point = Point::new(
                    origin.x + index as i32 % CHUNK_SIZE,
                    origin.y + index as i32 / CHUNK_SIZE,
                );
                assert_eq!(tile.terrain == Terrain::Floor, owners.contains_key(&point));
                floors += usize::from(tile.terrain == Terrain::Floor);
                if index % 19 == 0 {
                    assert_eq!(world.tile(point), tile);
                    assert_eq!(world.building_id_at(point), owners.get(&point).copied());
                }
            }
        }
        assert!(buildings.len() >= 10, "dense neighborhood seed {seed}");
        assert!(buildings.values().any(|plan| plan.storeys >= 3));
        assert!(floors > 1_500, "built frontage seed {seed}");
        for plan in buildings.values() {
            let walkable: HashSet<_> = plan.room_tiles.iter().map(|(point, _)| *point).collect();
            let footprint: HashSet<_> = plan.tiles.iter().copied().collect();
            let mut reached: HashSet<_> = walkable
                .iter()
                .copied()
                .filter(|&point| {
                    [(0, 1), (0, -1), (1, 0), (-1, 0)]
                        .into_iter()
                        .any(|(dx, dy)| {
                            !footprint.contains(&Point::new(point.x + dx, point.y + dy))
                        })
                        && world.tile(point).feature == Some(Feature::Door)
                })
                .collect();
            assert!(reached.contains(&plan.door));
            if plan.kind == BuildingKind::Shop
                && let Some(access) = world.shop_access_at(plan.id)
                && access.kind == ShopAccessKind::ExteriorStair
            {
                // A recessed stair court has no grade door. Enter it at the first
                // supported footprint tile physically reached from the district pavement.
                let mut previous = access.resident_approach[0];
                assert_eq!(world.tile(previous).terrain, Terrain::Pavement);
                let entry = access
                    .resident_approach
                    .iter()
                    .skip(1)
                    .copied()
                    .chain([access.resident_entrance])
                    .find(|&p| {
                        assert_eq!(world.building_id_at(previous), None);
                        assert_eq!(previous.x.abs_diff(p.x) + previous.y.abs_diff(p.y), 1);
                        assert!(world.tile(p).walkable() && !world.ground_detail_blocks_at(p));
                        previous = p;
                        footprint.contains(&p)
                    })
                    .expect("exterior stair approach never entered the parcel");
                assert_eq!(world.building_id_at(entry), Some(plan.id));
                assert!(access.is_exterior_stair_cell(entry, 0) && walkable.contains(&entry));
                reached.insert(entry);
            }
            let mut pending: VecDeque<_> = reached.iter().copied().collect();
            while let Some(next) = pending.pop_front() {
                for (dx, dy) in [(0, 1), (0, -1), (1, 0), (-1, 0)] {
                    let p = Point::new(next.x + dx, next.y + dy);
                    if walkable.contains(&p) && reached.insert(p) {
                        pending.push_back(p);
                    }
                }
            }
            assert_eq!(reached, walkable, "disconnected room at {:?}", plan.door);
            assert!(walkable.contains(&plan.supply));
            if plan.kind == BuildingKind::House {
                let [unit] = plan.dwellings.as_slice() else {
                    panic!("house must declare one dwelling")
                };
                assert_eq!((unit.entrance.point, unit.entrance.level), (plan.door, 0));
                assert!(!unit.cells.is_empty());
                assert!(unit.cells.windows(2).all(|pair| pair[0] < pair[1]));
                assert!(
                    unit.cells
                        .iter()
                        .all(|point| *point != plan.door && walkable.contains(point))
                );
                if plan.resolved_storeys.is_none() {
                    assert_eq!(unit.cells.len() + 1, walkable.len());
                }
            }
        }
        assert_eq!(
            world.tile(world.first_outpost()).feature,
            Some(Feature::Door)
        );
        assert_eq!(world.tile(world.supply()).feature, Some(Feature::Supply));
        assert_eq!(world.tile(world.relay()).feature, Some(Feature::Relay));
    }
}

#[test]
fn county_roads_and_crossings_use_the_same_chunk_projection() {
    let world = RegionalWorld::new(731).unwrap();
    let atlas = world.atlas();
    let mut surfaces = [None, None];
    for segment in atlas.county_segments() {
        for step in 0..=24 {
            let part = |from, to| from + (to - from) * step / 24;
            let point = Point::new(
                part(segment.from.x, segment.to.x),
                part(segment.from.y, segment.to.y),
            );
            let sample = atlas.sample(point).unwrap();
            if sample.settlement.is_some() || sample.road.is_some() {
                continue;
            }
            let index = usize::from(sample.water);
            if surfaces[index].is_none() && atlas.county_road(point) {
                let tile = world.tile(point);
                assert_eq!(
                    tile.terrain,
                    if sample.water {
                        Terrain::Bridge
                    } else {
                        Terrain::Road
                    }
                );
                assert_eq!(world.chunk(point.chunk()).tile(point), Some(tile));
                assert!(tile.walkable());
                surfaces[index] = Some(point);
            }
        }
        if surfaces.iter().all(Option::is_some) {
            return;
        }
    }
    panic!("expected a county road and a rural water crossing");
}
