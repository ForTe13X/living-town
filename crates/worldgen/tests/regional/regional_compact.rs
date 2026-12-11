use std::collections::{BTreeMap, BTreeSet};

use worldgen::{
    BuildingKind, Feature, Point, PropRole, RoomKind, Terrain,
    regional::{
        COMPACT_REGION_GENERATOR_VERSION, CompactHouseFamily, FRINGE_REGION_GENERATOR_VERSION,
        FringeSite, FringeTile, RegionalWorld,
    },
    storeys::{FloorCellKind, RoomConnectionKind, RoomNodeKind, StoreyPosition, plan_building},
};

#[test]
fn compact_programs_keep_the_v17_addresses_parcels_and_allocations() {
    let old = RegionalWorld::with_version(731, FRINGE_REGION_GENERATOR_VERSION).unwrap();
    let new = RegionalWorld::new(731).unwrap();
    let replay = RegionalWorld::with_version(731, COMPACT_REGION_GENERATOR_VERSION).unwrap();
    assert_eq!(old.fringe_sites().len(), replay.fringe_sites().len());
    assert!(new.fringe_sites().len() >= 300);
    assert_eq!(old.atlas().roads(), replay.atlas().roads());
    assert_eq!(old.county_connections(), replay.county_connections());

    let mut witness = BTreeMap::new();
    let mut footprints = (Vec::new(), Vec::new());
    for (&before, &after) in old.fringe_sites().iter().zip(replay.fringe_sites()) {
        assert_eq!(before.id, after.id);
        assert_eq!(before.access, after.access);
        assert_eq!(before.donor, after.donor);
        assert_eq!(before.settlement, after.settlement);
        assert_eq!(before.cluster, after.cluster);
        assert_eq!(before.road, after.road);
        assert_eq!(before.mailbox, after.mailbox);
        assert_eq!(before.forward, after.forward);
        assert_eq!((before.min, before.max), (after.min, after.max));
        assert_eq!(before.donor_bounds(), after.donor_bounds());
        assert_eq!(before.compact_family(), None);
        assert_eq!(before.kitchen_yard_door(), None);
        assert_eq!(before.kitchen_yard_approach(), None);
        let old_plan = before.plan();
        let new_plan = after.plan();
        assert_eq!(old_plan.storeys, 2);
        assert_eq!(old_plan.dwellings.len(), 1);
        assert_eq!(new_plan.dwellings.len(), 1);
        assert_eq!(new_plan.kind, BuildingKind::House);
        assert_eq!(new_plan.id, after.id);
        assert_eq!(new_plan.door, after.id);
        assert_eq!(
            new_plan.dwellings[0].entrance,
            old_plan.dwellings[0].entrance
        );
        footprints.0.push(old_plan.tiles.len());
        footprints.1.push(new_plan.tiles.len());
        assert!(
            new_plan
                .tiles
                .iter()
                .all(|&point| before.tile(point).is_some())
        );
        assert_eq!(old.fringe_donor_at(after.donor), Some(after.donor));
        assert_eq!(replay.fringe_donor_at(after.donor), Some(after.donor));
        assert_eq!(old.building_id_at(after.donor), None);
        assert_eq!(replay.building_id_at(after.donor), None);
        assert_eq!(old.tile(after.access), replay.tile(after.access));
        assert_eq!(replay.tile(after.access).terrain, Terrain::Road);

        witness
            .entry((
                after.compact_family().unwrap(),
                after.forward,
                after.kitchen_yard_door().is_some(),
            ))
            .or_insert(after);
    }
    let old_median = median(footprints.0.into_iter());
    let new_median = median(footprints.1.into_iter());
    assert!(new_median * 4 < old_median * 3);
    assert_eq!(witness.len(), 24);
    for site in witness.into_values() {
        check_world_projection(&replay, site);
    }
    for &site in new.fringe_sites().iter().take(24) {
        check_world_projection(&new, site);
    }
}

fn check_world_projection(world: &RegionalWorld, site: FringeSite) {
    let plan = world.fringe_house_plan(site.id).unwrap();
    let structure = plan_building(&plan);
    let grade = structure.floor(0).unwrap();
    let chunks: BTreeSet<_> = site.tiles().map(|(point, _)| point.chunk()).collect();
    for coord in chunks {
        assert!(world.fringe_sites_in_chunk(coord).contains(&site));
        assert_eq!(
            world.buildings_in_chunk(coord).contains(&plan),
            plan.tiles.iter().any(|point| point.chunk() == coord),
        );
        let chunk = world.chunk(coord);
        for (point, role) in site.tiles().filter(|(point, _)| point.chunk() == coord) {
            assert_eq!(chunk.tile(point), Some(world.tile(point)));
            assert_eq!(world.fringe_tile_at(point), Some(role));
            assert_eq!(
                world.building_id_at(point),
                role.is_building().then_some(site.id)
            );
            let cell = grade.cell(point);
            match role {
                FringeTile::Wall => {
                    assert_eq!(cell, Some(FloorCellKind::Wall));
                    assert_eq!(world.tile(point).feature, Some(Feature::Wall));
                }
                FringeTile::Door => {
                    assert_eq!(cell, Some(FloorCellKind::Door));
                    assert_eq!(world.tile(point).feature, Some(Feature::Door));
                }
                FringeTile::Floor => assert!(matches!(cell, Some(FloorCellKind::Room(_)))),
                _ => assert_eq!(cell, None),
            }
        }
    }
}

#[test]
fn every_compact_home_has_traversable_rooms_privacy_and_the_right_stairs() {
    let mut stats = BTreeMap::<CompactHouseFamily, Vec<(usize, usize)>>::new();
    let mut footprints = BTreeMap::<CompactHouseFamily, BTreeSet<_>>::new();
    let mut yard_doors = [0; 2];
    for seed in [42, 731, 20_261_117] {
        let world = RegionalWorld::new(seed).unwrap();
        for &site in world.fringe_sites() {
            let family = site.compact_family().unwrap();
            let (grade_area, room_count) = check_access(&world, site);
            if site.kitchen_yard_door().is_some() {
                yard_doors[usize::from(family == CompactHouseFamily::TwoStorey)] += 1;
            }
            stats
                .entry(family)
                .or_default()
                .push((grade_area, room_count));
            footprints
                .entry(family)
                .or_default()
                .insert(site.plan().tiles.len());
        }
    }
    for family in [
        CompactHouseFamily::EntryHall,
        CompactHouseFamily::LivingEntry,
        CompactHouseFamily::TwoStorey,
    ] {
        assert!(footprints[&family].len() >= 8);
    }
    let total: usize = stats.values().map(Vec::len).sum();
    let upper = &stats[&CompactHouseFamily::TwoStorey];
    assert!((40..=50).contains(&(upper.len() * 100 / total)));
    assert!((35..=43).contains(&(yard_doors[0] * 100 / (total - upper.len()))));
    assert!((46..=54).contains(&(yard_doors[1] * 100 / upper.len())));
    let single = stats[&CompactHouseFamily::EntryHall]
        .iter()
        .chain(&stats[&CompactHouseFamily::LivingEntry]);
    assert!((78..=91).contains(&median(single.clone().map(|&(area, _)| area))));
    assert!((110..=126).contains(&median(upper.iter().map(|&(area, _)| area))));
    assert!(percentile(single.clone().map(|&(area, _)| area), 10) < 70);
    assert!(percentile(single.clone().map(|&(area, _)| area), 90) > 110);
    assert!(percentile(upper.iter().map(|&(area, _)| area), 10) < 90);
    assert!(percentile(upper.iter().map(|&(area, _)| area), 90) > 155);
    assert_eq!(median(single.map(|&(_, rooms)| rooms)), 6);
    assert_eq!(median(upper.iter().map(|&(_, rooms)| rooms)), 12);
    assert_eq!(percentile(upper.iter().map(|&(_, rooms)| rooms), 10), 8);
    assert_eq!(percentile(upper.iter().map(|&(_, rooms)| rooms), 90), 16);
}

fn median(values: impl Iterator<Item = usize>) -> usize {
    percentile(values, 50)
}

fn percentile(values: impl Iterator<Item = usize>, percent: usize) -> usize {
    let mut values: Vec<_> = values.collect();
    values.sort_unstable();
    values[(values.len() - 1) * percent / 100]
}

fn check_access(world: &RegionalWorld, site: FringeSite) -> (usize, usize) {
    use CompactHouseFamily::{EntryHall, LivingEntry, TwoStorey};
    use FloorCellKind::{Opening, Room};

    let plan = world.fringe_house_plan(site.id).unwrap();
    let structure = plan_building(&plan);
    let grade = structure.floor(0).unwrap();
    let family = site.compact_family().unwrap();
    let entry = plan.dwellings[0].entrance;
    let checked = |point, level| StoreyPosition { point, level };
    let [dx, dy] = site.forward;
    let threshold_room = if family == LivingEntry {
        RoomKind::Living
    } else {
        RoomKind::Circulation
    };
    assert_eq!(
        grade.cell(Point::new(site.id.x + dx, site.id.y + dy)),
        Some(Room(threshold_room)),
    );

    let paths = structure.reachable_cells(entry, |_| true);
    let private = structure.reachable_cells(entry, |door| door == entry);
    let exterior: BTreeSet<_> = grade
        .cells
        .iter()
        .filter(|cell| {
            cell.kind == FloorCellKind::Door
                && adjacent(cell.point)
                    .into_iter()
                    .any(|point| grade.cell(point).is_none())
        })
        .map(|cell| cell.point)
        .collect();
    assert_eq!(
        exterior,
        std::iter::once(site.id)
            .chain(site.kitchen_yard_door())
            .collect(),
    );
    if let Some(door) = site.kitchen_yard_door() {
        let approach = site.kitchen_yard_approach().unwrap();
        assert!(adjacent(door).contains(&approach));
        let inside = Point::new(2 * door.x - approach.x, 2 * door.y - approach.y);
        assert_eq!(grade.cell(inside), Some(Room(RoomKind::Kitchen)));
        assert_eq!(grade.cell(approach), None);
        assert!(paths.contains(&checked(inside, 0)));
        assert!(paths.contains(&checked(door, 0)));
        assert_eq!(site.tile(approach), Some(FringeTile::Lawn));
        assert_eq!(world.tile(approach).terrain, Terrain::Grass);
        assert!(world.tile(approach).walkable());
        assert!(!world.ground_detail_blocks_at(approach));
        assert_eq!(world.building_id_at(door), Some(site.id));
        assert_eq!(world.building_id_at(approach), None);
        let exit = checked(door, 0);
        let kitchen = structure.reachable_cells(exit, |at| at == exit);
        assert!(kitchen.contains(&checked(inside, 0)));
        assert!(kitchen.iter().all(|at| {
            *at == exit || (at.level == 0 && grade.cell(at.point) == Some(Room(RoomKind::Kitchen)))
        }));
    } else {
        assert_eq!(site.kitchen_yard_approach(), None);
    }
    for floor in &structure.floors {
        let mut props = BTreeSet::new();
        for prop in &floor.props {
            assert!(props.insert(prop.point));
            assert!(matches!(floor.cell(prop.point), Some(Room(_))));
            assert!(
                adjacent(prop.point)
                    .into_iter()
                    .any(|point| paths.contains(&checked(point, floor.level)))
            );
            if floor.level == 0 {
                assert!(world.ground_detail_blocks_at(prop.point));
            }
        }
        for cell in &floor.cells {
            let position = checked(cell.point, floor.level);
            let walkable = cell.kind.walkable() && !props.contains(&cell.point);
            assert_eq!(
                paths.contains(&position),
                walkable,
                "{family:?} at {:?}, cell {position:?}",
                site.id,
            );
            if matches!(cell.kind, Room(RoomKind::Bath | RoomKind::Rest)) {
                assert!(
                    !private.contains(&position),
                    "private route bypass at {position:?}"
                );
            }
            if floor.level > 0 {
                assert!(
                    grade.cell(cell.point).is_some(),
                    "unsupported cell at {position:?}"
                );
            }
        }
        let bath_props = floor.props.iter().filter_map(|prop| {
            (floor.cell(prop.point) == Some(Room(RoomKind::Bath))).then_some(prop.role)
        });
        let bath_props: Vec<_> = bath_props.collect();
        assert_eq!(bath_props.len(), 2);
        assert!(bath_props.contains(&PropRole::Chair) && bath_props.contains(&PropRole::Counter));
    }
    let kitchen_props: Vec<_> = grade
        .props
        .iter()
        .filter_map(|prop| {
            (grade.cell(prop.point) == Some(Room(RoomKind::Kitchen))).then_some(prop.role)
        })
        .collect();
    assert_eq!(kitchen_props.len(), 2);
    assert!(kitchen_props.contains(&PropRole::Shelf) && kitchen_props.contains(&PropRole::Counter));
    let topology = structure.room_topology();
    let open_room_link = topology.connections().iter().any(|connection| {
        connection.kind == RoomConnectionKind::Open
            && connection
                .nodes
                .map(|index| topology.nodes()[index].kind)
                .contains(&RoomNodeKind::Room(RoomKind::Living))
    });
    for (index, _) in topology.nodes().iter().enumerate().filter(|(_, node)| {
        matches!(
            node.kind,
            RoomNodeKind::Room(RoomKind::Bath | RoomKind::Rest)
        )
    }) {
        let links: Vec<_> = topology
            .connections()
            .iter()
            .filter(|connection| connection.nodes.contains(&index))
            .collect();
        assert!((1..=2).contains(&links.len()));
        assert!(
            links
                .iter()
                .all(|link| link.kind == RoomConnectionKind::Door)
        );
    }
    match family {
        EntryHall | LivingEntry => {
            assert_eq!(structure.above_ground_floors(), 1);
            assert!(structure.stairs.is_empty());
        }
        TwoStorey => {
            assert_eq!(structure.above_ground_floors(), 2);
            assert_eq!(structure.stairs.len(), 1);
            let stairs = structure.stairs[0];
            let upper = structure.floor(1).unwrap();
            assert!(upper.cells.len() < grade.cells.len());
            assert_eq!(structure.stair_at(stairs.lower, true), Some(stairs.upper));
            assert_eq!(structure.stair_at(stairs.upper, false), Some(stairs.lower));
            for point in stairs.treads {
                assert_eq!(grade.cell(point), Some(Room(RoomKind::Circulation)));
                assert_eq!(upper.cell(point), Some(Opening));
            }
        }
    }
    let grade_area = grade
        .cells
        .iter()
        .filter(|cell| matches!(cell.kind, Room(_)))
        .count();
    let rooms = topology
        .nodes()
        .iter()
        .filter(|node| matches!(node.kind, RoomNodeKind::Room(_)))
        .count();
    assert_eq!(
        open_room_link,
        family == LivingEntry || (family == TwoStorey && rooms == 8)
    );
    (grade_area, rooms)
}

fn adjacent(point: Point) -> [Point; 4] {
    [(-1, 0), (1, 0), (0, -1), (0, 1)].map(|(dx, dy)| Point::new(point.x + dx, point.y + dy))
}
