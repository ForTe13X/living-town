use std::collections::{BTreeMap, BTreeSet};

use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, Feature, Point, PropRole, RoomKind, Terrain,
    regional::{
        COMPACT_REGION_GENERATOR_VERSION, RegionalWorld, SHOP_ACCESS_REGION_GENERATOR_VERSION,
        ShopAccess, ShopAccessKind, ShopGoods,
    },
    storeys::{FloorCellKind, RoomNodeKind, StoreyPosition, plan_building},
};

struct RoomMeasure {
    area: usize,
    fixtures: usize,
    shelves: usize,
}

#[test]
fn merchant_specialty_preserves_the_signed_seed_mapping() {
    assert_eq!(ShopGoods::at(0, Point::new(0, 0)), ShopGoods::Groceries);
    assert_eq!(ShopGoods::at(0, Point::new(-1, 0)), ShopGoods::Books);
    assert_eq!(ShopGoods::at(0, Point::new(0, -1)), ShopGoods::Clothing);
    assert_eq!(
        ShopGoods::at(42, Point::new(53_680, -206_503)),
        ShopGoods::Books
    );
    assert_eq!(
        ShopGoods::at(731, Point::new(-195_941, 30_827)),
        ShopGoods::Clothing
    );
    assert_eq!(
        ShopGoods::at(u64::MAX, Point::new(i32::MAX, i32::MIN)),
        ShopGoods::Groceries
    );
}

fn fitted_shops(world: &RegionalWorld) -> BTreeMap<Point, BuildingPlan> {
    let center = world.spawn().chunk();
    let mut shops = BTreeMap::new();
    for dy in -14..=14 {
        for dx in -14..=14 {
            for plan in world.buildings_in_chunk(ChunkCoord::new(center.x + dx, center.y + dy)) {
                if plan.kind == BuildingKind::Shop && plan.resolved_storeys.is_some() {
                    shops.insert(plan.id, plan);
                }
            }
        }
    }
    shops
}

#[test]
fn fitted_shop_alternatives_preserve_parcels_retail_and_archived_access() {
    let mut orientations = BTreeSet::new();
    let mut seam_witness = false;
    let mut all_variants = BTreeSet::new();
    let mut room_counts = BTreeSet::new();
    let mut sales_rooms = Vec::new();
    let mut stockrooms = Vec::new();
    let mut largest_by_goods = BTreeMap::<ShopGoods, Vec<usize>>::new();
    for seed in [42, 731] {
        let v18 = RegionalWorld::with_version(seed, COMPACT_REGION_GENERATOR_VERSION).unwrap();
        let v19 = RegionalWorld::with_version(seed, SHOP_ACCESS_REGION_GENERATOR_VERSION).unwrap();
        let before = fitted_shops(&v18);
        let after = fitted_shops(&v19);
        assert!(after.len() >= 10);
        assert!(before.keys().eq(after.keys()));
        assert_eq!(v18.atlas().roads(), v19.atlas().roads());
        assert_eq!(v18.county_connections(), v19.county_connections());
        if seed == 731 {
            check_front_crossing(&v18, &v19);
        }
        for (id, plan) in after {
            let old = &before[&id];
            assert_eq!(plan.tiles, old.tiles);
            assert_eq!(plan.storeys, 2);
            assert_eq!((plan.door, plan.supply), (old.door, old.supply));
            assert_eq!(plan.dwellings.len(), old.dwellings.len());
            assert_eq!(plan.dwellings.len(), 1);
            let (sales, stock) = check_sales(&plan);
            room_counts.insert(sales.len());
            let largest = sales.iter().max_by_key(|room| room.area).unwrap();
            largest_by_goods
                .entry(ShopGoods::at(seed, id))
                .or_default()
                .push(10_000 * largest.fixtures / largest.area);
            sales_rooms.extend(sales);
            stockrooms.extend(stock);
            let old_access = v18.shop_access_at(id);
            assert!(
                old_access
                    .as_ref()
                    .is_none_or(|access| access.kind == ShopAccessKind::FrontLobby)
            );
            let Some(access) = v19.shop_access_at(id) else {
                assert_front_residence_unchanged(&plan, old);
                assert!(old_access.is_none());
                continue;
            };
            let first_with_variant = all_variants.insert(access.kind);
            assert_eq!(access.shop_entrance, id);
            assert_eq!(plan.dwellings[0].entrance, access.dwelling_door);
            assert!(
                access
                    .resident_approach
                    .windows(2)
                    .all(|pair| adjacent(pair[0]).contains(&pair[1]))
            );
            let path = &access.resident_approach;
            assert_eq!(v19.tile(path[0]).terrain, Terrain::Pavement);
            for &point in path {
                let tile = v19.tile(point);
                assert!(
                    matches!(tile.terrain, Terrain::Pavement | Terrain::Grass)
                        || (access.kind == ShopAccessKind::FrontLobby
                            && tile.terrain == Terrain::Road)
                );
                assert!(tile.walkable());
                assert_eq!(v19.building_id_at(point), None);
                assert_eq!(tile, v18.tile(point));
            }
            let outside = *path.last().unwrap();
            assert!(adjacent(outside).contains(&access.resident_entrance));
            if access.kind == ShopAccessKind::FrontLobby {
                assert_eq!(Some(access.clone()), old_access);
                assert_front_residence_unchanged(&plan, old);
                assert!((1..=9).contains(&path.len()));
                if first_with_variant {
                    check_projection(&v19, &plan, &access);
                }
            } else {
                assert_eq!(v19.shop_side_passage_selected_at(id), Some(true));
                assert_eq!(v18.shop_side_passage_selected_at(id), Some(true));
                assert_eq!(path.len(), 5);
                let inward = path[1].y - path[0].y;
                let across = access.resident_entrance.x - outside.x;
                assert!(matches!(inward, -1 | 1) && matches!(across, -1 | 1));
                assert_eq!(access.resident_entrance.y - id.y, 3 * inward);
                assert_eq!(
                    v18.tile(access.resident_entrance).feature,
                    Some(Feature::Wall)
                );
                if let Some(previous) = old_access {
                    assert_eq!(
                        v19.tile(previous.resident_entrance).feature,
                        Some(Feature::Wall)
                    );
                    assert_eq!(access.stockroom_door, previous.stockroom_door);
                }
                assert!(path.windows(2).all(|pair| {
                    v19.atlas()
                        .sample(pair[0])
                        .unwrap()
                        .elevation_m
                        .abs_diff(v19.atlas().sample(pair[1]).unwrap().elevation_m)
                        <= 1
                }));
                let seam = plan.tiles.iter().any(|point| point.chunk() != id.chunk());
                if orientations.insert((inward, across)) || (seam && !seam_witness) {
                    check_projection(&v19, &plan, &access);
                    seam_witness |= seam;
                }
            }
            check_routes(&plan, &access);
        }
    }
    assert_eq!(
        all_variants,
        BTreeSet::from([ShopAccessKind::FrontLobby, ShopAccessKind::SidePassage])
    );
    assert_eq!(
        orientations,
        BTreeSet::from([(-1, -1), (-1, 1), (1, -1), (1, 1)])
    );
    assert!(seam_witness);
    assert_eq!(room_counts, BTreeSet::from([1, 2, 3]));
    let area: usize = sales_rooms.iter().map(|room| room.area).sum();
    let sales_fixtures: usize = sales_rooms.iter().map(|room| room.fixtures).sum();
    let cuts = percentiles(sales_rooms.iter().map(|room| room.area));
    let coverage = 100.0 * sales_fixtures as f64 / area as f64;
    assert!(cuts[1] < 80);
    assert!((19.0..=30.0).contains(&coverage));
    println!(
        "{} sales rooms, area P10/P50/P90 {cuts:?} m², {sales_fixtures} fixtures in {area} sales m² ({coverage:.1}%)",
        sales_rooms.len(),
    );
    let sales_all = percentiles(
        sales_rooms
            .iter()
            .map(|room| 10_000 * room.fixtures / room.area),
    );
    let sales_shelves = percentiles(
        sales_rooms
            .iter()
            .map(|room| 10_000 * room.shelves / room.area),
    );
    let stock_all = percentiles(
        stockrooms
            .iter()
            .map(|room| 10_000 * room.fixtures / room.area),
    );
    assert!((2200..=3400).contains(&stock_all[1]));
    println!(
        "Room fixture coverage in hundredths of a percent (P10/P50/P90): sales all {sales_all:?}, sales shelving {sales_shelves:?}, {} stockrooms {stock_all:?}",
        stockrooms.len(),
    );
    for goods in [ShopGoods::Books, ShopGoods::Groceries, ShopGoods::Clothing] {
        let group = &largest_by_goods[&goods];
        assert!(group.len() > 25);
        let range = if goods == ShopGoods::Clothing {
            1200..=1650
        } else {
            2500..=3250
        };
        let pct = percentiles(group.iter().copied());
        println!(
            "{goods:?}, {} largest sales rooms. Fixture coverage (P10/P50/P90) {pct:?}",
            group.len()
        );
        assert!(range.contains(&pct[1]));
    }
}

fn check_front_crossing(archive: &RegionalWorld, current: &RegionalWorld) {
    // Both entrances on this village shop open directly onto the existing street.
    let shop = Point::new(-26_194, -21_318);
    let resident = Point::new(-26_210, -21_318);
    let access = current.shop_access_at(shop).unwrap();
    assert_eq!(archive.shop_access_at(shop), Some(access.clone()));
    assert_eq!(access.kind, ShopAccessKind::FrontLobby);
    assert_eq!(access.resident_entrance, resident);
    assert_eq!(current.tile(resident).feature, Some(Feature::Door));
    let expected: Vec<_> = (-21_325..=-21_319)
        .map(|y| Point::new(resident.x, y))
        .collect();
    assert_eq!(access.resident_approach, expected);
    for (index, &point) in expected.iter().enumerate() {
        let tile = current.tile(point);
        let terrain = if index == 0 {
            Terrain::Pavement
        } else {
            Terrain::Road
        };
        assert_eq!(tile.terrain, terrain);
        assert_eq!(tile.feature, None);
        assert_eq!(current.building_id_at(point), None);
        assert_eq!(current.chunk(point.chunk()).tile(point), Some(tile));
        assert_eq!(tile, archive.tile(point));
    }
}

fn percentiles(values: impl Iterator<Item = usize>) -> [usize; 3] {
    let mut values: Vec<_> = values.collect();
    values.sort_unstable();
    [10, 50, 90].map(|p| values[(values.len() - 1) * p / 100])
}

fn assert_front_residence_unchanged(plan: &BuildingPlan, old: &BuildingPlan) {
    let updated = plan.resolved_storeys.as_ref().unwrap();
    let archived = old.resolved_storeys.as_ref().unwrap();
    assert_eq!(plan.dwellings, old.dwellings);
    assert_eq!(updated.stairs, archived.stairs);
    assert_eq!(updated.floor(1), archived.floor(1));
}

fn adjacent(point: Point) -> [Point; 4] {
    [(-1, 0), (1, 0), (0, -1), (0, 1)].map(|(dx, dy)| Point::new(point.x + dx, point.y + dy))
}

fn check_projection(world: &RegionalWorld, plan: &BuildingPlan, access: &ShopAccess) {
    let structure = plan_building(plan);
    let mut chunks = BTreeMap::new();
    for point in plan
        .tiles
        .iter()
        .chain(&access.resident_approach)
        .copied()
        .collect::<BTreeSet<_>>()
    {
        let streamed = chunks
            .entry(point.chunk())
            .or_insert_with(|| world.chunk(point.chunk()))
            .tile(point)
            .unwrap();
        assert_eq!(streamed, world.tile(point));
        if let Some(cell) = structure.floor(0).unwrap().cell(point) {
            assert_eq!(world.building_id_at(point), Some(plan.id));
            assert_eq!(streamed.terrain, Terrain::Floor);
            let feature = match cell {
                FloorCellKind::Door => Some(Feature::Door),
                FloorCellKind::Wall => Some(Feature::Wall),
                _ => None,
            };
            assert_eq!(streamed.feature, feature);
            assert_eq!(
                world.ground_detail_blocks_at(point),
                plan.props.iter().any(|prop| prop.point == point)
            );
        }
    }
    for coord in plan
        .tiles
        .iter()
        .map(|point| point.chunk())
        .collect::<BTreeSet<_>>()
    {
        assert!(world.buildings_in_chunk(coord).contains(plan));
    }
    for prop in &plan.props {
        assert!(world.ground_detail_blocks_at(prop.point));
    }
}

fn check_sales(plan: &BuildingPlan) -> (Vec<RoomMeasure>, Vec<RoomMeasure>) {
    use FloorCellKind::{Door, Room};
    let structure = plan.resolved_storeys.as_ref().unwrap();
    let grade = structure.floor(0).unwrap();
    let stock = grade
        .cells
        .iter()
        .find(|cell| {
            cell.kind == Door
                && adjacent(cell.point)
                    .into_iter()
                    .any(|point| grade.cell(point) == Some(Room(RoomKind::Storage)))
        })
        .unwrap();
    let start = StoreyPosition {
        point: plan.door,
        level: 0,
    };
    let public =
        structure.reachable_cells(start, |door| door.point != stock.point || door.level != 0);
    let all = structure.reachable_cells(start, |_| true);
    let mut sales_props = 0;
    let mut storage_props = 0;
    for prop in &grade.props {
        match grade.cell(prop.point) {
            Some(Room(RoomKind::Retail)) => sales_props += 1,
            Some(Room(RoomKind::Storage)) => storage_props += 1,
            kind => panic!("misplaced shop fixture in {kind:?}"),
        }
        assert!(
            adjacent(prop.point)
                .into_iter()
                .any(|point| { all.contains(&StoreyPosition { point, level: 0 }) }),
            "fixture {:?} is isolated at {:?}",
            prop.point,
            plan.id
        );
    }
    for cell in &grade.cells {
        let at = StoreyPosition {
            point: cell.point,
            level: 0,
        };
        let fixture = grade.props.iter().any(|prop| prop.point == cell.point);
        if cell.kind == Room(RoomKind::Retail) && !fixture {
            assert!(
                public.contains(&at),
                "unreachable merchandise aisle at {at:?} for {:?}",
                plan.id
            );
        }
        if cell.kind == Room(RoomKind::Storage) {
            assert!(!public.contains(&at));
            assert_eq!(all.contains(&at), !fixture);
        }
    }
    assert!(sales_props >= 4);
    assert!(storage_props >= 2);
    let merchandise: BTreeSet<_> = grade
        .props
        .iter()
        .filter(|prop| {
            matches!(prop.role, PropRole::Shelf | PropRole::Table)
                && grade.cell(prop.point) == Some(Room(RoomKind::Retail))
        })
        .map(|prop| prop.point)
        .collect();
    for &p in &merchandise {
        if !merchandise.contains(&Point::new(p.x, p.y - 1)) {
            assert!(!(0..5).all(|offset| merchandise.contains(&Point::new(p.x, p.y + offset))));
        }
    }
    let topology = structure.room_topology();
    let measure = |role| {
        topology
            .nodes()
            .iter()
            .filter(|room| room.kind == RoomNodeKind::Room(role))
            .map(|room| {
                let props: Vec<_> = grade
                    .props
                    .iter()
                    .filter(|prop| room.cells.binary_search(&prop.point).is_ok())
                    .collect();
                RoomMeasure {
                    area: room.cells.len(),
                    fixtures: props.len(),
                    shelves: props
                        .iter()
                        .filter(|prop| prop.role == PropRole::Shelf)
                        .count(),
                }
            })
            .collect()
    };
    (measure(RoomKind::Retail), measure(RoomKind::Storage))
}

fn check_routes(plan: &BuildingPlan, access: &ShopAccess) {
    use FloorCellKind::{Door, Opening, Room};
    let storeys = plan_building(plan);
    let grade = storeys.floor(0).unwrap();
    let upper = storeys.floor(1).unwrap();
    let [stairs] = storeys.stairs.as_slice() else {
        panic!("expected one flight")
    };
    let at = |point, level| StoreyPosition { point, level };
    assert_eq!((stairs.lower.level, stairs.upper.level), (0, 1));
    assert_eq!(storeys.stair_at(stairs.lower, true), Some(stairs.upper));
    assert_eq!(storeys.stair_at(stairs.upper, false), Some(stairs.lower));
    assert!(
        stairs
            .treads
            .iter()
            .all(|&point| upper.cell(point) == Some(Opening)
                && grade.cell(point) == Some(Room(RoomKind::Circulation)))
    );

    let shop = at(access.shop_entrance, 0);
    let stock = at(access.stockroom_door, 0);
    let resident = at(access.resident_entrance, 0);
    let stock_open = storeys.reachable_cells(shop, |_| true);
    let stock_closed = storeys.reachable_cells(shop, |portal| portal != stock);
    assert!(stock_open.contains(&at(plan.supply, 0)));
    assert!(!stock_closed.contains(&at(plan.supply, 0)));
    let residential = storeys.reachable_cells(resident, |_| true);
    let unit_closed = storeys.reachable_cells(resident, |portal| portal != access.dwelling_door);
    assert!(residential.is_disjoint(&stock_open));
    assert!(residential.contains(&stairs.lower));
    assert!(unit_closed.contains(&stairs.upper));
    assert_eq!(
        unit_closed
            .iter()
            .filter(|at| at.level == 1)
            .copied()
            .collect::<Vec<_>>(),
        [stairs.upper]
    );
    for floor in &storeys.floors {
        for cell in &floor.cells {
            let point = at(cell.point, floor.level);
            let walkable =
                cell.kind.walkable() && floor.props.iter().all(|prop| prop.point != cell.point);
            assert_eq!(
                residential.contains(&point) || stock_open.contains(&point),
                walkable,
                "{point:?}, {:?} at {:?}",
                access.kind,
                plan.id
            );
        }
    }
    assert_eq!(upper.cell(access.dwelling_door.point), Some(Door));
    assert!(
        upper.props.iter().any(|prop| prop.role == PropRole::Cot
            && upper.cell(prop.point) == Some(Room(RoomKind::Rest)))
    );
    if access.kind == ShopAccessKind::SidePassage {
        let topology = storeys.room_topology();
        let door = topology.node_at(access.dwelling_door).unwrap();
        let lobby = topology
            .connections()
            .iter()
            .filter(|edge| edge.nodes.contains(&door))
            .map(|edge| {
                if edge.nodes[0] == door {
                    edge.nodes[1]
                } else {
                    edge.nodes[0]
                }
            })
            .find(|&node| {
                topology.nodes()[node].kind == RoomNodeKind::Room(RoomKind::Circulation)
                    && topology.nodes()[node].cells.len() > 1
            })
            .unwrap();
        let mut branches = Vec::new();
        for connection in topology
            .connections()
            .iter()
            .filter(|edge| edge.nodes.contains(&lobby))
        {
            let gate = connection
                .nodes
                .into_iter()
                .find(|&node| node != lobby)
                .unwrap();
            assert_eq!(topology.nodes()[gate].kind, RoomNodeKind::Door);
            if gate != door {
                let room = topology
                    .connections()
                    .iter()
                    .filter(|edge| edge.nodes.contains(&gate))
                    .flat_map(|edge| edge.nodes)
                    .find(|&node| node != lobby && node != gate)
                    .unwrap();
                branches.push(topology.nodes()[room].kind);
            }
        }
        assert_eq!(branches.len(), 3);
        for role in [RoomKind::Bath, RoomKind::Kitchen, RoomKind::Living] {
            assert!(branches.contains(&RoomNodeKind::Room(role)));
        }
    }
}
