use super::*;
use crate::{
    Terrain,
    regional::{
        CONSTRUCTION_MATERIALS_REGION_GENERATOR_VERSION, OILSEED_PRESS_REGION_GENERATOR_VERSION,
    },
    storeys::StoreyPosition,
};

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn assert_route(world: &RegionalWorld, route: &[Point]) {
    let grade = |p| world.atlas().sample(p).unwrap().elevation_m;
    assert!(route.windows(2).all(|pair| {
        distance(pair[0], pair[1]) == 1 && grade(pair[0]).abs_diff(grade(pair[1])) <= 1
    }));
}

#[test]
fn construction_pairs_fit_retained_roads_and_signed_working_areas() {
    for seed in [42, 81] {
        let prior = RegionalWorld::with_version(seed, OILSEED_PRESS_REGION_GENERATOR_VERSION)
            .expect("v192 remains supported");
        let world =
            RegionalWorld::with_version(seed, CONSTRUCTION_MATERIALS_REGION_GENERATOR_VERSION)
                .expect("v193 remains supported");
        let fitted_addresses: Vec<_> = world
            .construction_pairs()
            .iter()
            .map(|pair| {
                (
                    pair.reclamation.id,
                    pair.precast.id,
                    pair.haul_route.len() - 1,
                )
            })
            .collect();
        let expected = match seed {
            42 => [
                (Point::new(-15066, -20364), Point::new(-14914, -20362), 178),
                (Point::new(-17879, 15698), Point::new(-18031, 15698), 182),
                (Point::new(-18060, 29301), Point::new(-17908, 29297), 131),
                (Point::new(38319, -13403), Point::new(38315, -13251), 187),
            ],
            81 => [
                (Point::new(2376, -16428), Point::new(2376, -16580), 176),
                (Point::new(12042, 27653), Point::new(12194, 27655), 184),
                (Point::new(34399, 20318), Point::new(34551, 20319), 129),
                (Point::new(-20938, 30668), Point::new(-20786, 30671), 186),
            ],
            _ => unreachable!(),
        };
        assert_eq!(fitted_addresses, expected);
        assert!(prior.construction_pairs().is_empty());
        assert_eq!(world.oilseed_presses(), prior.oilseed_presses());
        assert_eq!(world.grain_elevators(), prior.grain_elevators());
        assert_eq!(world.feed_mills(), prior.feed_mills());
        assert_eq!(world.industrial_sites(), prior.industrial_sites());

        let mut tiers = Vec::new();
        let mut addresses = BTreeSet::new();
        for pair in world.construction_pairs() {
            let source = &pair.reclamation;
            let sink = &pair.precast;
            eprintln!(
                "seed {seed}: {:?} reclamation {:?}, precast {:?}, retained haul {} m",
                source.tier,
                source.id,
                sink.id,
                pair.haul_route.len() - 1,
            );
            tiers.push(source.tier);
            assert_eq!(source.tier, sink.tier);
            assert_eq!(pair.haul_route.first(), Some(&source.exit));
            assert_eq!(pair.haul_route.last(), Some(&sink.entrance));
            assert_route(&world, &pair.haul_route);
            for &p in &pair.haul_route {
                assert!(world.atlas().county_road(p));
                assert!(world.construction_at(p).is_none());
                assert_eq!(world.tile(p), prior.tile(p));
                assert_eq!(world.tile(p).terrain, Terrain::Road);
            }
            assert!(source.building.is_none());
            assert!(source.curing.is_none());
            assert_eq!(source.service_route.first(), Some(&source.output.stand));
            assert_eq!(sink.service_route.last(), Some(&sink.intake.stand));
            let precast = sink.building.as_ref().unwrap();
            let curing = sink.curing.unwrap();
            assert_eq!(precast.door, sink.id);
            assert_eq!(world.building_id_at(curing.stand), Some(sink.id));
            for door in [sink.id, sink.service_door.unwrap()] {
                assert_eq!(
                    world.construction_at(door),
                    Some((pair, sink, ConstructionTile::Door))
                );
            }
            assert!(world.buildings_in_chunk(sink.id.chunk()).contains(precast));

            for yard in [source, sink] {
                assert!(addresses.insert(yard.id));
                assert_eq!(world.construction_pair(yard.id), Some(pair));
                assert!(
                    world
                        .construction_in_chunk(yard.id.chunk())
                        .any(|(p, site)| p == pair && site == yard)
                );
                assert_eq!(yard.truck_route.first(), Some(&yard.entrance));
                assert_eq!(yard.truck_route.last(), Some(&yard.exit));
                assert!(yard.truck_route.contains(&yard.dock));
                assert_eq!(yard.staff_route.last(), yard.operating_route.first());
                let apron = if yard.kind == ConstructionKind::Reclamation {
                    *yard.service_route.last().unwrap()
                } else {
                    yard.service_route[0]
                };
                assert_eq!(distance(apron, yard.dock), 4);
                assert_eq!(
                    world.construction_at(yard.dock),
                    Some((pair, yard, ConstructionTile::Vehicle))
                );
                assert_eq!(
                    world.construction_at(apron),
                    Some((pair, yard, ConstructionTile::Staff))
                );
                assert!(
                    yard.staff_route
                        .iter()
                        .all(|p| !yard.truck_route.contains(p))
                );
                for route in [
                    &yard.truck_route,
                    &yard.staff_route,
                    &yard.operating_route,
                    &yard.service_route,
                ] {
                    assert_route(&world, route);
                }
                let position = |p| StoreyPosition { point: p, level: 0 };
                let reachable = yard.building.as_ref().map(|building| {
                    building
                        .resolved_storeys
                        .as_deref()
                        .unwrap()
                        .reachable_cells(position(yard.id), |_| true)
                });
                for station in [yard.intake, yard.machine, yard.output, yard.auxiliary]
                    .into_iter()
                    .chain(yard.curing)
                {
                    assert!(world.ground_detail_blocks_at(station.point));
                    assert!(!world.ground_detail_blocks_at(station.stand));
                    assert!(yard.operating_route.contains(&station.stand));
                    assert!(
                        reachable
                            .as_ref()
                            .is_none_or(|cells| cells.contains(&position(station.stand)))
                    );
                }

                let [dx, dy] = yard.inward;
                let machine = yard.machine.point;
                for y in -1..=0 {
                    for x in -1..=1 {
                        let p =
                            Point::new(machine.x + dy * x + dx * y, machine.y - dx * x + dy * y);
                        let expected = match yard.kind {
                            ConstructionKind::Reclamation => ConstructionTile::OutdoorFixture,
                            ConstructionKind::Precast => {
                                ConstructionTile::Fixture(RoomKind::Workshop)
                            }
                        };
                        assert_eq!(world.construction_at(p), Some((pair, yard, expected)));
                    }
                }
                let bounds = yard.truck_route.iter().chain(&yard.staff_route);
                let min_x = bounds.clone().map(|p| p.x).min().unwrap() - 3;
                let max_x = bounds.clone().map(|p| p.x).max().unwrap() + 3;
                let min_y = bounds.clone().map(|p| p.y).min().unwrap() - 3;
                let max_y = bounds.map(|p| p.y).max().unwrap() + 3;
                let mut finishes = BTreeMap::<ConstructionFinish, Vec<Point>>::new();
                for y in min_y..=max_y {
                    for x in min_x..=max_x {
                        let p = Point::new(x, y);
                        let Some((_, _, role)) = world
                            .construction_at(p)
                            .filter(|(_, owner, _)| *owner == yard)
                        else {
                            continue;
                        };
                        let finish = yard.finish(p, role);
                        assert_eq!(finish.is_none(), role.is_building());
                        if let Some(finish) = finish {
                            finishes.entry(finish).or_default().push(p);
                        }
                        assert!(!world.atlas().county_road(p));
                        assert!(prior.atlas().is_dry_ground(p));
                        assert!(prior.building_id_at(p).is_none());
                        assert!(prior.oilseed_at(p).is_none());
                        assert!(prior.tile(p).feature.is_none());
                        assert!(matches!(
                            prior.tile(p).terrain,
                            Terrain::Grass | Terrain::Field
                        ));
                    }
                }
                assert_finishes(&world, yard, &finishes);
            }
            let expected = match source.tier {
                ConstructionTier::Compact => (16, 9, 6, 4, 6, 13 * 25, 6),
                ConstructionTier::Standard => (24, 15, 9, 6, 10, 17 * 33, 8),
            };
            assert_eq!(
                (
                    source.intake.capacity,
                    source.output.capacity,
                    source.auxiliary.capacity,
                    sink.auxiliary.capacity,
                    sink.output.capacity,
                    precast.tiles.len(),
                    sink.height
                ),
                expected,
            );
            assert_eq!(source.output.capacity, sink.intake.capacity);
        }
        assert!(tiers.contains(&ConstructionTier::Compact));
        assert!(tiers.contains(&ConstructionTier::Standard));
    }
}

fn assert_finishes(
    world: &RegionalWorld,
    yard: &ConstructionYard,
    finishes: &BTreeMap<ConstructionFinish, Vec<Point>>,
) {
    use ConstructionFinish::*;
    use ConstructionTile::{Ground, OutdoorFixture, Staff, Vehicle};

    let role = |p| world.construction_at(p).unwrap().2;
    let expected_lane = match yard.tier {
        ConstructionTier::Compact => 12,
        ConstructionTier::Standard => 15,
    };
    let [dx, dy] = yard.inward;
    let across = |p: Point| (p.x - yard.id.x) * dy - (p.y - yard.id.y) * dx;
    let inward = |p: Point| (p.x - yard.id.x) * dx + (p.y - yard.id.y) * dy;
    assert!(finishes[&GravelApron].iter().all(|&p| role(p) == Ground));
    assert!(finishes[&TruckPavement].iter().all(|&p| role(p) == Vehicle));
    assert!(
        finishes[&PedestrianConcrete]
            .iter()
            .all(|&p| role(p) == Staff || (role(p) == Ground && yard.operating_route.contains(&p)))
    );
    assert_eq!(yard.finish(yard.dock, Vehicle), Some(TruckPavement));
    for &p in &yard.staff_route {
        if let Some((_, _, Staff)) = world.construction_at(p) {
            assert_eq!(yard.finish(p, Staff), Some(PedestrianConcrete));
        }
    }
    for &p in &yard.operating_route {
        if role(p) == Ground {
            assert!(matches!(
                yard.finish(p, Ground),
                Some(PedestrianConcrete | CrusherPad | ServiceConcrete)
            ));
        }
    }
    for &p in &yard.service_route {
        if matches!(role(p), Staff | Ground) {
            assert_eq!(yard.finish(p, role(p)), Some(ServiceConcrete));
        }
    }

    let drainage = &finishes[&Drainage];
    let verge = &finishes[&Verge];
    assert_eq!(drainage.len(), usize::try_from(expected_lane - 5).unwrap());
    assert!(verge.len() > drainage.len());
    assert!(drainage.iter().all(|&p| inward(p) == inward(drainage[0])));
    assert_route(world, drainage);
    let front = |p: Point| {
        assert_eq!(role(p), Ground);
        assert!(!world.ground_detail_blocks_at(p));
        assert!((-5..=-3).contains(&inward(p)));
        assert!((2..=expected_lane - 4).contains(&across(p).abs()));
        assert!(yard.truck_route.iter().all(|&q| distance(p, q) > 3));
        assert!(yard.staff_route.iter().all(|&q| distance(p, q) > 1));
        assert!(!yard.operating_route.contains(&p) && !yard.service_route.contains(&p));
    };
    drainage.iter().chain(verge).copied().for_each(front);

    if yard.kind == ConstructionKind::Reclamation {
        assert!(
            finishes[&PedestrianConcrete]
                .iter()
                .any(|&p| role(p) == Ground)
        );
        let machine = yard.machine.point;
        let slab = &finishes[&CrusherPad];
        assert!((6..=20).contains(&slab.len()));
        assert_eq!(
            slab.iter().filter(|&&p| role(p) == OutdoorFixture).count(),
            6
        );
        for &p in slab {
            assert!(matches!(role(p), Ground | OutdoorFixture));
            assert!((across(p) - across(machine)).abs() <= 2);
            assert!((-2..=1).contains(&(inward(p) - inward(machine))));
            assert_eq!(
                world.atlas().sample(p).unwrap().elevation_m,
                world.atlas().sample(machine).unwrap().elevation_m,
            );
        }
    } else {
        assert!(!finishes.contains_key(&CrusherPad));
        assert_eq!(
            yard.finish(yard.machine.point, role(yard.machine.point)),
            None
        );
    }
}
