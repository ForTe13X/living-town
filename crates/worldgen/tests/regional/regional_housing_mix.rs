use std::collections::{BTreeMap, BTreeSet};

use worldgen::{
    BuildingKind, BuildingPlan, Feature, Point, RoomKind, Terrain,
    region::SettlementKind,
    regional::{
        HOUSING_MIX_REGION_GENERATOR_VERSION, HousingMixKind, HousingMixPair, RegionalWorld,
        URBAN_DENSITY_REGION_GENERATOR_VERSION,
    },
    storeys::{FloorCellKind, StoreyPosition},
};

#[test]
fn belt_pairs_change_structure_size_while_conserving_the_block_budget() {
    for (seed, tier) in [(42, SettlementKind::Metro), (101, SettlementKind::Regional)] {
        let before =
            RegionalWorld::with_version(seed, URBAN_DENSITY_REGION_GENERATOR_VERSION).unwrap();
        let after =
            RegionalWorld::with_version(seed, HOUSING_MIX_REGION_GENERATOR_VERSION).unwrap();
        assert_eq!(after.version(), HOUSING_MIX_REGION_GENERATOR_VERSION);
        assert_eq!(before.spawn(), after.spawn());
        assert_eq!(before.first_outpost(), after.first_outpost());
        assert_eq!(before.relay(), after.relay());
        assert_eq!(before.atlas().settlements(), after.atlas().settlements());
        assert_eq!(before.atlas().roads(), after.atlas().roads());
        assert_eq!(before.county_connections(), after.county_connections());
        assert_eq!(before.settlement_tracts(), after.settlement_tracts());
        assert_eq!(before.urban_districts(), after.urban_districts());
        assert_eq!(before.fringe_sites(), after.fringe_sites());
        assert_eq!(before.employment_estates(), after.employment_estates());

        for kind in [HousingMixKind::Duplex, HousingMixKind::Single] {
            let pair = witness(&after, tier, kind).expect("an eligible occupied belt block");
            check_pair(&before, &after, pair);
        }
    }
}

fn witness(
    world: &RegionalWorld,
    tier: SettlementKind,
    kind: HousingMixKind,
) -> Option<HousingMixPair> {
    for anchor in world
        .atlas()
        .settlements()
        .iter()
        .filter(|anchor| anchor.kind == tier)
        .take(3)
    {
        for [dx, dy] in [[-1, 0], [0, -1], [1, 0], [0, 1]] {
            let x = anchor.center.x + dx * anchor.radius * 55 / 100;
            let y = anchor.center.y + dy * anchor.radius * 55 / 100;
            for py in (y - 500..y + 500).step_by(48) {
                for px in (x - 500..x + 500).step_by(48) {
                    if let Some(pair) = world.housing_mix_at(Point::new(px, py))
                        && pair.settlement == anchor.id
                        && pair.buildings[0].kind == kind
                    {
                        return Some(pair);
                    }
                }
            }
        }
    }
    None
}

fn check_pair(before: &RegionalWorld, after: &RegionalWorld, pair: HousingMixPair) {
    let previous = block_plans(before, pair);
    let current = block_plans(after, pair);
    assert!(previous.keys().eq(current.keys()));
    assert_eq!(
        previous
            .values()
            .map(|plan| plan.dwellings.len())
            .sum::<usize>(),
        current
            .values()
            .map(|plan| plan.dwellings.len())
            .sum::<usize>(),
    );
    assert_eq!(pair.buildings[1].kind, HousingMixKind::LargeApartment);
    assert_eq!(
        pair.buildings
            .iter()
            .map(|building| building.before_units)
            .sum::<u8>(),
        pair.buildings
            .iter()
            .map(|building| building.units)
            .sum::<u8>(),
    );
    for (id, plan) in &current {
        if pair.buildings.iter().all(|b| b.door != *id) {
            assert_eq!(*plan, previous[id]);
        }
    }
    for building in pair.buildings {
        assert_eq!(before.housing_mix_at(building.door), None);
        assert_eq!(after.housing_mix_at(building.door), Some(pair));
        assert_eq!(after.housing_mix_building_at(building.door), Some(building));
        assert_eq!(
            previous[&building.door].dwellings.len(),
            building.before_units as usize
        );
        let plan = &current[&building.door];
        assert_eq!(plan.dwellings.len(), building.units as usize);
        assert_eq!(plan.tiles, previous[&building.door].tiles);
        assert_eq!(plan.door, previous[&building.door].door);
        match building.kind {
            HousingMixKind::Single => {
                assert_eq!((plan.kind, plan.storeys), (BuildingKind::House, 1))
            }
            HousingMixKind::Duplex => {
                assert_eq!((plan.kind, plan.storeys), (BuildingKind::Apartment, 2))
            }
            HousingMixKind::LargeApartment => {
                assert_eq!(plan.kind, BuildingKind::Apartment);
                assert_eq!(plan.storeys, building.units.div_ceil(2));
            }
        }
        let outward = building.approach.y - building.door.y;
        assert_eq!(outward.abs(), 1);
        assert_eq!(building.sidewalk.x, building.door.x);
        let distance = (building.sidewalk.y - building.door.y) * outward;
        assert!((1..=8).contains(&distance));
        for step in 1..=distance {
            let point = Point::new(building.door.x, building.door.y + step * outward);
            let old = before.tile(point);
            assert!(old.walkable());
            assert_eq!(old, after.tile(point));
        }
        assert_eq!(after.tile(building.sidewalk).terrain, Terrain::Pavement);
        check_rooms(after, plan);
    }
    check_public_street(before, after, pair);
}

fn block_plans(world: &RegionalWorld, pair: HousingMixPair) -> BTreeMap<Point, BuildingPlan> {
    let lo = pair.min.chunk();
    let hi = Point::new(pair.max.x - 1, pair.max.y - 1).chunk();
    let mut plans = BTreeMap::new();
    for y in lo.y..=hi.y {
        for x in lo.x..=hi.x {
            for plan in world.buildings_in_chunk(worldgen::ChunkCoord { x, y }) {
                if (pair.min.x..pair.max.x).contains(&plan.id.x)
                    && (pair.min.y..pair.max.y).contains(&plan.id.y)
                    && world
                        .atlas()
                        .sample(plan.id)
                        .and_then(|sample| sample.settlement)
                        .is_some_and(|anchor| anchor.id == pair.settlement)
                {
                    plans.insert(plan.id, plan);
                }
            }
        }
    }
    plans
}

fn check_rooms(world: &RegionalWorld, plan: &BuildingPlan) {
    let floors = plan.resolved_storeys.as_ref().unwrap();
    assert_eq!(floors.stairs.len() + 1, plan.storeys as usize);
    let grade = floors.floor(0).unwrap();
    let mut chunks = BTreeMap::new();
    let grade_fixtures: BTreeSet<_> = grade.props.iter().map(|p| p.point).collect();
    for cell in &grade.cells {
        let (chunk, plans) = chunks.entry(cell.point.chunk()).or_insert_with(|| {
            (
                world.chunk(cell.point.chunk()),
                world.buildings_in_chunk(cell.point.chunk()),
            )
        });
        let tile = world.tile(cell.point);
        assert_eq!(chunk.tile(cell.point), Some(tile));
        assert_eq!(world.building_id_at(cell.point), Some(plan.id));
        assert!(plans.contains(plan));
        assert_eq!(tile.terrain, Terrain::Floor);
        assert_eq!(
            tile.feature,
            match cell.kind {
                FloorCellKind::Wall => Some(Feature::Wall),
                FloorCellKind::Door => Some(Feature::Door),
                _ => None,
            }
        );
        assert_eq!(
            world.ground_detail_blocks_at(cell.point),
            grade_fixtures.contains(&cell.point)
        );
    }

    let main = StoreyPosition {
        point: plan.door,
        level: 0,
    };
    let entrances: BTreeSet<_> = plan.dwellings.iter().map(|d| d.entrance).collect();
    assert_eq!(entrances.len(), plan.dwellings.len());
    let lobby = floors.reachable_cells(main, |p| !entrances.contains(&p));
    for home in &plan.dwellings {
        let level = home.entrance.level;
        let floor = floors.floor(level).unwrap();
        assert_eq!(floor.cell(home.entrance.point), Some(FloorCellKind::Door));
        assert!(!lobby.contains(&home.entrance));
        assert!(
            neighbors(home.entrance.point)
                .into_iter()
                .any(|point| lobby.contains(&StoreyPosition { point, level }))
        );
        let open = floors.reachable_cells(main, |p| p == home.entrance || !entrances.contains(&p));
        let closed = floors.reachable_cells(main, |p| p == main || p == home.entrance);
        let fixtures: BTreeSet<_> = floor
            .props
            .iter()
            .filter(|prop| home.cells.binary_search(&prop.point).is_ok())
            .map(|prop| prop.point)
            .collect();
        assert!(fixtures.len() >= 8);
        assert!(open.contains(&home.entrance));
        for kind in [
            RoomKind::Living,
            RoomKind::Kitchen,
            RoomKind::Rest,
            RoomKind::Bath,
        ] {
            assert!(
                home.cells.iter().any(|&point| {
                    floor.cell(point) == Some(FloorCellKind::Room(kind))
                        && open.contains(&StoreyPosition { point, level })
                }),
                "seed {}, building {:?}, private entrance {:?}, missing {kind:?}",
                world.seed(),
                plan.id,
                home.entrance
            );
        }
        for &point in &home.cells {
            let at = StoreyPosition { point, level };
            if matches!(
                floor.cell(point),
                Some(FloorCellKind::Room(RoomKind::Rest | RoomKind::Bath))
            ) {
                assert!(!closed.contains(&at));
            }
            assert_eq!(open.contains(&at), !fixtures.contains(&point));
            if fixtures.contains(&point) {
                assert!(
                    neighbors(point)
                        .into_iter()
                        .any(|point| open.contains(&StoreyPosition { point, level }))
                );
            }
        }
        assert!(
            plan.dwellings
                .iter()
                .filter(|other| other.entrance != home.entrance)
                .all(|other| {
                    other.cells.iter().all(|&point| {
                        !open.contains(&StoreyPosition {
                            point,
                            level: other.entrance.level,
                        })
                    })
                })
        );
    }
}

fn check_public_street(before: &RegionalWorld, after: &RegionalWorld, pair: HousingMixPair) {
    let [from, to] = pair.buildings.map(|b| b.sidewalk);
    let route = pair.street_route();
    assert_eq!(route.first(), Some(&from));
    assert_eq!(route.last(), Some(&to));
    assert!(
        route
            .windows(2)
            .all(|edge| neighbors(edge[0]).contains(&edge[1]))
    );
    for point in route {
        let original = before.tile(point);
        assert!(original.walkable());
        assert!(matches!(
            original.terrain,
            Terrain::Road | Terrain::Pavement | Terrain::Bridge
        ));
        assert_eq!(original, after.tile(point));
    }
}

fn neighbors(point: Point) -> [Point; 4] {
    [(-1, 0), (1, 0), (0, -1), (0, 1)].map(|(x, y)| Point::new(point.x + x, point.y + y))
}
