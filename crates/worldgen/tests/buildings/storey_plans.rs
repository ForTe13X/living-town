use std::collections::{BTreeMap, BTreeSet, VecDeque};

use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, Feature, Point, RoomKind, Terrain, WorldGen,
    furnishing::upper_home::{UpperProgram, upper_rooms},
    regional::{
        CELLAR_REGION_GENERATOR_VERSION, COMPACT_ATTACHED_REGION_GENERATOR_VERSION,
        RETAIL_REGION_GENERATOR_VERSION, ROOF_SERVICE_REGION_GENERATOR_VERSION, RegionalWorld,
        SETBACK_REGION_GENERATOR_VERSION, STUDIO_REGION_GENERATOR_VERSION,
    },
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, plan_building},
};

#[test]
fn generated_districts_have_reachable_landing_and_room_plans() {
    let mut requested_levels = BTreeSet::new();
    let mut kinds = [false; 3];
    let mut cellar_count = 0;
    for seed in [42, 731, 20261117, 573114] {
        let world = RegionalWorld::new(seed).unwrap();
        let center = world.spawn().chunk();
        let mut buildings = BTreeMap::new();
        for dy in -5..=5 {
            for dx in -5..=5 {
                for building in
                    world.buildings_in_chunk(ChunkCoord::new(center.x + dx, center.y + dy))
                {
                    if let Some(previous) = buildings.insert(building.id, building.clone()) {
                        assert_eq!(building, previous);
                    }
                }
            }
        }
        for building in buildings.values() {
            validate(building, &world);
            if let Some(cellar) = building
                .resolved_storeys
                .as_ref()
                .and_then(|plan| plan.floor(-1))
            {
                cellar_count += 1;
                assert!(
                    cellar
                        .cells
                        .iter()
                        .all(|cell| world.atlas().is_dry_ground(cell.point))
                );
                assert_ne!(building.door, world.first_outpost());
            }
            requested_levels.insert(building.storeys);
            match building.kind {
                BuildingKind::House if building.storeys > 1 => kinds[0] = true,
                BuildingKind::Shop if building.storeys > 1 => kinds[1] = true,
                BuildingKind::Apartment => kinds[2] = true,
                _ => {}
            }
        }
    }
    assert!((1..=5).all(|level| requested_levels.contains(&level)));
    assert!(requested_levels.iter().any(|&level| level >= 13));
    assert_eq!(kinds, [true; 3]);
    assert!(cellar_count > 0);
}

#[test]
fn compact_row_keeps_its_upper_rooms_closed_and_reachable_above_a_neighbor() {
    let world = RegionalWorld::with_version(42, COMPACT_ATTACHED_REGION_GENERATOR_VERSION).unwrap();
    let row = world.attached_homes_at(Point::new(52004, -213124)).unwrap();
    let mut interlocked = false;
    for bay in row.bays {
        let building = world
            .buildings_in_chunk(bay.door.chunk())
            .into_iter()
            .find(|building| building.id == bay.door)
            .unwrap();
        let plan = plan_building(&building);
        let ground = plan.floor(0).unwrap();
        let upper = plan.floor(1).unwrap();
        interlocked |= upper
            .cells
            .iter()
            .any(|cell| ground.cell(cell.point).is_none());
        validate(&building, &world);
    }
    assert!(interlocked, "expected upper rooms above a neighbor's grade");
}

#[test]
fn regional_studio_street_entrance_serves_the_recessed_wings_and_roof_headhouse() {
    let world = RegionalWorld::with_version(42, STUDIO_REGION_GENERATOR_VERSION).unwrap();
    let entrance = Point::new(51921, -212423);
    let studio = world.studio_building_at(entrance).unwrap();
    assert_eq!(studio.site.entrance, entrance);
    let building = world
        .buildings_in_chunk(entrance.chunk())
        .into_iter()
        .find(|p| p.id == entrance)
        .unwrap();
    validate(&building, &world);
}

#[test]
fn plans_from_both_sides_of_a_chunk_edge_have_identical_stairs() {
    let world = RegionalWorld::new(42).unwrap();
    let center = world.spawn().chunk();
    let (building, other) = (-3..=3)
        .flat_map(|dy| (-3..=3).map(move |dx| ChunkCoord::new(center.x + dx, center.y + dy)))
        .flat_map(|chunk| world.buildings_in_chunk(chunk))
        .filter(|building| building.storeys > 1)
        .find_map(|building| {
            let other = building
                .tiles
                .iter()
                .map(|point| point.chunk())
                .find(|&owner| owner != building.door.chunk())?;
            Some((building, other))
        })
        .expect("dense district has a multi-storey building spanning a chunk boundary");
    let from_door = world
        .buildings_in_chunk(building.door.chunk())
        .into_iter()
        .find(|plan| plan.id == building.id)
        .unwrap();
    let from_other = world
        .buildings_in_chunk(other)
        .into_iter()
        .find(|plan| plan.id == building.id)
        .unwrap();
    assert_eq!(plan_building(&from_door), plan_building(&from_other));
}

#[test]
fn stacked_storefront_projects_both_entries_without_displacing_dwellings() {
    let world = RegionalWorld::with_version(731, RETAIL_REGION_GENERATOR_VERSION).unwrap();
    let previous = RegionalWorld::with_version(731, CELLAR_REGION_GENERATOR_VERSION).unwrap();
    let center = world.spawn().chunk();
    let building = (-8..=8)
        .flat_map(|dy| (-8..=8).map(move |dx| ChunkCoord::new(center.x + dx, center.y + dy)))
        .flat_map(|chunk| world.buildings_in_chunk(chunk))
        .find(|plan| {
            plan.storefront.is_some_and(|shop| {
                shop.entrance.chunk() != plan.door.chunk() && shop.entrance.y < 0
            })
        })
        .expect("separate storefront and apartment doors span a signed chunk seam");
    let baseline = previous
        .buildings_in_chunk(building.door.chunk())
        .into_iter()
        .find(|plan| plan.id == building.id)
        .unwrap();
    let shop = building.storefront.unwrap();
    assert!(baseline.storefront.is_none());
    assert_eq!(baseline.tiles, building.tiles);
    assert_eq!(baseline.dwellings.len(), building.dwellings.len());
    assert_eq!(
        plan_building(&baseline).stairs,
        plan_building(&building).stairs
    );
    for point in [building.door, shop.entrance, shop.stockroom_door] {
        let chunk = point.chunk();
        let tile = world.tile(point);
        assert_eq!(tile.feature, Some(Feature::Door));
        assert_eq!(world.chunk(chunk).tile(point), Some(tile));
        assert_eq!(world.building_id_at(point), Some(building.id));
        assert!(world.buildings_in_chunk(chunk).contains(&building));
    }
    let approach_y = if building
        .tiles
        .contains(&Point::new(shop.entrance.x, shop.entrance.y + 1))
    {
        -1
    } else {
        1
    };
    assert_eq!(
        world
            .tile(Point::new(
                shop.entrance.x,
                shop.entrance.y + 2 * approach_y
            ))
            .terrain,
        Terrain::Pavement
    );
    validate(&building, &world);
}

#[test]
fn apartment_setbacks_keep_the_same_ground_use_and_stairs_across_chunks() {
    let world = RegionalWorld::with_version(731, SETBACK_REGION_GENERATOR_VERSION).unwrap();
    let previous = RegionalWorld::with_version(731, RETAIL_REGION_GENERATOR_VERSION).unwrap();
    let center = world.spawn().chunk();
    let mut seen = BTreeSet::new();
    let mut setback_uses = [false; 2];
    for building in (-8..=8)
        .flat_map(|dy| (-8..=8).map(move |dx| ChunkCoord::new(center.x + dx, center.y + dy)))
        .flat_map(|chunk| world.buildings_in_chunk(chunk))
        .filter(|building| building.kind == BuildingKind::Apartment)
    {
        if !seen.insert(building.id) {
            continue;
        }
        let plan = plan_building(&building);
        let Some(top) = plan.floors.last().filter(|floor| floor.level > 0) else {
            continue;
        };
        let lower = plan.floor(top.level - 1).unwrap();
        if top.cells.len() >= lower.cells.len() {
            continue;
        }
        setback_uses[usize::from(building.storefront.is_some())] = true;
        let baseline = previous
            .buildings_in_chunk(building.door.chunk())
            .into_iter()
            .find(|old| old.id == building.id)
            .unwrap();
        let old = plan_building(&baseline);
        assert_eq!(baseline.storefront, building.storefront);
        assert_eq!(baseline.tiles, building.tiles);
        assert_eq!(baseline.dwellings.len(), building.dwellings.len());
        assert_eq!(old.stairs, plan.stairs);
        assert_eq!(
            old.floors[..plan.floors.len() - 1],
            plan.floors[..plan.floors.len() - 1]
        );
        assert!(
            top.cells
                .iter()
                .all(|cell| lower.cell(cell.point).is_some())
        );
        for chunk in building
            .tiles
            .iter()
            .map(|point| point.chunk())
            .collect::<BTreeSet<_>>()
        {
            assert!(world.buildings_in_chunk(chunk).contains(&building));
        }
        validate(&building, &world);
        if setback_uses.into_iter().all(|seen| seen) {
            break;
        }
    }
    assert_eq!(setback_uses, [true, true]);
}

#[test]
fn downtown_landmark_joins_two_frontages_and_keeps_nested_walkable_floors() {
    let world = RegionalWorld::new(731).unwrap();
    let earlier = RegionalWorld::with_version(731, SETBACK_REGION_GENERATOR_VERSION).unwrap();
    let center = world.spawn().chunk();
    let landmark = (-12..=12)
        .flat_map(|dy| (-12..=12).map(move |dx| ChunkCoord::new(center.x + dx, center.y + dy)))
        .flat_map(|chunk| world.buildings_in_chunk(chunk))
        .find(|plan| plan.storeys >= 13)
        .expect("downtown has a consolidated podium");
    let chunks = landmark
        .tiles
        .iter()
        .map(|point| point.chunk())
        .collect::<BTreeSet<_>>();
    let source_ids: BTreeSet<_> = chunks
        .iter()
        .flat_map(|&chunk| earlier.buildings_in_chunk(chunk))
        .filter(|source| {
            source.kind == BuildingKind::Apartment && landmark.tiles.contains(&source.door)
        })
        .map(|source| source.id)
        .collect();
    assert_eq!(source_ids.len(), 2);
    assert!(chunks.len() > 1);
    for chunk in chunks {
        assert!(world.buildings_in_chunk(chunk).contains(&landmark));
    }
    assert_eq!(world.building_id_at(landmark.door), Some(landmark.id));
    assert_eq!(world.tile(landmark.door).feature, Some(Feature::Door));
    let plan = plan_building(&landmark);
    let has_roof_deck = usize::from(
        world.version() >= ROOF_SERVICE_REGION_GENERATOR_VERSION
            && plan.floor(landmark.storeys as i8).is_some(),
    );
    assert_eq!(
        plan.above_ground_floors(),
        usize::from(landmark.storeys) + has_roof_deck
    );
    assert_eq!(
        plan.stairs.len(),
        usize::from(landmark.storeys - 1) + has_roof_deck
    );
    assert!(plan.floors.windows(2).all(|pair| {
        pair[1]
            .cells
            .iter()
            .all(|cell| pair[0].cell(cell.point).is_some())
    }));
    assert!(
        landmark
            .dwellings
            .iter()
            .any(|unit| unit.entrance.level == landmark.storeys as i8 - 1)
    );
    validate(&landmark, &world);
}

#[test]
fn legacy_outpost_retains_its_exact_ground_plan() {
    let world = WorldGen::new(731);
    let building = world
        .buildings_in_chunk(world.first_outpost().chunk())
        .into_iter()
        .find(|plan| plan.door == world.first_outpost())
        .unwrap();
    let storeys = plan_building(&building);
    assert!(storeys.stairs.is_empty());
    assert_eq!(storeys.floors.len(), 1);
    let ground = storeys.floor(0).unwrap();
    assert_eq!(ground.props, building.props);
    assert_eq!(ground.cells.len(), building.tiles.len());
    assert_eq!(ground.cell(building.door), Some(FloorCellKind::Door));
    for cell in &ground.cells {
        let tile = world.tile(cell.point);
        assert_eq!(
            cell.kind == FloorCellKind::Wall,
            tile.feature == Some(Feature::Wall)
        );
    }
}

fn validate(building: &BuildingPlan, world: &RegionalWorld) {
    let topology = plan_building(building);
    let has_roof_deck = world.version() >= ROOF_SERVICE_REGION_GENERATOR_VERSION
        && building.kind == BuildingKind::Apartment
        && building.storeys >= 7
        && topology.floor(building.storeys as i8).is_some();
    assert_eq!(topology.id, building.id);
    assert_eq!(
        topology.above_ground_floors(),
        building.storeys as usize + usize::from(has_roof_deck),
        "stairs do not fit {:?} at {:?}",
        building.kind,
        building.id
    );
    assert_eq!(topology.stairs.len() + 1, topology.floors.len());
    assert!(topology.floor(-2).is_none());
    assert!(
        topology
            .floor(building.storeys as i8 + i8::from(has_roof_deck))
            .is_none()
    );
    let ground = topology.floor(0).unwrap();
    let ground_entrances = exterior_cell_doors(ground);
    let compact = world
        .attached_bay_at(building.door)
        .filter(|bay| bay.compact);
    let studio = world
        .studio_building_at(building.door)
        .filter(|s| s.site.entrance == building.id);
    let compound_lobby = world
        .compound_for_building(building.id)
        .filter(|site| site.lobby == building.id);
    if let Some(bay) = compact {
        assert_eq!(
            exterior_edge_doors(ground),
            BTreeSet::from([bay.door, bay.rear_door])
        );
        // Each exterior doorway by itself serves the entire furnished ground floor.
        assert!(reachable(ground, [bay.door]));
        assert!(reachable(ground, [bay.rear_door]));
    } else if studio.is_some() {
        assert_eq!(exterior_edge_doors(ground), BTreeSet::from([building.door]));
        assert!(reachable(ground, [building.door]));
    } else {
        if world.version()
            < worldgen::regional::RESIDENTIAL_SUITE_SUBDIVISION_REGION_GENERATOR_VERSION
        {
            assert!(ground.edges.is_empty());
        }
        let outdoor_toe = (building.kind == BuildingKind::Shop)
            .then(|| world.shop_access_at(building.id))
            .flatten()
            .filter(|access| access.kind == worldgen::regional::ShopAccessKind::ExteriorStair)
            .map(|access| access.resident_entrance);
        assert!(reachable(ground, ground_entrances.chain(outdoor_toe)));
    }
    let occupied_ground: BTreeSet<_> = building
        .props
        .iter()
        .map(|prop| prop.point)
        .chain([building.door, building.supply])
        .collect();
    for flight in &topology.stairs {
        assert_eq!(flight.upper.level, flight.lower.level + 1);
        let lower = topology.floor(flight.lower.level).unwrap();
        let upper = topology.floor(flight.upper.level).unwrap();
        if compact.is_some() {
            assert!(matches!(
                lower.cell(flight.lower.point),
                Some(FloorCellKind::Room(RoomKind::Living | RoomKind::Kitchen))
            ));
        } else {
            assert_eq!(
                lower.cell(flight.lower.point),
                Some(FloorCellKind::Room(RoomKind::Circulation))
            );
        }
        if flight.lower.level == -1 {
            assert!(matches!(
                upper.cell(flight.upper.point),
                Some(FloorCellKind::Room(_))
            ));
        } else {
            let living_landing = upper_rooms(world.seed(), world.version(), building, upper)
                .iter()
                .any(|room| {
                    room.program == UpperProgram::StairLanding
                        && room.building == building.id
                        && room.landing == flight.upper
                        && room.cells.contains(&flight.upper.point)
                });
            let kind = if has_roof_deck && flight.upper.level == building.storeys as i8 {
                RoomKind::Service
            } else if living_landing {
                assert!(compact.is_some());
                RoomKind::Living
            } else {
                RoomKind::Circulation
            };
            assert_eq!(
                upper.cell(flight.upper.point),
                Some(FloorCellKind::Room(kind))
            );
        }
        assert_eq!(topology.stair_at(flight.lower, true), Some(flight.upper));
        assert_eq!(topology.stair_at(flight.upper, false), Some(flight.lower));
        let run = [
            flight.lower.point,
            flight.treads[0],
            flight.treads[1],
            flight.treads[2],
            flight.upper.point,
        ];
        let dx = run[1].x - run[0].x;
        let dy = run[1].y - run[0].y;
        assert_eq!(dx.abs() + dy.abs(), 1);
        assert!(
            run.windows(2)
                .all(|pair| pair[1] == Point::new(pair[0].x + dx, pair[0].y + dy))
        );
        if flight.lower.level == -1 {
            assert!(run.iter().all(|&point| {
                !occupied_ground.contains(&point)
                    && lower.cell(point).is_some_and(FloorCellKind::walkable)
                    && lower.props.iter().all(|prop| prop.point != point)
            }));
            assert!(
                lower
                    .cells
                    .iter()
                    .all(|cell| ground.cell(cell.point).is_some())
            );
            assert!(
                flight
                    .treads
                    .iter()
                    .all(|&point| ground.cell(point) == Some(FloorCellKind::Opening))
            );
            assert!(reachable(lower, [flight.lower.point]));
            continue;
        }
        if compound_lobby.is_some() {
            assert!(run.iter().all(|&point| {
                lower.cell(point).is_some_and(FloorCellKind::walkable)
                    && lower.props.iter().all(|prop| prop.point != point)
                    && world.tract_compound_owner_on(point, flight.lower.level) == Some(building.id)
            }));
        } else {
            assert!(run.into_iter().all(|point| {
                !occupied_ground.contains(&point) && ground.cell(point).unwrap().walkable()
            }));
        }
        for point in flight.treads {
            assert_eq!(upper.cell(point), Some(FloorCellKind::Opening));
        }
        let above_entrance = upper.cell(building.door);
        if let Some(bay) = compact {
            assert!(exterior_edge_doors(upper).is_empty());
            for cell in &upper.cells {
                let at = cell.point;
                assert!(
                    (bay.min.x..bay.max.x).contains(&at.x)
                        && (bay.min.y..bay.max.y).contains(&at.y)
                );
                if ground.cell(at).is_none() {
                    // The upper room remains above the neighbor's borrowed grade strip.
                    assert_ne!(bay.rear_wall_offsets, [0, 0]);
                    assert!(world.building_id_at(at).is_some_and(|id| id != bay.door));
                    assert_eq!(world.compact_owner_at(at, upper.level), Some(bay.door));
                }
            }
        } else if studio.is_some() {
            assert!(exterior_edge_doors(upper).is_empty());
            assert!(upper.cells.iter().all(|c| lower.cell(c.point).is_some()));
            if upper.level == building.storeys as i8 - 1 {
                assert!(above_entrance.is_none());
                assert_eq!(upper.cells.iter().filter(|c| c.kind.walkable()).count(), 7);
                assert_eq!(upper.cells.len(), 10);
            } else {
                assert!(matches!(
                    above_entrance,
                    Some(FloorCellKind::Room(RoomKind::Circulation))
                ));
            }
        } else if let Some(site) = compound_lobby {
            let [dx, dy] = site.forward;
            let produce = site.produce.entrance;
            let setback = (produce.x - building.door.x) * dx + (produce.y - building.door.y) * dy;
            match setback.cmp(&0) {
                std::cmp::Ordering::Less
                    if world.version()
                        >= worldgen::regional::HIGHSTREET_UPPER_STUDY_REGION_GENERATOR_VERSION =>
                {
                    assert!(matches!(
                        above_entrance,
                        Some(FloorCellKind::Room(
                            RoomKind::Circulation | RoomKind::Reading
                        ))
                    ));
                }
                std::cmp::Ordering::Less => {
                    assert_eq!(
                        above_entrance,
                        Some(FloorCellKind::Room(RoomKind::Circulation))
                    );
                }
                std::cmp::Ordering::Equal => {
                    assert_eq!(above_entrance, Some(FloorCellKind::Wall));
                }
                std::cmp::Ordering::Greater => {
                    assert_eq!(above_entrance, None);
                }
            }
            assert!(upper.edges.is_empty());
            assert!(exterior_cell_doors(upper).next().is_none());
            assert!(upper.cells.iter().all(|cell| {
                let at = cell.point;
                let below = world.building_id_at(at);
                below == Some(building.id)
                    || below == Some(produce)
                    || (below.is_none()
                        && setback == -1
                        && ground.cell(Point::new(at.x + dx, at.y + dy)).is_some())
            }));
            assert!(upper.cells.iter().filter(|c| c.kind.walkable()).all(|c| {
                world.tract_compound_owner_on(c.point, upper.level) == Some(building.id)
            }));
        } else {
            if building.detached_family.is_some() {
                assert!(matches!(above_entrance, None | Some(FloorCellKind::Wall)));
            } else {
                assert_eq!(above_entrance, Some(FloorCellKind::Wall));
            }
            assert!(
                upper
                    .cells
                    .iter()
                    .all(|cell| ground.cell(cell.point).is_some())
            );
        }
        assert!(upper.props.iter().all(|prop| {
            !run.contains(&prop.point)
                && matches!(upper.cell(prop.point), Some(FloorCellKind::Room(_)))
        }));
        assert!(
            reachable(upper, [flight.upper.point]),
            "upper floor {:?} has an inaccessible room",
            flight.upper
        );
    }
}

fn exterior_cell_doors(floor: &FloorPlan) -> impl Iterator<Item = Point> + '_ {
    floor.cells.iter().filter_map(move |cell| {
        (cell.kind == FloorCellKind::Door
            && [(0, 1), (0, -1), (1, 0), (-1, 0)]
                .into_iter()
                .any(|(dx, dy)| {
                    floor
                        .cell(Point::new(cell.point.x + dx, cell.point.y + dy))
                        .is_none()
                }))
        .then_some(cell.point)
    })
}

fn exterior_edge_doors(floor: &FloorPlan) -> BTreeSet<Point> {
    let mut doors = BTreeSet::new();
    for cell in &floor.cells {
        for (dx, dy) in [(0, 1), (0, -1), (1, 0), (-1, 0)] {
            let outside = Point::new(cell.point.x + dx, cell.point.y + dy);
            if floor.cell(outside).is_some() {
                continue;
            }
            let edge = floor
                .edge_between(cell.point, outside)
                .expect("missing exterior partition on an edge-based floor");
            if let FloorEdgeKind::Door { anchor } = edge.kind {
                assert_eq!(cell.point, anchor);
                assert!(doors.insert(anchor));
            }
        }
    }
    doors
}

fn reachable(floor: &FloorPlan, entrances: impl IntoIterator<Item = Point>) -> bool {
    let mut remaining: BTreeSet<_> = floor
        .cells
        .iter()
        .filter(|cell| {
            cell.kind.walkable() && !floor.props.iter().any(|prop| prop.point == cell.point)
        })
        .map(|cell| cell.point)
        .collect();
    let mut pending = VecDeque::new();
    for entrance in entrances {
        assert!(remaining.remove(&entrance));
        pending.push_back(entrance);
    }
    while let Some(point) = pending.pop_front() {
        for (dx, dy) in [(0, 1), (0, -1), (1, 0), (-1, 0)] {
            let neighbor = Point::new(point.x + dx, point.y + dy);
            let can_cross = floor
                .edge_between(point, neighbor)
                .is_none_or(|edge| matches!(edge.kind, FloorEdgeKind::Door { .. }));
            if can_cross && remaining.remove(&neighbor) {
                pending.push_back(neighbor);
            }
        }
    }
    remaining.is_empty()
}
