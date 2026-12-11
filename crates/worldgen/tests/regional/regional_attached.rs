use std::collections::{BTreeSet, VecDeque};
use worldgen::{
    BuildingKind, Feature, Point, RoomKind, Terrain,
    region::SettlementKind,
    regional::{
        ATTACHED_HOMES_REGION_GENERATOR_VERSION, AttachedHomes,
        HOUSING_MIX_REGION_GENERATOR_VERSION, RegionalWorld,
    },
    storeys::{FloorCellKind, StoreyPosition},
};

fn witness(world: &RegionalWorld, center: Point, prefer_apartment: bool) -> AttachedHomes {
    let mut fallback = None;
    for radius in 0i32..20 {
        for y in -radius..=radius {
            for x in -radius..=radius {
                if x.abs().max(y.abs()) != radius {
                    continue;
                }
                if let Some(group) =
                    world.attached_homes_at(Point::new(center.x + 59 * x, center.y + 59 * y))
                {
                    if group.bays.len() >= 3
                        && (!prefer_apartment || group.previous.iter().any(|b| b.units > 1))
                    {
                        return group;
                    }
                    fallback.get_or_insert(group);
                }
            }
        }
    }
    fallback.expect("expected an occupied attached frontage")
}

#[test]
fn private_frontages_conserve_their_existing_units_and_are_projected_across_chunks() {
    for (seed, center) in [
        (42, Point::new(52266, -212894)),
        (101, Point::new(43659, -205122)),
    ] {
        let world =
            RegionalWorld::with_version(seed, ATTACHED_HOMES_REGION_GENERATOR_VERSION).unwrap();
        let previous =
            RegionalWorld::with_version(seed, HOUSING_MIX_REGION_GENERATOR_VERSION).unwrap();
        assert_eq!(world.version(), ATTACHED_HOMES_REGION_GENERATOR_VERSION);
        let original_walk = if seed == 42 {
            Point::new(52144, -212954)
        } else {
            Point::new(43501, -205368)
        };
        let ordinary = world
            .attached_bay_at(original_walk)
            .expect("the captured street door");
        assert_eq!(ordinary.rear_wall_offsets, [0, 0]);
        let row = witness(&world, center, true);
        assert!(row.previous.iter().any(|d| d.units >= 5));
        eprintln!(
            "seed {seed}: block {:?} doors {:?} predecessors {:?}, {}x{}",
            row.block,
            row.bays.iter().map(|b| b.door).collect::<Vec<_>>(),
            row.previous,
            row.bay_width,
            row.depth
        );
        assert!(previous.attached_homes_at(row.bays[0].door).is_none());
        assert_eq!(
            u32::try_from(row.bays.len()).unwrap(),
            row.previous.iter().map(|p| u32::from(p.units)).sum()
        );
        for donor in &row.previous {
            let old = previous
                .buildings_in_chunk(donor.door.chunk())
                .into_iter()
                .find(|b| b.id == donor.door)
                .unwrap();
            assert_eq!(old.dwellings.len(), usize::from(donor.units));
        }
        for (i, bay) in row.bays.iter().enumerate() {
            assert_eq!(world.attached_bay_at(bay.door).as_ref(), Some(bay));
            assert_eq!(world.attached_homes_at(bay.door).as_ref(), Some(&row));
            let plan = world
                .buildings_in_chunk(bay.door.chunk())
                .into_iter()
                .find(|b| b.id == bay.door)
                .unwrap();
            let structure = plan.resolved_storeys.as_ref().unwrap();
            assert_eq!(
                (plan.kind, plan.storeys, plan.dwellings.len()),
                (BuildingKind::House, 2, 1)
            );
            assert_eq!(plan.dwellings[0].entrance.point, bay.door);
            assert_eq!(structure.stairs.len(), 1);
            assert_eq!(world.tile(bay.sidewalk).terrain, Terrain::Pavement);
            for &door in &[bay.door, bay.rear_door] {
                assert_eq!(world.tile(door).feature, Some(Feature::Door));
            }
            let mut chunks = BTreeSet::new();
            for &tile in &plan.tiles {
                chunks.insert(tile.chunk());
            }
            for chunk in chunks {
                let plans = world.buildings_in_chunk(chunk);
                assert_eq!(plans.iter().find(|b| b.id == bay.door), Some(&plan));
                let projected = world.chunk(chunk);
                for &at in plan.tiles.iter().filter(|t| t.chunk() == chunk) {
                    assert_eq!(projected.tile(at).unwrap(), world.tile(at));
                    assert_eq!(world.building_id_at(at), Some(bay.door));
                }
            }
            let stair = structure.stairs[0];
            for floor in &structure.floors {
                let solid: BTreeSet<_> = floor.props.iter().map(|p| p.point).collect();
                let walk: BTreeSet<_> = floor
                    .cells
                    .iter()
                    .filter(|c| c.kind.walkable() && !solid.contains(&c.point))
                    .map(|c| c.point)
                    .collect();
                let start = if floor.level == 0 {
                    bay.door
                } else {
                    stair.upper.point
                };
                let mut seen = BTreeSet::from([start]);
                let mut queue = VecDeque::from([start]);
                while let Some(at) = queue.pop_front() {
                    for (dx, dy) in [(-1, 0), (1, 0), (0, 1), (0, -1)] {
                        let next = Point::new(at.x + dx, at.y + dy);
                        if walk.contains(&next) && seen.insert(next) {
                            queue.push_back(next);
                        }
                    }
                }
                assert!(
                    walk.is_subset(&seen),
                    "floor {}, bay {:?}, blocked {:?}",
                    floor.level,
                    bay,
                    walk.difference(&seen).collect::<Vec<_>>()
                );
                if floor.level == 0 {
                    assert!(seen.contains(&stair.lower.point));
                    assert!(seen.contains(&bay.rear_door));
                    assert!(
                        floor
                            .props
                            .iter()
                            .all(|p| world.ground_detail_blocks_at(p.point))
                    );
                } else {
                    assert!(
                        floor
                            .cells
                            .iter()
                            .any(|c| c.kind == FloorCellKind::Room(RoomKind::Rest)
                                && seen.contains(&c.point))
                    );
                    assert!(
                        stair
                            .treads
                            .into_iter()
                            .all(|p| floor.cell(p) == Some(FloorCellKind::Opening))
                    );
                }
                for (side, x) in [(0, bay.min.x), (1, bay.max.x - 1)] {
                    if bay.party_walls[side] {
                        assert!(
                            (bay.min.y..bay.max.y)
                                .all(|y| floor.cell(Point::new(x, y)) == Some(FloorCellKind::Wall))
                        )
                    }
                }
            }
            if let Some(next) = row.bays.get(i + 1) {
                assert_eq!(bay.max.x, next.min.x);
                assert_ne!(bay.mirrored, next.mirrored);
                assert!((bay.sidewalk.x..=next.sidewalk.x).all(|x| {
                    world.tile(Point::new(x, bay.sidewalk.y)).terrain == Terrain::Pavement
                }));
            }
            assert_eq!(
                structure.stair_at(
                    StoreyPosition {
                        point: stair.lower.point,
                        level: 0
                    },
                    true
                ),
                Some(stair.upper)
            );
        }
        let town = world
            .atlas()
            .settlements()
            .iter()
            .find(|s| s.kind == SettlementKind::Town)
            .unwrap();
        let row = witness(&world, town.center, false);
        assert_eq!(row.settlement, town.id);
    }
}

#[test]
fn stepped_party_wall_assigns_the_borrowed_room_to_one_home_on_both_storeys() {
    let world = RegionalWorld::with_version(42, ATTACHED_HOMES_REGION_GENERATOR_VERSION).unwrap();
    let origin = Point::new(52266, -212894);
    let row = (0i32..30)
        .find_map(|ring| {
            (-ring..=ring)
                .flat_map(|y| (-ring..=ring).map(move |x| (x, y)))
                .filter(|(x, y)| x.abs().max(y.abs()) == ring)
                .filter_map(|(x, y)| {
                    world.attached_homes_at(Point::new(origin.x + x * 59, origin.y + y * 59))
                })
                .find(|r| r.bays.iter().any(|b| b.rear_wall_offsets != [0, 0]))
        })
        .expect("a stepped frontage");
    let expanded = row
        .bays
        .iter()
        .find(|b| b.rear_wall_offsets[1] > 0 || b.rear_wall_offsets[0] < 0)
        .unwrap();
    eprintln!("stepped witness {:?} row {:?}", expanded.door, row);
    let west = expanded.rear_wall_offsets[0] < 0;
    let facing = (expanded.rear_door.y - expanded.door.y).signum();
    let borrowed = Point::new(
        if west {
            expanded.min.x - 1
        } else {
            expanded.max.x
        },
        expanded.door.y + facing * (i32::from(row.depth) - 3),
    );
    let wall = Point::new(borrowed.x + if west { -1 } else { 1 }, borrowed.y);
    assert_eq!(world.building_id_at(borrowed), Some(expanded.door));
    assert_eq!(world.tile(wall).feature, Some(Feature::Wall));
    let plans = world.buildings_in_chunk(borrowed.chunk());
    assert_eq!(
        plans.iter().filter(|p| p.tiles.contains(&borrowed)).count(),
        1
    );
    let building = plans.iter().find(|p| p.id == expanded.door).unwrap();
    for floor in &building.resolved_storeys.as_ref().unwrap().floors {
        // Another fixture-free depth in the borrowed strip lies at d-5 or d-2.
        let contains_room =
            (i32::from(expanded.jog_start) + 1..i32::from(row.depth) - 1).any(|d| {
                let tile = Point::new(borrowed.x, expanded.door.y + facing * d);
                matches!(
                    floor.cell(tile),
                    Some(FloorCellKind::Room(RoomKind::Rest | RoomKind::Kitchen))
                ) && !floor.props.iter().any(|s| s.point == tile)
            });
        assert!(contains_room);
        assert_eq!(floor.cell(wall), Some(FloorCellKind::Wall));
    }
    for bay in row.bays {
        let approaches = world.tile(bay.sidewalk);
        assert!(approaches.walkable());
        assert_eq!(world.tile(bay.rear_door).feature, Some(Feature::Door));
    }
}
