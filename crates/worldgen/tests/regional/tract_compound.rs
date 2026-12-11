use std::collections::{BTreeSet, VecDeque};
use worldgen::{
    BuildingKind, BuildingPlan, Feature, Point, PropRole, RoomKind, Terrain,
    regional::{RegionalWorld, TRACT_COMPOUND_REGION_GENERATOR_VERSION as VERSION, TractShopKind},
    storeys::{FloorCellKind, FloorPlan},
};

fn at(p: Point, [dx, dy]: [i32; 2], steps: i32) -> Point {
    Point::new(p.x + dx * steps, p.y + dy * steps)
}

fn region(from: Point, open: impl Fn(Point) -> bool) -> BTreeSet<Point> {
    assert!(open(from));
    let mut reached = BTreeSet::from([from]);
    let mut queue = VecDeque::from([from]);
    while let Some(p) = queue.pop_front() {
        for v in [[0, -1], [1, 0], [0, 1], [-1, 0]] {
            let q = at(p, v, 1);
            if open(q) && reached.insert(q) {
                queue.push_back(q);
            }
        }
    }
    reached
}

fn building(world: &RegionalWorld, id: Point) -> BuildingPlan {
    world
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|p| p.id == id)
        .unwrap()
}

fn passable(floor: &FloorPlan, at: Point) -> bool {
    floor.cell(at).is_some_and(FloorCellKind::walkable)
        && !floor.props.iter().any(|slot| slot.point == at)
}

fn assert_second_flat_private_rooms(lobby: &BuildingPlan) {
    let unit = lobby
        .dwellings
        .iter()
        .find(|unit| unit.entrance.level == 2)
        .expect("second flat");
    let floor = lobby.resolved_storeys.as_ref().unwrap().floor(2).unwrap();
    let visited = region(unit.entrance.point, |p| passable(floor, p));
    assert!(
        visited
            .iter()
            .any(|&p| floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Bath))),
        "no reachable bath in {:?}",
        lobby.id
    );
    let bed = floor
        .props
        .iter()
        .find(|slot| {
            slot.role == PropRole::Cot
                && floor.cell(slot.point) == Some(FloorCellKind::Room(RoomKind::Rest))
        })
        .expect("cot on a usable sleeping-room tile");
    let facing = [[0, -1], [1, 0], [0, 1], [-1, 0]][usize::from(bed.facing)];
    assert!(visited.contains(&at(bed.point, facing, 1)));
}

#[test]
fn generated_tracts_publish_buildings_parking_and_reachable_storeys_as_one_fit() {
    let mut directions = BTreeSet::new();
    let mut offsets = BTreeSet::new();
    for seed in [42, 99173] {
        let world = RegionalWorld::with_version(seed, VERSION).unwrap();
        let prior = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
        assert_eq!(prior.tract_compounds().count(), 0);
        let mut count = 0;
        for c in world.tract_compounds() {
            count += 1;
            directions.insert(c.forward);
            let original = building(&prior, c.id);
            assert_eq!(original.kind, BuildingKind::Shop);
            let site = world.settlement_tract_at(c.id).unwrap();
            let lease = prior
                .settlement_tract_at(c.id)
                .unwrap()
                .parcels
                .iter()
                .find(|p| p.id == c.id)
                .unwrap();
            let contains = |p: Point| {
                (lease.min.x..lease.max.x).contains(&p.x)
                    && (lease.min.y..lease.max.y).contains(&p.y)
            };
            assert!(site.parcels.iter().filter(|p| [c.lobby, c.produce.entrance, c.stationery.entrance].contains(&p.id)).count() == 3);
            let outdoors: BTreeSet<_> = [
                &c.covered_landing,
                &c.service_lane,
                &c.receiving_apron,
                &c.public_approach,
            ]
            .into_iter()
            .flat_map(|v| v.iter().copied())
            .collect();
            assert!(outdoors.iter().copied().all(contains));
            let clear = |p| outdoors.contains(&p) && world.tile(p).walkable();
            let reached = region(
                c.service_lane
                    .iter()
                    .copied()
                    .find(|&p| {
                        world.tile(at(p, c.forward, -1)).terrain == Terrain::Pavement
                            && !outdoors.contains(&at(p, c.forward, -1))
                    })
                    .unwrap(),
                clear,
            );
            assert!(
                outdoors
                    .iter()
                    .copied()
                    .filter(|&p| clear(p))
                    .all(|p| reached.contains(&p))
            );
            for post in c.canopy_posts.into_iter().chain(c.bench) {
                assert!(!c.public_approach.contains(&post));
                assert_eq!(world.tile(post).feature, Some(Feature::Wall));
            }
            let lobby = building(&world, c.lobby);
            assert_eq!(lobby.kind, BuildingKind::Apartment);
            assert_eq!(lobby.dwellings.len(), 2);
            assert_second_flat_private_rooms(&lobby);
            assert!(reached.contains(&at(c.lobby, c.forward, -1)));
            assert_eq!(world.tile(c.lobby).feature, Some(Feature::Door));
            let mut covered_produce = false;
            let stairs = lobby.resolved_storeys.as_ref().unwrap();
            let grade = stairs.floor(0).unwrap();
            let mail = grade
                .props
                .iter()
                .find(|slot| slot.point == c.lobby_mail)
                .unwrap();
            assert_eq!(mail.role, PropRole::Shelf);
            let facing = [[0, -1], [1, 0], [0, 1], [-1, 0]][usize::from(mail.facing)];
            let caretaker = at(mail.point, facing, 1);
            let entry = at(c.lobby, c.forward, 1);
            assert!(passable(grade, caretaker));
            assert!(passable(grade, entry) && entry != caretaker);
            let grade_route = region(entry, |p| p != caretaker && passable(grade, p));
            assert!(grade_route.contains(&stairs.stairs[0].lower.point));
            assert!(!stairs.stairs[0].treads.contains(&caretaker));
            for flight in &stairs.stairs {
                let lower = stairs.floor(flight.lower.level).unwrap();
                let upper = stairs.floor(flight.upper.level).unwrap();
                let below = if flight.lower.level == 0 {
                    c.lobby
                } else {
                    stairs.stairs[0].upper.point
                };
                assert!(region(below, |p| passable(lower, p)).contains(&flight.lower.point));
                let rooms = region(flight.upper.point, |p| passable(upper, p));
                let flat = lobby
                    .dwellings
                    .iter()
                    .find(|flat| flat.entrance.level == upper.level)
                    .unwrap();
                assert!(rooms.contains(&flat.entrance.point));
                assert!(
                    flat.cells
                        .iter()
                        .copied()
                        .filter(|&p| passable(upper, p))
                        .all(|p| rooms.contains(&p))
                );
                assert!(stairs.upper_home.contains_key(&upper.level));
                for cell in &flat.cells {
                    assert_eq!(
                        world.tract_compound_owner_on(*cell, upper.level),
                        Some(c.lobby)
                    );
                    assert!(
                        world
                            .buildings_in_chunk(cell.chunk())
                            .iter()
                            .any(|b| b.id == c.lobby)
                    );
                    covered_produce |= world.building_id_at(*cell) == Some(c.produce.entrance);
                }
            }
            assert!(covered_produce);
            for (shop, kind) in [
                (c.produce, TractShopKind::Produce),
                (c.stationery, TractShopKind::Stationery),
            ] {
                assert_eq!(world.tract_shop_kind(shop.entrance), Some(kind));
                let retail = building(&world, shop.entrance);
                assert_eq!(retail.kind, BuildingKind::Shop);
                assert!(retail.tiles.iter().copied().all(contains));
                assert!(retail.tiles.iter().all(|p| !outdoors.contains(p)));
                assert_eq!(world.building_id_at(shop.receiving), Some(shop.entrance));
                assert_eq!(world.tile(shop.receiving).feature, Some(Feature::Door));
                assert_eq!(world.tile(shop.entrance).feature, Some(Feature::Door));
                assert!(reached.contains(&at(shop.entrance, c.forward, -1)));
                assert!(reached.contains(&at(shop.receiving, c.forward, 1)));
                let floor = retail.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
                let signed = region(shop.entrance, |p| passable(floor, p));
                for stand in [shop.counter_side, shop.stock_side, shop.receiving] {
                    assert!(signed.contains(&stand));
                }
                let receiving = region(shop.receiving, |p| passable(floor, p));
                for role in [PropRole::Counter, PropRole::Chair] {
                    let fixture = floor
                        .props
                        .iter()
                        .find(|s| {
                            s.role == role
                                && floor.cell(s.point) == Some(FloorCellKind::Room(RoomKind::Staff))
                        })
                        .expect("staff alcove fixture");
                    let forward = [[0, -1], [1, 0], [0, 1], [-1, 0]][usize::from(fixture.facing)];
                    let stand = at(fixture.point, forward, 1);
                    assert!(receiving.contains(&stand));
                    assert_eq!(
                        floor.cell(stand),
                        Some(FloorCellKind::Room(RoomKind::Staff))
                    );
                }
                assert_eq!(
                    floor.cell(shop.stock),
                    Some(FloorCellKind::Room(RoomKind::Storage))
                );
                assert!(
                    floor
                        .props
                        .iter()
                        .any(|prop| prop.point == shop.counter && prop.role == PropRole::Counter)
                );
                assert!(
                    floor
                        .props
                        .iter()
                        .any(|prop| prop.point == shop.stock && prop.role == PropRole::Shelf)
                );
            }
            for point in c.parking_bays {
                assert!(contains(point) && !outdoors.contains(&point));
                assert!(
                    world
                        .parking_bays_in_chunk(point.chunk())
                        .iter()
                        .any(|bay| bay.center == point && bay.site == c.id)
                );
            }
            offsets.insert(
                c.produce.entrance.x.abs_diff(c.lobby.x) + c.produce.entrance.y.abs_diff(c.lobby.y),
            );
            eprintln!(
                "{seed} compound {:?} {:?}, produce {:?}, lobby {:?}, stationery {:?}",
                c.id, c.forward, c.produce.entrance, c.lobby, c.stationery.entrance
            );
        }
        assert!(count >= 1, "seed {seed} should admit a compound");
    }
    assert!(directions.len() >= 2);
    assert!(offsets.len() >= 2);
}

#[test]
fn ordinary_highstreet_compounds_fit_existing_addresses_and_publish_independent_storeys() {
    use worldgen::regional::{
        FrontageZone, HIGHSTREET_COMPOUND_REGION_GENERATOR_VERSION as CURRENT, ShopDisplayKind,
    };

    let mut directions = BTreeSet::new();
    let mut lobby_offsets = BTreeSet::new();
    for seed in [42, 99173] {
        let archive = RegionalWorld::with_version(seed, CURRENT - 1).unwrap();
        let world = RegionalWorld::with_version(seed, CURRENT).unwrap();
        assert_eq!(archive.highstreet_compounds().count(), 0);
        let site = world
            .highstreet_compounds()
            .find(|site| {
                let town = world.atlas().sample(site.id).unwrap().settlement.unwrap();
                town.kind == worldgen::region::SettlementKind::Metro
                    && site
                        .displays
                        .iter()
                        .any(|d| d.kind == ShopDisplayKind::ProduceIsland)
                    && site.displays.iter().any(|d| {
                        matches!(
                            d.kind,
                            ShopDisplayKind::RepairPier | ShopDisplayKind::RepairDisplay
                        )
                    })
            })
            .expect("ordinary two-shop metropolitan compound with fitted displays");
        let frontage = site.highstreet_frontage.unwrap();
        directions.insert(site.forward);
        lobby_offsets.insert([
            site.id.x.abs_diff(site.lobby.x),
            site.id.y.abs_diff(site.lobby.y),
        ]);
        assert_eq!(site.id, site.produce.entrance);
        assert_eq!(building(&archive, site.id).kind, BuildingKind::Shop);
        assert_eq!(
            archive
                .frontage_yard_at(frontage.former_yard)
                .unwrap()
                .operator,
            site.id
        );
        assert!(world.frontage_yard_at(frontage.former_yard).is_none());
        assert!(world.shop_access_at(site.id).is_none());

        for &p in &[site.id, site.stationery.entrance, site.lobby] {
            assert_eq!(world.frontage_zone_at(p), Some(FrontageZone::HighStreet));
            assert!(world.settlement_tract_at(p).is_none());
            assert_eq!(world.building_id_at(p), Some(p));
            assert_eq!(world.tract_compound_owner_on(p, 0), Some(p));
            assert_eq!(world.compound_for_building(p), Some(site));
            assert_eq!(world.tile(p).feature, Some(Feature::Door));
            assert_eq!(
                world.chunk(p.chunk()).tile(p),
                Some(world.tile(p)),
                "streamed grade tile at {p:?}"
            );
        }

        assert_eq!(world.tile(frontage.street).terrain, Terrain::Road);
        assert_eq!(world.tile(frontage.sidewalk).terrain, Terrain::Pavement);
        assert_eq!(world.tile(frontage.street), archive.tile(frontage.street));
        assert_eq!(
            world.tile(frontage.sidewalk),
            archive.tile(frontage.sidewalk)
        );
        let outdoors: BTreeSet<_> = [
            &site.covered_landing,
            &site.service_lane,
            &site.receiving_apron,
            &site.public_approach,
        ]
        .into_iter()
        .flat_map(|points| points.iter().copied())
        .collect();
        assert!(outdoors.iter().all(|p| world.building_id_at(*p).is_none()));
        let clear =
            |p| (p == frontage.sidewalk || outdoors.contains(&p)) && world.tile(p).walkable();
        let reached = region(frontage.sidewalk, clear);

        let lobby = building(&world, site.lobby);
        assert_eq!(lobby.dwellings.len(), 2);
        assert_second_flat_private_rooms(&lobby);
        if seed == 42 {
            let deep = world
                .highstreet_compounds()
                .find(|site| site.id == Point::new(-112510, 296232))
                .expect("regional compound with a five-tile produce setback");
            assert_eq!((deep.id.y - deep.lobby.y) * deep.forward[1], 4);
            assert_second_flat_private_rooms(&building(&world, deep.lobby));
        }
        assert!(reached.contains(&at(lobby.door, site.forward, -1)));
        let mut streamed = BTreeSet::new();
        for flat in &lobby.dwellings {
            assert!(
                flat.cells
                    .iter()
                    .any(|&p| world.building_id_at(p) == Some(site.produce.entrance))
            );
            for &p in &flat.cells {
                assert_eq!(
                    world.tract_compound_owner_on(p, flat.entrance.level),
                    Some(lobby.id)
                );
                if streamed.insert(p.chunk()) {
                    assert!(
                        world
                            .buildings_in_chunk(p.chunk())
                            .iter()
                            .any(|b| b.id == lobby.id)
                    );
                    assert!(world.compounds_in_chunk(p.chunk()).any(|c| c.id == site.id));
                }
            }
        }
        for shop in [site.produce, site.stationery] {
            let plan = building(&world, shop.entrance);
            let floor = plan.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
            assert_eq!(plan.props, floor.props);
            let indoor = region(shop.entrance, |p| passable(floor, p));
            assert!(indoor.contains(&shop.receiving));
            assert!(reached.contains(&at(shop.receiving, site.forward, 1)));
            let approach = at(shop.entrance, site.forward, -1);
            assert!(
                reached.contains(&approach) || world.tile(approach).terrain == Terrain::Pavement
            );
            for display in site.displays.iter().filter(|d| d.shop == shop.entrance) {
                assert!(!indoor.contains(&display.point));
                assert!(indoor.contains(&display.approach));
                assert_eq!(
                    floor.cell(display.point),
                    Some(FloorCellKind::Room(RoomKind::Retail))
                );
            }
        }
        for p in site.parking_bays {
            assert!(world.parking_pavement_at(p));
            assert!(
                world
                    .parking_bays_in_chunk(p.chunk())
                    .iter()
                    .any(|bay| bay.site == site.id && bay.center == p)
            );
            assert!(!outdoors.contains(&p));
        }
    }
    assert!(directions.len() >= 2);
    assert!(lobby_offsets.len() >= 2);
}

#[test]
fn highstreet_windows_fit_live_displays_without_moving_archived_stock_or_aisles() {
    use worldgen::region::SettlementKind;
    use worldgen::regional::{
        HIGHSTREET_COMPOUND_REGION_GENERATOR_VERSION as PREVIOUS,
        HIGHSTREET_WINDOW_REGION_GENERATOR_VERSION as CURRENT, ShopDisplayKind,
    };

    let new_kind = |kind| {
        matches!(
            kind,
            ShopDisplayKind::MarketStall | ShopDisplayKind::WritingCabinet
        )
    };
    let mut directions = BTreeSet::new();
    let mut group_sizes = BTreeSet::new();
    let mut glazing_depths = BTreeSet::new();
    let mut omissions = 0;
    for seed in [42, 731, 99173] {
        let archive = RegionalWorld::with_version(seed, PREVIOUS).unwrap();
        let world = RegionalWorld::with_version(seed, CURRENT).unwrap();
        let (previous, current) = archive
            .highstreet_compounds()
            .zip(world.highstreet_compounds())
            .find(|(_, c)| {
                world.atlas().sample(c.id).unwrap().settlement.unwrap().kind
                    == SettlementKind::Metro
            })
            .expect("ordinary metropolitan storefront");
        assert!(previous.shop_windows.is_empty());
        let mut unfitted = current.clone();
        unfitted.displays.retain(|d| !new_kind(d.kind));
        unfitted.shop_windows.clear();
        assert_eq!(*previous, unfitted);
        directions.insert(current.forward);
        for c in world.highstreet_compounds() {
            group_sizes.insert(c.displays.len());
            for window in &c.shop_windows {
                let fixture = c
                    .displays
                    .iter()
                    .find(|d| d.shop == window.shop && new_kind(d.kind))
                    .unwrap();
                let depth = (1..=3)
                    .find(|&n| at(window.wall, window.inward, n) == fixture.point)
                    .unwrap();
                glazing_depths.insert(depth);
            }
        }

        for (shop, expected_kind, expected_role) in [
            (
                current.produce,
                ShopDisplayKind::MarketStall,
                PropRole::Table,
            ),
            (
                current.stationery,
                ShopDisplayKind::WritingCabinet,
                PropRole::Shelf,
            ),
        ] {
            let original = building(&archive, shop.entrance);
            let mut plan = building(&world, shop.entrance);
            let expected = current
                .displays
                .iter()
                .find(|d| d.shop == shop.entrance && d.kind == expected_kind);
            let window = current
                .shop_windows
                .iter()
                .find(|window| window.shop == shop.entrance);
            let (Some(d), Some(window)) = (expected, window) else {
                assert!(seed == 99173 && expected_kind == ShopDisplayKind::WritingCabinet);
                assert!(expected.is_none() && window.is_none());
                assert_eq!(original, plan);
                assert!(
                    current
                        .displays
                        .iter()
                        .any(|display| display.shop == shop.entrance)
                );
                omissions += 1;
                continue;
            };
            assert_ne!(
                (seed, expected_kind),
                (99173, ShopDisplayKind::WritingCabinet)
            );
            assert_eq!(window.inward, current.forward);
            let floor = &mut plan.resolved_storeys.as_mut().unwrap().floors[0];
            assert_eq!(floor.cell(window.wall), Some(FloorCellKind::Wall));
            assert!(floor.cell(at(window.wall, window.inward, -1)).is_none());
            let depth = (1..=3)
                .find(|&n| at(window.wall, window.inward, n) == d.point)
                .expect("display aligned with a forward glazing bay");
            assert!((1..depth).all(|n| passable(floor, at(window.wall, window.inward, n))));
            assert_eq!(
                floor.cell(d.point),
                Some(FloorCellKind::Room(RoomKind::Retail))
            );

            let before = original
                .resolved_storeys
                .as_ref()
                .unwrap()
                .floor(0)
                .unwrap();
            let mut expected_route = region(shop.entrance, |p| passable(before, p));
            let sides = [[0, -1], [1, 0], [0, 1], [-1, 0]];
            for fixture in &before.props {
                let approach = at(fixture.point, sides[usize::from(fixture.facing)], 1);
                assert_ne!(d.point, approach);
            }
            assert!(expected_route.remove(&d.point));
            assert_eq!(
                region(shop.entrance, |p| passable(floor, p)),
                expected_route
            );
            assert!(expected_route.contains(&d.approach));
            assert!(expected_route.contains(&shop.receiving));
            assert!(expected_route.contains(&shop.counter_side));
            assert!(expected_route.contains(&shop.stock_side));
            let cardinal = sides[usize::from(d.facing)];
            assert_eq!(at(d.point, cardinal, 1), d.approach);

            let [dx, dy] = current.forward;
            let depth = floor
                .cells
                .iter()
                .filter(|c| c.kind == FloorCellKind::Room(RoomKind::Retail))
                .map(|c| (c.point.x - shop.entrance.x) * dx + (c.point.y - shop.entrance.y) * dy)
                .max()
                .unwrap();
            let lane = |x, y| at(at(shop.entrance, [dy, -dx], x), [dx, dy], y);
            assert!([-1, 1].into_iter().any(|side| (1..=depth).all(|y| {
                [lane(0, y), lane(side, y)].into_iter().all(|p| {
                    floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Retail))
                        && passable(floor, p)
                })
            })));
            let prop = floor.props.pop().unwrap();
            assert_eq!(
                (prop.point, prop.role, prop.facing),
                (d.point, expected_role, d.facing)
            );
            assert_eq!(plan.props.pop(), Some(prop));
            assert_eq!(original, plan);
        }
    }
    assert_eq!(directions, BTreeSet::from([[0, -1], [0, 1]]));
    assert!(group_sizes.contains(&2) && group_sizes.contains(&4));
    assert!(glazing_depths.contains(&1) && glazing_depths.iter().any(|&depth| depth > 1));
    assert_eq!(omissions, 1);
}
