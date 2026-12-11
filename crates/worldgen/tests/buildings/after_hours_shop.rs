use std::collections::{BTreeMap, BTreeSet, VecDeque};

use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, Feature, Point, PropRole, RoomKind, Terrain,
    regional::{
        AFTER_HOURS_SHOP_REGION_GENERATOR_VERSION, HALL_HOTEL_REGION_GENERATOR_VERSION,
        RegionalWorld, ShopAccess, ShopAccessKind,
    },
    storeys::{BuildingStoreys, FloorCellKind, StoreyPosition},
};

fn grade(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}

fn next(point: Point) -> [Point; 4] {
    [(0, -1), (-1, 0), (1, 0), (0, 1)].map(|(x, y)| Point::new(point.x + x, point.y + y))
}

// Flood the actual supported cells using four-way motion and fixture occupancy. The outside
// rim is deliberately available on every side so a stray opening cannot hide behind a neighbor.
fn walk(
    storeys: &BuildingStoreys,
    street: Point,
    denied: impl Fn(StoreyPosition, FloorCellKind) -> bool,
    stairs: bool,
) -> BTreeSet<StoreyPosition> {
    let mut open = BTreeSet::new();
    let ground = storeys.floor(0).unwrap();
    for cell in &ground.cells {
        for dx in -1..=1 {
            for dy in -1..=1 {
                let p = Point::new(cell.point.x + dx, cell.point.y + dy);
                if ground.cell(p).is_none() {
                    open.insert(grade(p));
                }
            }
        }
    }
    for floor in &storeys.floors {
        for cell in &floor.cells {
            let at = StoreyPosition {
                point: cell.point,
                level: floor.level,
            };
            if cell.kind.walkable()
                && !denied(at, cell.kind)
                && floor.props.iter().all(|slot| slot.point != cell.point)
            {
                open.insert(at);
            }
        }
    }
    let start = grade(street);
    assert!(open.contains(&start));
    let mut reached = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(at) = queue.pop_front() {
        let horizontal = next(at.point).map(|p| StoreyPosition { point: p, ..at });
        let flight = stairs
            .then(|| storeys.stair_at(at, at.level == 0))
            .flatten();
        for to in horizontal.into_iter().chain(flight) {
            if open.contains(&to) && reached.insert(to) {
                queue.push_back(to);
            }
        }
    }
    reached
}

fn check_site(world: &RegionalWorld, plan: &BuildingPlan, access: &ShopAccess) {
    use FloorCellKind::{Door, Opening, Room};
    let storeys = plan.resolved_storeys.as_ref().unwrap();
    let lower = storeys.floor(0).unwrap();
    let upper = storeys.floor(1).unwrap();
    let [flight] = storeys.stairs.as_slice() else {
        panic!("shop must have one flight")
    };
    let [unit] = plan.dwellings.as_slice() else {
        panic!("shop must have one flat")
    };
    assert_eq!(unit.entrance, access.dwelling_door);
    let street = access.resident_approach[0];
    assert_eq!(world.tile(street).terrain, Terrain::Pavement);
    let outward = (street.y - plan.door.y).signum();
    assert!((1..=8).any(|step| {
        let point = Point::new(street.x, street.y + step * outward);
        let curb = world.tile(point);
        assert!(matches!(curb.terrain, Terrain::Pavement | Terrain::Road) && curb.walkable());
        matches!(curb.terrain, Terrain::Road)
    }));
    for (a, b) in access.resident_approach.iter().zip(
        access
            .resident_approach
            .iter()
            .skip(1)
            .chain([&access.resident_entrance]),
    ) {
        assert!(next(*a).contains(b));
        assert!(world.tile(*a).walkable());
        assert!(!world.ground_detail_blocks_at(*a));
        assert!(
            world
                .building_id_at(*a)
                .is_none_or(|owner| owner == plan.id)
        );
    }
    // The synthetic outside rim tests leakage at every facade. The real streamed
    // approach above may start several metres beyond it on a setback parcel.
    let street = *access.resident_approach.last().unwrap();
    assert_eq!(world.tile(plan.door).feature, Some(Feature::Door));
    assert_eq!(upper.cell(unit.entrance.point), Some(Door));
    assert_eq!(
        upper.cell(flight.upper.point),
        Some(Room(RoomKind::Circulation))
    );
    for tread in flight.treads {
        assert_eq!(lower.cell(tread), Some(Room(RoomKind::Circulation)));
        assert_eq!(upper.cell(tread), Some(Opening));
    }
    if access.kind == ShopAccessKind::ExteriorStair {
        assert_eq!(access.resident_entrance, flight.lower.point);
        assert_eq!(world.tile(access.resident_entrance).feature, None);
        let heading = Point::new(
            flight.treads[0].x - flight.lower.point.x,
            flight.treads[0].y - flight.lower.point.y,
        );
        // All three treads and the toe run beside the same physical shop wall.
        assert!([-1, 1].into_iter().any(|side| {
            [flight.lower.point]
                .into_iter()
                .chain(flight.treads)
                .all(|p| {
                    lower.cell(Point::new(p.x + side * heading.y, p.y - side * heading.x))
                        == Some(FloorCellKind::Wall)
                })
        }));
        let recess: Vec<_> = lower
            .cells
            .iter()
            .filter(|c| access.is_exterior_stair_cell(c.point, 0))
            .collect();
        assert!(recess.len() >= 14);
        let distance = flight.upper.point.x.abs_diff(unit.entrance.point.x)
            + flight.upper.point.y.abs_diff(unit.entrance.point.y);
        assert!((1..=3).contains(&distance));
        let mut deck = 0;
        for cell in recess {
            assert_eq!(cell.kind, Room(RoomKind::Circulation));
            match upper.cell(cell.point) {
                Some(Room(RoomKind::Circulation)) => deck += 1,
                Some(Opening) => assert!(flight.treads.contains(&cell.point)),
                None => {}
                other => panic!("unexpected material in the exterior stair recess {other:?}"),
            }
        }
        if access.is_transverse_rear_court() {
            assert_eq!((deck, distance), (3, 1));
            assert_eq!(flight.lower.point.y, flight.upper.point.y);
            assert!(
                next(unit.entrance.point)
                    .into_iter()
                    .any(|p| upper.cell(p) == Some(Room(RoomKind::Kitchen)))
            );
            assert_eq!(upper.cell(flight.lower.point), None);
        } else if access.is_frontage_stair() {
            assert_eq!((deck, distance), (6, 2));
            assert_eq!(flight.lower.point.y, flight.upper.point.y);
            assert!(
                next(unit.entrance.point)
                    .into_iter()
                    .any(|p| upper.cell(p) == Some(Room(RoomKind::Kitchen)))
            );
        } else {
            assert_eq!(deck, if distance == 1 { 1 } else { 2 * distance });
        }
    } else {
        assert_eq!(access.resident_entrance, plan.door);
        let gate = access.sales_stair_door().unwrap();
        assert_eq!(lower.cell(gate), Some(Door));
        assert!(
            next(gate)
                .iter()
                .any(|&p| lower.cell(p) == Some(Room(RoomKind::Retail)))
        );
        assert!(
            next(gate)
                .iter()
                .any(|&p| lower.cell(p) == Some(Room(RoomKind::Circulation)))
        );
        assert!(!walk(storeys, street, |at, _| at == grade(gate), true).contains(&flight.lower));
    }
    let open = walk(storeys, street, |_, _| false, true);
    let shut = walk(
        storeys,
        street,
        |at, kind| {
            at.level == 0
                && kind == Door
                && next(at.point)
                    .iter()
                    .any(|&p| lower.cell(p) == Some(Room(RoomKind::Retail)))
        },
        true,
    );
    let sales_removed = walk(
        storeys,
        street,
        |at, kind| at.level == 0 && kind == Room(RoomKind::Retail),
        true,
    );
    let unit_shut = walk(storeys, street, |at, _| at == unit.entrance, true);
    let stair_removed = walk(storeys, street, |_, _| false, false);
    let independent = access.kind == ShopAccessKind::ExteriorStair;
    for floor in &storeys.floors {
        for cell in &floor.cells {
            let at = StoreyPosition {
                point: cell.point,
                level: floor.level,
            };
            if !cell.kind.walkable() || floor.props.iter().any(|slot| slot.point == at.point) {
                continue;
            }
            assert!(
                open.contains(&at),
                "unreachable open-plan cell {at:?} in {:?}",
                plan.id
            );
            if at.level == 1 && unit.cells.contains(&at.point) {
                assert_eq!(shut.contains(&at), independent);
                assert_eq!(sales_removed.contains(&at), independent);
                assert!(!unit_shut.contains(&at));
                assert!(!stair_removed.contains(&at));
            }
        }
    }
    for role in [
        RoomKind::Bath,
        RoomKind::Rest,
        RoomKind::Kitchen,
        RoomKind::Living,
    ] {
        assert!(
            unit.cells
                .iter()
                .any(|&p| upper.cell(p) == Some(Room(role)))
        );
    }
    for floor in [lower, upper] {
        for slot in &floor.props {
            let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(slot.facing)];
            let point = Point::new(slot.point.x + dx, slot.point.y + dy);
            assert!(matches!(floor.cell(slot.point), Some(Room(_))));
            assert!(
                open.contains(&StoreyPosition {
                    point,
                    level: floor.level
                }),
                "blocked working side {slot:?} in {:?}",
                plan.id
            );
        }
    }
    assert!(
        upper
            .props
            .iter()
            .any(|p| p.role == PropRole::Cot && upper.cell(p.point) == Some(Room(RoomKind::Rest)))
    );
}

#[test]
fn broader_town_frontage_connects_a_parallel_stair_to_the_upstairs_kitchen() {
    let world = RegionalWorld::with_version(42, AFTER_HOURS_SHOP_REGION_GENERATOR_VERSION).unwrap();
    // Published generated town frontage, outside the two narrow metropolitan sample windows.
    let id = Point::new(86_968, -266_464);
    let plan = world
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|plan| plan.id == id)
        .unwrap();
    let access = world.shop_access_at(id).unwrap();
    assert!(access.is_frontage_stair());
    check_site(&world, &plan, &access);
    eprintln!(
        "town parallel {id:?}, public toe {:?}, landing {:?}, kitchen threshold {:?}",
        access.resident_entrance,
        plan.resolved_storeys.unwrap().stairs[0].upper,
        access.dwelling_door
    );
}

#[test]
fn regional_shops_keep_their_parcels_and_test_both_closed_sales_outcomes() {
    for seed in [42, 31122026] {
        let world = RegionalWorld::with_version(
            seed,
            worldgen::regional::REAR_SHOP_STAIR_REGION_GENERATOR_VERSION,
        )
        .unwrap();
        let old = RegionalWorld::with_version(seed, HALL_HOTEL_REGION_GENERATOR_VERSION).unwrap();
        let v33 =
            RegionalWorld::with_version(seed, AFTER_HOURS_SHOP_REGION_GENERATOR_VERSION).unwrap();
        let mut rear = 0;
        let mut short = 0;
        let center = world.spawn().chunk();
        let mut counted = BTreeSet::new();
        let mut census = BTreeMap::<ShopAccessKind, usize>::new();
        let mut parallel = 0;
        for dy in -10..=10 {
            for dx in -10..=10 {
                let chunk = ChunkCoord::new(center.x + dx, center.y + dy);
                for plan in world.buildings_in_chunk(chunk) {
                    if plan.kind != BuildingKind::Shop
                        || plan.dwellings.len() != 1
                        || !counted.insert(plan.id)
                    {
                        continue;
                    }
                    let Some(access) = world.shop_access_at(plan.id) else {
                        continue;
                    };
                    let previous = old
                        .buildings_in_chunk(plan.id.chunk())
                        .into_iter()
                        .find(|p| p.id == plan.id)
                        .unwrap();
                    assert_eq!(
                        (&plan.tiles, plan.supply, plan.dwellings.len()),
                        (&previous.tiles, previous.supply, previous.dwellings.len())
                    );
                    let archived_access = v33.shop_access_at(plan.id).unwrap();
                    assert_eq!(archived_access.kind, access.kind);
                    assert!(!archived_access.rises_toward_frontage());
                    let archived = v33
                        .buildings_in_chunk(plan.id.chunk())
                        .into_iter()
                        .find(|p| p.id == plan.id)
                        .unwrap();
                    if access.rises_toward_frontage() {
                        rear += 1;
                        assert_eq!(plan.tiles, archived.tiles);
                        assert_eq!(plan.supply, archived.supply);
                        assert_eq!(plan.dwellings.len(), archived.dwellings.len());
                        assert_eq!(access.stockroom_door, archived_access.stockroom_door);
                        let foot = access.resident_entrance;
                        let flight = &plan.resolved_storeys.as_ref().unwrap().stairs[0];
                        assert!(foot.y.abs_diff(plan.door.y) >= 10);
                        assert_eq!(
                            foot.y.abs_diff(plan.door.y),
                            flight.upper.point.y.abs_diff(plan.door.y) + 4
                        );
                        assert_eq!(flight.upper.point.x, foot.x);
                        assert_eq!(
                            plan.resolved_storeys
                                .as_ref()
                                .unwrap()
                                .floor(1)
                                .unwrap()
                                .cell(foot),
                            None
                        );
                        // The top and toe are at opposite ends of the stair. The
                        // public approach walks beside the entire flight before
                        // turning sideways, so nobody arrives through the treads.
                        let last = *access.resident_approach.last().unwrap();
                        assert_eq!(last.y, foot.y);
                        assert_eq!(last.x.abs_diff(foot.x), 1);
                        assert!(
                            access
                                .resident_approach
                                .iter()
                                .all(|point| !flight.treads.contains(point))
                        );
                        let (min, max) = world.shop_block_bounds_at(plan.id).unwrap();
                        assert!(plan.tiles.iter().all(
                            |p| (min.x..max.x).contains(&p.x) && (min.y..max.y).contains(&p.y)
                        ));
                    } else {
                        short += usize::from(access.kind == ShopAccessKind::ExteriorStair);
                        assert_eq!(archived_access, access);
                        assert_eq!(archived, plan);
                    }
                    let count = census.entry(access.kind).or_default();
                    *count += 1;
                    if matches!(
                        access.kind,
                        ShopAccessKind::ExteriorStair | ShopAccessKind::ThroughSales
                    ) {
                        if *count == 1 {
                            eprintln!(
                                "seed {seed} {:?} {:?}, toe {:?}, upper {:?}",
                                access.kind,
                                plan.id,
                                access.resident_entrance,
                                access.dwelling_door
                            );
                        }
                        check_site(&world, &plan, &access);
                        if access.is_frontage_stair() {
                            parallel += 1;
                            if parallel == 1 {
                                eprintln!(
                                    "seed {seed} frontage-parallel {:?}, toe {:?}, kitchen threshold {:?}",
                                    plan.id, access.resident_entrance, access.dwelling_door
                                );
                            }
                        }
                        assert!(old.shop_access_at(plan.id).is_none_or(|a| matches!(
                            a.kind,
                            ShopAccessKind::FrontLobby | ShopAccessKind::SidePassage
                        )));
                    } else {
                        assert_eq!(plan, previous);
                        assert_eq!(old.shop_access_at(plan.id), Some(access));
                    }
                }
            }
        }
        eprintln!("seed {seed} resolved shops {census:?}, including {parallel} frontage-parallel");
        assert_eq!(census.len(), 4);
        assert!(short > 0 && rear > 0);
        eprintln!("seed {seed}: {rear} rear approaches, {short} retained shorter flights");
    }
}

#[test]
fn transverse_courts_keep_the_stock_route_and_separate_public_stairs() {
    let mut covered = [false; 3];
    for seed in [42, 31122026] {
        let latest = RegionalWorld::with_version(
            seed,
            worldgen::regional::TRANSVERSE_SHOP_STAIR_REGION_GENERATOR_VERSION,
        )
        .unwrap();
        let archive = RegionalWorld::with_version(
            seed,
            worldgen::regional::REAR_SHOP_STAIR_REGION_GENERATOR_VERSION,
        )
        .unwrap();
        let center = latest.spawn().chunk();
        let mut seen = BTreeSet::new();
        let mut counts = [0; 3];
        for dy in -12..=12 {
            for dx in -12..=12 {
                for plan in latest.buildings_in_chunk(ChunkCoord::new(center.x + dx, center.y + dy))
                {
                    if plan.kind != BuildingKind::Shop
                        || plan.dwellings.len() != 1
                        || !seen.insert(plan.id)
                    {
                        continue;
                    }
                    let Some(access) = latest.shop_access_at(plan.id) else {
                        continue;
                    };
                    if !access.is_transverse_rear_court() {
                        continue;
                    }
                    check_site(&latest, &plan, &access);
                    let prev = archive
                        .buildings_in_chunk(plan.supply.chunk())
                        .into_iter()
                        .find(|s| s.supply == plan.supply)
                        .unwrap();
                    let original = archive.shop_access_at(prev.id).unwrap();
                    assert_eq!(original.kind, ShopAccessKind::ExteriorStair);
                    assert_eq!(original.stockroom_door, access.stockroom_door);
                    assert_eq!(prev.storeys, plan.storeys);
                    assert_eq!(prev.dwellings.len(), plan.dwellings.len());
                    assert_eq!(plan.id, plan.door);
                    let foot = access.resident_entrance;
                    let mut corner = false;
                    for sign in [-1, 1] {
                        if latest.tile(Point::new(foot.x + 3 * sign, foot.y)).terrain
                            == Terrain::Road
                        {
                            assert!((1..=2).all(|n| {
                                latest.tile(Point::new(foot.x + sign * n, foot.y)).terrain
                                    == Terrain::Pavement
                            }));
                            corner = true;
                        }
                    }
                    let setback = prev.door.y.abs_diff(plan.door.y);
                    let kind = if corner {
                        1
                    } else if setback > 0 {
                        2
                    } else {
                        0
                    };
                    if counts[kind] == 0 {
                        eprintln!(
                            "seed {seed} class {kind} shop {:?}, old {:?}, supply {:?}, foot {foot:?}, flat {:?}, setback {setback}",
                            plan.door, prev.door, plan.supply, access.dwelling_door
                        );
                    }
                    counts[kind] += 1;
                }
            }
        }
        eprintln!("seed {seed} transverse [flush, corner, setback] {counts:?}");
        assert!(counts.iter().sum::<i32>() > 0);
        for (found, count) in covered.iter_mut().zip(counts) {
            *found |= count > 0;
        }
    }
    assert!(covered.into_iter().all(|found| found));
}
