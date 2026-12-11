use std::collections::{BTreeMap, BTreeSet, VecDeque};

use worldgen::{
    BuildingKind, BuildingPlan, Point, RoomKind, Terrain,
    region::SettlementKind,
    regional::{
        RegionalWorld, TractTile, URBAN_DENSITY_REGION_GENERATOR_VERSION,
        URBAN_LINK_REGION_GENERATOR_VERSION, UrbanDistrict,
    },
    storeys::{FloorCellKind, RoomNodeKind, StoreyPosition},
};

#[test]
fn apartments_add_dense_faces_without_moving_old_roads_or_spending_extra_housing() {
    let mut upgraded_tiers = BTreeSet::new();
    let mut high_medium_blocks = 0;
    for seed in [42, 731, 20_261_117, 93, 101] {
        let before =
            RegionalWorld::with_version(seed, URBAN_LINK_REGION_GENERATOR_VERSION).unwrap();
        let after =
            RegionalWorld::with_version(seed, URBAN_DENSITY_REGION_GENERATOR_VERSION).unwrap();
        if seed == 101 {
            assert!(
                after
                    .urban_districts()
                    .iter()
                    .any(|site| site.dense_block().is_some())
            );
        }
        assert_eq!(after.version(), URBAN_DENSITY_REGION_GENERATOR_VERSION);
        assert_eq!(before.atlas().roads(), after.atlas().roads());
        assert_eq!(before.county_connections(), after.county_connections());
        assert_eq!(before.settlement_tracts(), after.settlement_tracts());
        assert_eq!(
            before.urban_districts().len(),
            after.urban_districts().len()
        );
        for stats in after.urban_fit_statistics() {
            let density = stats.density;
            assert!(density.selected <= density.medium_districts);
            assert_eq!(
                density.selected,
                density.activated + density.rejected_geometry + density.rejected_donors
            );
            assert_eq!(
                density.activated,
                after
                    .urban_districts()
                    .iter()
                    .filter(|site| site.tier == stats.tier && site.dense_block().is_some())
                    .count()
            );
        }
        let mut all_donors = BTreeSet::new();
        for (old, new) in before.urban_districts().iter().zip(after.urban_districts()) {
            let existing: Vec<_> = old.dwelling_relocations().collect();
            let current: Vec<_> = new.dwelling_relocations().collect();
            assert!(current.starts_with(&existing));
            assert!(current.iter().all(|entry| all_donors.insert(entry.donor)));
            assert_eq!(
                current.len(),
                new.parcels
                    .iter()
                    .filter_map(|p| p.plan())
                    .map(|p| p.dwellings.len())
                    .sum::<usize>()
            );
            let Some(block) = new.dense_block() else {
                assert_eq!(old, new);
                continue;
            };
            upgraded_tiers.insert(new.tier);
            assert_eq!(
                (old.id, old.road, old.accesses, old.blocks),
                (new.id, new.road, new.accesses, new.blocks)
            );
            assert_eq!(old.converted_crop_m2, new.converted_crop_m2);
            assert_eq!(old.street_centerline(), new.street_centerline());
            assert!(new.parcels.starts_with(&old.parcels));
            assert_eq!(old.block_coverage(1 - block), new.block_coverage(1 - block));
            let prior = old.block_coverage(block).unwrap();
            let area = new.block_coverage(block).unwrap();
            assert_eq!(
                (prior.min, prior.max, prior.face_m2),
                (area.min, area.max, area.face_m2)
            );
            assert!(area.face_m2 >= 6_000);
            assert!(prior.footprint_m2 * 100 < prior.face_m2 * 15);
            assert!((area.face_m2 * 20..=area.face_m2 * 35).contains(&(area.footprint_m2 * 100)));
            high_medium_blocks += usize::from(area.footprint_m2 * 4 >= area.face_m2);
            let mut footprint = 0;
            for y in area.min.y..area.max.y {
                for x in area.min.x..area.max.x {
                    let tile = new.tile(Point::new(x, y));
                    assert!(tile.is_some() && tile != Some(TractTile::Street));
                    footprint += usize::from(matches!(
                        tile,
                        Some(TractTile::Wall | TractTile::Door | TractTile::Room(_))
                    ));
                }
            }
            assert_eq!(area.footprint_m2, footprint);
            check_public_walk(new);
            let added = &new.parcels[old.parcels.len()..];
            assert_eq!(added.len(), 2);
            let newly_occupied: BTreeSet<_> = added
                .iter()
                .flat_map(|parcel| {
                    let plan = parcel.plan().unwrap();
                    assert_eq!(plan.kind, BuildingKind::Apartment);
                    assert_eq!(parcel.compact_family(), None);
                    assert!(old.parcels.iter().any(|p| {
                        let [dx, dy] = parcel.forward;
                        p.forward == [-dx, -dy]
                            && (area.min.x..area.max.x).contains(&p.id.x)
                            && (area.min.y..area.max.y).contains(&p.id.y)
                    }));
                    check_apartment(&after, &plan);
                    plan.dwellings
                        .into_iter()
                        .map(move |unit| (parcel.id, unit.entrance))
                })
                .collect();
            let returned: BTreeSet<_> = current[existing.len()..]
                .iter()
                .map(|entry| (entry.building, entry.entrance))
                .collect();
            assert_eq!(newly_occupied, returned);
            for entry in &current[existing.len()..] {
                let old_plan = before
                    .buildings_in_chunk(entry.donor.chunk())
                    .into_iter()
                    .find(|building| building.id == entry.donor)
                    .unwrap();
                assert_eq!(
                    (old_plan.kind, old_plan.dwellings.len()),
                    (BuildingKind::House, 1)
                );
                assert_eq!(
                    old_plan.tiles.into_iter().collect::<BTreeSet<_>>(),
                    entry.donor_tiles().collect()
                );
                for point in entry.donor_tiles() {
                    assert_eq!(after.urban_donor_at(point), Some(entry.donor));
                    assert_eq!(after.building_id_at(point), None);
                    assert_eq!(after.tile(point).terrain, Terrain::Grass);
                }
            }
        }
    }
    assert_eq!(
        upgraded_tiers,
        BTreeSet::from([SettlementKind::Metro, SettlementKind::Regional])
    );
    assert!(high_medium_blocks >= 2);
}

fn check_public_walk(site: &UrbanDistrict) {
    let route: Vec<_> = site.dense_walk().collect();
    assert!(route.len() > 80);
    assert_eq!(site.tile(route[0]), Some(TractTile::Sidewalk));
    assert_eq!(site.tile(*route.last().unwrap()), Some(TractTile::Sidewalk));
    assert!(
        route
            .windows(2)
            .all(|pair| adjacent(pair[0]).contains(&pair[1]))
    );
    assert!(
        route
            .iter()
            .all(|&p| matches!(site.tile(p), Some(TractTile::Path | TractTile::Sidewalk)))
    );
    let mut available = BTreeSet::from([site.id]);
    let mut queue = VecDeque::from([site.id]);
    while let Some(p) = queue.pop_front() {
        for next in adjacent(p) {
            if matches!(
                site.tile(next),
                Some(TractTile::Street | TractTile::Sidewalk | TractTile::Path)
            ) && available.insert(next)
            {
                queue.push_back(next);
            }
        }
    }
    for parcel in &site.parcels {
        assert!(available.contains(&parcel.approach));
    }
}

fn check_apartment(world: &RegionalWorld, plan: &BuildingPlan) {
    let site = world.urban_district_at(plan.id).unwrap();
    let mut chunks = BTreeMap::new();
    for &point in &plan.tiles {
        let (chunk, plans) = chunks.entry(point.chunk()).or_insert_with(|| {
            assert!(
                world
                    .urban_districts_in_chunk(point.chunk())
                    .contains(&site)
            );
            (
                world.chunk(point.chunk()),
                world.buildings_in_chunk(point.chunk()),
            )
        });
        assert_eq!(chunk.tile(point), Some(world.tile(point)));
        assert_eq!(world.building_id_at(point), Some(plan.id));
        assert!(plans.contains(plan));
    }
    let storeys = plan.resolved_storeys.as_ref().unwrap();
    assert_eq!(storeys.stairs.len() + 1, plan.storeys as usize);
    let topology = storeys.room_topology();
    let mut rooms_by_level = BTreeMap::<_, Vec<_>>::new();
    for node in topology.nodes() {
        let RoomNodeKind::Room(kind) = node.kind else {
            continue;
        };
        rooms_by_level
            .entry(node.anchor.level)
            .or_default()
            .push(node.cells.clone());
        if matches!(kind, RoomKind::Rest | RoomKind::Living) {
            let axis = |coord: fn(Point) -> i32| {
                node.cells.iter().copied().map(coord).max().unwrap()
                    - node.cells.iter().copied().map(coord).min().unwrap()
                    + 1
            };
            let (width, depth) = (axis(|p| p.x), axis(|p| p.y));
            assert!(width.max(depth) <= width.min(depth) * 3);
        }
    }
    assert_ne!(rooms_by_level[&0], rooms_by_level[&1]);
    let exterior = StoreyPosition {
        point: plan.id,
        level: 0,
    };
    let doors: BTreeSet<_> = plan.dwellings.iter().map(|unit| unit.entrance).collect();
    assert_eq!(doors.len(), plan.dwellings.len());
    let reached = storeys.reachable_cells(exterior, |at| !doors.contains(&at));
    for unit in &plan.dwellings {
        let floor = storeys.floor(unit.entrance.level).unwrap();
        assert_eq!(floor.cell(unit.entrance.point), Some(FloorCellKind::Door));
        assert!(adjacent(unit.entrance.point).into_iter().any(|point| {
            reached.contains(&StoreyPosition {
                point,
                level: unit.entrance.level,
            })
        }));
        assert!(!reached.contains(&unit.entrance));
        let one_open =
            storeys.reachable_cells(exterior, |at| at == unit.entrance || !doors.contains(&at));
        assert!(one_open.contains(&unit.entrance));
        let switched =
            storeys.reachable_cells(exterior, |at| at == exterior || at == unit.entrance);
        assert!(unit.cells.iter().all(|&point| {
            !matches!(
                floor.cell(point),
                Some(FloorCellKind::Room(RoomKind::Rest | RoomKind::Bath))
            ) || !switched.contains(&StoreyPosition {
                point,
                level: unit.entrance.level,
            })
        }));
        let props: BTreeSet<_> = floor
            .props
            .iter()
            .filter(|prop| unit.cells.binary_search(&prop.point).is_ok())
            .map(|prop| prop.point)
            .collect();
        for &point in &unit.cells {
            let has_access = |point| {
                one_open.contains(&StoreyPosition {
                    point,
                    level: unit.entrance.level,
                })
            };
            assert_eq!(has_access(point), !props.contains(&point));
            if props.contains(&point) {
                assert!(adjacent(point).into_iter().any(has_access));
            }
        }
        for kind in [
            RoomKind::Living,
            RoomKind::Bath,
            RoomKind::Kitchen,
            RoomKind::Rest,
        ] {
            assert!(unit.cells.iter().copied().any(|point| {
                one_open.contains(&StoreyPosition {
                    point,
                    level: unit.entrance.level,
                }) && floor.cell(point) == Some(FloorCellKind::Room(kind))
            }));
        }
        for other in plan
            .dwellings
            .iter()
            .filter(|other| other.entrance != unit.entrance)
        {
            assert!(other.cells.iter().all(|&point| {
                !one_open.contains(&StoreyPosition {
                    point,
                    level: other.entrance.level,
                })
            }));
        }
    }
}

fn adjacent(point: Point) -> [Point; 4] {
    [(-1, 0), (1, 0), (0, -1), (0, 1)].map(|(dx, dy)| Point::new(point.x + dx, point.y + dy))
}
