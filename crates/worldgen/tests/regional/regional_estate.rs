use std::collections::{BTreeSet, VecDeque};

use worldgen::{
    Feature, Point, RoomKind, Terrain,
    regional::{
        ESTATE_REGION_GENERATOR_VERSION, EmploymentEstate, EstateBand, EstateBuildingKind,
        EstateRejection, EstateRoadSource, EstateTile, RegionalWorld,
        SHOP_ACCESS_REGION_GENERATOR_VERSION,
    },
    storeys::{FloorCellKind, RoomNodeKind, StoreyPosition},
};

#[test]
fn estates_fit_existing_junctions_and_project_their_access_and_buildings() {
    let mut small_sheds = 0;
    let mut full_workshops = 0;
    let mut mezzanines = 0;
    let mut warehouses = 0;
    let mut headings = BTreeSet::new();
    for seed in [42, 731, 20_261_117] {
        let world = RegionalWorld::with_version(seed, ESTATE_REGION_GENERATOR_VERSION).unwrap();
        assert_eq!(world.version(), ESTATE_REGION_GENERATOR_VERSION);
        let stats = world.estate_fit_statistics();
        assert_eq!(
            stats.iter().map(|stat| stat.band).collect::<Vec<_>>(),
            EstateBand::ALL
        );
        assert!(stats.iter().all(|stat| {
            stat.fitted <= stat.evaluated
                && stat.disjoint <= stat.fitted
                && stat.activated <= stat.disjoint
                && stat.evaluated <= stat.candidates
                && stat.evaluated
                    == stat.fitted
                        + EstateRejection::ALL
                            .into_iter()
                            .map(|reason| stat.rejected(reason))
                            .sum::<usize>()
        }));
        let shelves = world.estate_candidate_screen();
        assert_eq!(shelves.len(), 2);
        assert!(shelves.iter().all(|screen| screen.junctions
            == screen.inside_settlement + screen.outside_bands + screen.candidates));
        assert_eq!(shelves[1].source, EstateRoadSource::StitchedJunction);
        assert!(shelves[1].junctions > 0);
        assert_eq!(shelves[1].candidates, 0);
        assert_eq!(
            shelves[0].candidates,
            stats.iter().map(|stat| stat.candidates).sum::<usize>()
        );
        assert_eq!(
            world.employment_estates().len(),
            stats.iter().map(|stat| stat.activated).sum::<usize>()
        );
        println!(
            "seed {seed}: {} active, screen {shelves:?}, audit {stats:?}",
            world.employment_estates().len()
        );
        assert!(world.employment_estates().len() >= 6);
        assert!(stats.iter().all(|band| band.activated != 0));

        let mut witness = BTreeSet::new();
        let mut ids = BTreeSet::new();
        for &estate in world.employment_estates() {
            warehouses += 1;
            mezzanines += usize::from(estate.buildings[0].has_mezzanine());
            headings.insert(estate.forward);
            assert!(ids.insert(estate.id));
            let gap = world
                .atlas()
                .settlements()
                .iter()
                .map(|settlement| {
                    let squared = i64::from(estate.junction.x - settlement.center.x).pow(2)
                        + i64::from(estate.junction.y - settlement.center.y).pow(2);
                    (squared.isqrt() as i32 - settlement.radius, settlement.id)
                })
                .min()
                .unwrap();
            let [min, max] = estate.band.limits_metres();
            assert!((min..max).contains(&(gap.0 as u32)));
            assert_eq!(estate.settlement, gap.1);
            let (sheds, shops) = access(&world, estate);
            small_sheds += sheds;
            full_workshops += shops;
            if witness.insert(estate.band) {
                projection(&world, estate);
            }
        }
    }
    assert!(small_sheds > 0 && full_workshops > 0);
    assert!((40..=80).contains(&(100 * mezzanines / warehouses)));
    assert_eq!(headings.len(), 4);
}

#[test]
fn estate_overlay_is_versioned_without_moving_established_sites() {
    let old = RegionalWorld::with_version(731, SHOP_ACCESS_REGION_GENERATOR_VERSION).unwrap();
    let new = RegionalWorld::with_version(731, ESTATE_REGION_GENERATOR_VERSION).unwrap();
    assert!(old.employment_estates().is_empty());
    assert!(old.estate_fit_statistics().is_empty());
    assert_eq!(old.atlas().roads(), new.atlas().roads());
    assert_eq!(old.county_connections(), new.county_connections());
    assert_eq!(old.farmsteads(), new.farmsteads());
    assert_eq!(old.industrial_sites(), new.industrial_sites());
    assert_eq!(old.civic_sites(), new.civic_sites());
    assert_eq!(old.fringe_sites(), new.fringe_sites());
    for band in EstateBand::ALL {
        let site = new
            .employment_estates()
            .iter()
            .find(|site| site.band == band)
            .unwrap();
        assert_eq!(old.tile(site.junction), new.tile(site.junction));
        assert_eq!(old.tile(site.access), new.tile(site.access));
        let mut crops = 0;
        let mut min = u16::MAX;
        let mut max = 0;
        let mut owned = 0;
        for (point, _) in site.tiles() {
            let old_tile = old.tile(point);
            assert!(matches!(old_tile.terrain, Terrain::Grass | Terrain::Field));
            assert_eq!(old_tile.feature, None);
            assert_eq!(old.building_id_at(point), None);
            assert!(old.atlas().is_dry_ground(point));
            let sample = old.atlas().sample(point).unwrap();
            assert_eq!(sample.settlement, None);
            crops += usize::from(old_tile.terrain == Terrain::Field);
            owned += 1;
            min = min.min(sample.elevation_m);
            max = max.max(sample.elevation_m);
        }
        assert!(crops * 100 <= owned * 15);
        assert!(max - min <= 5);
    }
}

fn adjacent(point: Point) -> [Point; 4] {
    [(-1, 0), (1, 0), (0, -1), (0, 1)].map(|(dx, dy)| Point::new(point.x + dx, point.y + dy))
}

fn access(world: &RegionalWorld, estate: EmploymentEstate) -> (usize, usize) {
    let [dx, dy] = estate.forward;
    assert_eq!(world.tile(estate.junction).terrain, Terrain::Road);
    assert_eq!(world.tile(estate.access).terrain, Terrain::Road);
    let public_route = estate.road_approach();
    assert_eq!(public_route.first(), Some(&estate.junction));
    assert_eq!(public_route.last(), Some(&estate.access));
    assert!((90..=220).contains(&public_route.len()));
    assert!(
        public_route
            .windows(2)
            .all(|pair| adjacent(pair[0]).contains(&pair[1]))
    );
    assert!(public_route.into_iter().all(|point| {
        world.tile(point).terrain == Terrain::Road && world.employment_estate_at(point).is_none()
    }));
    assert_eq!(estate.tile(estate.access), None);
    let drive = Point::new(estate.access.x + dx, estate.access.y + dy);
    assert_eq!(estate.tile(drive), Some(EstateTile::Drive));
    assert_eq!(estate.tile(estate.apron), Some(EstateTile::Yard));
    assert_eq!(estate.tile(estate.parking), Some(EstateTile::Parking));

    let mut seen = BTreeSet::from([drive]);
    let mut queue = VecDeque::from([drive]);
    while let Some(point) = queue.pop_front() {
        for next in adjacent(point) {
            if matches!(
                estate.tile(next),
                Some(EstateTile::Drive | EstateTile::Yard | EstateTile::Parking | EstateTile::Walk)
            ) && seen.insert(next)
            {
                queue.push_back(next);
            }
        }
    }
    assert!(seen.contains(&estate.apron) && seen.contains(&estate.parking));
    let mut small = 0;
    let mut full = 0;
    for building in estate.buildings {
        let plan = building.plan();
        assert!(plan.dwellings.is_empty());
        let structure = plan.resolved_storeys.as_ref().unwrap();
        let floor = structure.floor(0).unwrap();
        for door in std::iter::once(building.id).chain(building.loading_door) {
            let outside = Point::new(door.x - dx, door.y - dy);
            assert!(
                seen.contains(&outside),
                "{estate:?}, door {door:?} has no paved access at {outside:?}"
            );
            assert_eq!(floor.cell(door), Some(FloorCellKind::Door));
        }
        let at = |point| StoreyPosition { point, level: 0 };
        let open = structure.reachable_cells(at(building.id), |_| true);
        for storey in &structure.floors {
            for cell in &storey.cells {
                let can_walk = cell.kind.walkable()
                    && !storey.props.iter().any(|prop| prop.point == cell.point);
                assert_eq!(
                    open.contains(&StoreyPosition {
                        point: cell.point,
                        level: storey.level
                    }),
                    can_walk,
                    "obstructed floor at {cell:?} in {building:?}"
                );
            }
        }
        if building.has_mezzanine() {
            let upper = structure.floor(1).unwrap();
            let [stair] = structure.stairs.as_slice() else {
                panic!("warehouse mezzanine needs one flight");
            };
            assert_eq!(upper.level, 1);
            assert!(upper.cells.len() < floor.cells.len());
            assert!(
                upper
                    .cells
                    .iter()
                    .all(|cell| floor.cell(cell.point).is_some())
            );
            assert!(stair.treads.into_iter().all(|point| {
                upper.cell(point) == Some(FloorCellKind::Opening)
                    && floor.cell(point) == Some(FloorCellKind::Room(RoomKind::Workshop))
            }));
            assert_eq!(structure.stair_at(stair.lower, true), Some(stair.upper));
            assert_eq!(structure.stair_at(stair.upper, false), Some(stair.lower));
            for role in [RoomKind::Staff, RoomKind::Storage, RoomKind::Service] {
                assert!(
                    upper
                        .cells
                        .iter()
                        .any(|cell| cell.kind == FloorCellKind::Room(role))
                );
            }
        } else {
            assert!(structure.stairs.is_empty());
        }
        if let Some(stock) = building.stockroom_door {
            assert_eq!(floor.cell(stock), Some(FloorCellKind::Door));
            let sealed = structure.reachable_cells(at(building.id), |door| door.point != stock);
            assert!(sealed.iter().all(|at| at.level != 0
                || floor.cell(at.point) != Some(FloorCellKind::Room(RoomKind::Storage))));
        }
        if building.kind == EstateBuildingKind::Workshop {
            if building.stockroom_door.is_none() {
                small += 1;
                assert!(plan.tiles.len() <= 80);
                let topology = structure.room_topology();
                assert_eq!(
                    topology
                        .nodes()
                        .iter()
                        .filter(|node| matches!(node.kind, RoomNodeKind::Room(_)))
                        .count(),
                    1
                );
            } else {
                full += 1;
                assert!(plan.tiles.len() > 80);
            }
        }
    }
    (small, full)
}

fn projection(world: &RegionalWorld, estate: EmploymentEstate) {
    let chunks: BTreeSet<_> = estate.tiles().map(|(point, _)| point.chunk()).collect();
    assert!(chunks.len() > 4);
    for coord in chunks {
        let chunk = world.chunk(coord);
        let plans = world.buildings_in_chunk(coord);
        assert!(world.employment_estates_in_chunk(coord).contains(&estate));
        for (point, role) in estate.tiles().filter(|(point, _)| point.chunk() == coord) {
            assert_eq!(world.employment_estate_at(point), Some(estate));
            assert_eq!(world.employment_estate_tile_at(point), Some(role));
            assert_eq!(world.tile(point), chunk.tile(point).unwrap());
            let expected_feature = match role {
                EstateTile::Wall | EstateTile::Planting => Some(Feature::Wall),
                EstateTile::Door => Some(Feature::Door),
                _ => None,
            };
            assert_eq!(world.tile(point).feature, expected_feature);
            let building = estate.building_at(point);
            assert_eq!(
                world.building_id_at(point),
                building.map(|building| building.id)
            );
            if let Some(building) = building {
                assert!(
                    plans
                        .iter()
                        .any(|plan| plan.id == building.id && plan.tiles.contains(&point))
                );
            }
        }
        for plan in &plans {
            if estate
                .buildings
                .iter()
                .any(|building| building.id == plan.id)
            {
                for prop in &plan.props {
                    assert!(world.ground_detail_blocks_at(prop.point));
                }
            }
        }
    }
}
