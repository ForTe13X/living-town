use std::collections::{BTreeMap, BTreeSet};

use worldgen::{
    BuildingKind, Feature, Point, Terrain,
    regional::{
        CIVIC_REGION_GENERATOR_VERSION, FRINGE_REGION_GENERATOR_VERSION, FringeSite, FringeTile,
        RegionalWorld,
    },
    storeys::{FloorCellKind, StoreyPosition, plan_building},
};

#[test]
fn occupied_fringe_clusters_keep_existing_roads_and_move_one_dwelling_per_site() {
    let before = RegionalWorld::with_version(731, CIVIC_REGION_GENERATOR_VERSION).unwrap();
    let after = RegionalWorld::with_version(731, FRINGE_REGION_GENERATOR_VERSION).unwrap();
    assert!(before.fringe_sites().is_empty());
    assert_eq!(before.atlas().roads(), after.atlas().roads());
    assert_eq!(before.county_connections(), after.county_connections());
    assert_eq!(before.farmsteads(), after.farmsteads());
    assert_eq!(before.civic_sites(), after.civic_sites());
    assert_eq!(before.industrial_sites(), after.industrial_sites());
    assert_eq!(before.public_courts(), after.public_courts());
    assert_eq!(before.spawn(), after.spawn());
    assert_eq!(before.first_outpost(), after.first_outpost());
    assert_eq!(before.relay(), after.relay());

    let mut retired = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut clusters = BTreeMap::<_, usize>::new();
    let mut by_heading = BTreeMap::new();
    for &site in after.fringe_sites() {
        assert!(retired.insert(site.donor));
        assert!(ids.insert(site.id));
        assert_eq!(before.building_id_at(site.donor), Some(site.donor));
        assert_eq!(after.building_id_at(site.donor), None);
        assert_eq!(after.fringe_donor_at(site.donor), Some(site.donor));
        assert_eq!(
            before
                .atlas()
                .sample(site.donor)
                .unwrap()
                .settlement
                .unwrap()
                .id,
            site.settlement
        );
        assert!(after.atlas().sample(site.id).unwrap().settlement.is_none());
        assert_eq!(before.tile(site.access).terrain, Terrain::Road);
        assert_eq!(after.tile(site.access), before.tile(site.access));
        *clusters.entry(site.cluster).or_default() += 1;
        by_heading.entry(site.forward).or_insert(site);
    }
    assert!(after.fringe_sites().len() >= 300);
    assert!(clusters.values().all(|&count| (2..=4).contains(&count)));
    assert_eq!(by_heading.len(), 4);
    for site in by_heading.into_values() {
        check_moved_house(&before, &after, site);
    }
}

fn check_moved_house(before: &RegionalWorld, after: &RegionalWorld, site: FringeSite) {
    let original = before
        .buildings_in_chunk(site.donor.chunk())
        .into_iter()
        .find(|plan| plan.id == site.donor)
        .unwrap();
    let relocated = site.plan();
    assert_eq!(original.kind, BuildingKind::House);
    assert_eq!(relocated.kind, BuildingKind::House);
    assert_eq!(original.dwellings.len(), 1);
    assert_eq!(relocated.dwellings.len(), 1);
    assert_eq!(original.tiles.len(), relocated.tiles.len());
    assert_eq!(original.detached_family, relocated.detached_family);
    assert_eq!(original.tiles, site.donor_tiles().collect::<Vec<_>>());
    assert!(
        after
            .buildings_in_chunk(site.donor.chunk())
            .iter()
            .all(|plan| plan.id != site.donor)
    );
    for point in site.donor_tiles() {
        assert_eq!(before.tile(point).terrain, Terrain::Floor);
        assert_eq!(after.tile(point).terrain, Terrain::Grass);
        assert_eq!(after.tile(point).feature, None);
        assert_eq!(after.building_id_at(point), None);
        assert_eq!(after.fringe_donor_at(point), Some(site.donor));
    }

    let [dx, dy] = site.forward;
    let setback = (site.id.x - site.access.x) * dx + (site.id.y - site.access.y) * dy;
    assert!((17..=59).contains(&setback));
    for metre in 1..setback {
        let point = Point::new(site.access.x + dx * metre, site.access.y + dy * metre);
        assert_eq!(site.tile(point), Some(FringeTile::Drive));
        assert_eq!(after.tile(point).terrain, Terrain::Pavement);
        assert!(after.tile(point).walkable());
    }
    assert_eq!(after.tile(site.id).feature, Some(Feature::Door));
    assert_eq!(site.tile(site.mailbox), Some(FringeTile::Planting));
    let mouths: Vec<_> = site
        .tiles()
        .filter(|(point, _)| site.is_drive_mouth(*point))
        .collect();
    assert_eq!(mouths.len(), 3);
    for (mouth, role) in mouths {
        assert_eq!(role, FringeTile::Drive);
        let edge = Point::new(mouth.x - dx, mouth.y - dy);
        assert_eq!(before.tile(edge).terrain, Terrain::Road);
        assert_eq!(after.tile(edge), before.tile(edge));
        assert!(after.tile(mouth).walkable());
    }
    let mail_shoulder = Point::new(site.mailbox.x - 2 * dx, site.mailbox.y - 2 * dy);
    assert_eq!(after.tile(mail_shoulder).terrain, Terrain::Road);

    let structure = plan_building(&relocated);
    let original_structure = plan_building(&original);
    assert_eq!(structure.stairs.len(), original_structure.stairs.len());
    assert_eq!(structure.stairs.len(), 1);
    let entry = StoreyPosition {
        point: site.id,
        level: 0,
    };
    let flood = structure.reachable_cells(entry, |_| true);
    for floor in &structure.floors {
        let walkable = |cell: &worldgen::storeys::FloorCell| {
            cell.kind.walkable() && floor.props.iter().all(|prop| prop.point != cell.point)
        };
        for cell in floor.cells.iter().filter(|cell| walkable(cell)) {
            assert!(flood.contains(&StoreyPosition {
                point: cell.point,
                level: floor.level
            }));
        }
    }
    let grade = structure.floor(0).unwrap();
    for prop in &grade.props {
        assert!(after.ground_detail_blocks_at(prop.point));
        assert!(matches!(
            grade.cell(prop.point),
            Some(FloorCellKind::Room(_))
        ));
    }

    let chunks: BTreeSet<_> = site.tiles().map(|(point, _)| point.chunk()).collect();
    assert!(chunks.len() >= 4);
    for coord in chunks {
        let streamed = after.chunk(coord);
        assert!(after.fringe_sites_in_chunk(coord).contains(&site));
        let includes_house = relocated.tiles.iter().any(|point| point.chunk() == coord);
        assert_eq!(
            after.buildings_in_chunk(coord).contains(&relocated),
            includes_house
        );
        for (point, role) in site.tiles().filter(|(point, _)| point.chunk() == coord) {
            let old = before.tile(point);
            let new = after.tile(point);
            assert!(matches!(old.terrain, Terrain::Grass | Terrain::Field));
            assert_eq!(old.feature, None);
            assert_eq!(streamed.tile(point), Some(new));
            assert_eq!(after.fringe_site_at(point), Some(site));
            assert_eq!(after.fringe_tile_at(point), Some(role));
            assert_eq!(
                after.building_id_at(point),
                role.is_building().then_some(site.id)
            );
        }
    }
}
