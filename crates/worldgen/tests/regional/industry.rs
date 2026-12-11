use std::collections::BTreeSet;

use worldgen::{
    Feature, IndustryKind, IndustryTile, Point, Terrain,
    regional::{PUBLIC_COURT_REGION_GENERATOR_VERSION, RegionalWorld},
    storeys::plan_building,
};

#[test]
fn estate_routes_and_building_ownership_project_across_signed_chunks() {
    let world = RegionalWorld::new(731).unwrap();
    let earlier = RegionalWorld::with_version(731, PUBLIC_COURT_REGION_GENERATOR_VERSION).unwrap();
    let industry_epoch =
        RegionalWorld::with_version(731, worldgen::regional::INDUSTRY_REGION_GENERATOR_VERSION)
            .unwrap();
    assert!(earlier.industrial_sites().is_empty());
    assert_eq!(industry_epoch.farmsteads(), earlier.farmsteads());
    assert_eq!(industry_epoch.public_courts(), earlier.public_courts());
    let verge = world
        .industrial_sites()
        .iter()
        .find_map(|site| {
            site.tiles()
                .flat_map(|(point, _)| {
                    [(-1, 0), (1, 0), (0, -1), (0, 1)]
                        .into_iter()
                        .map(move |(dx, dy)| Point::new(point.x + dx, point.y + dy))
                })
                .find(|&point| {
                    site.tile(point).is_none()
                        && earlier.tile(point).terrain == Terrain::Field
                        && world.tile(point).terrain == Terrain::Grass
                })
        })
        .expect("the seed has a cleared field edge beside an industrial site");
    assert_eq!(world.building_id_at(verge), None);
    assert_eq!(
        world.chunk(verge.chunk()).tile(verge),
        Some(world.tile(verge))
    );
    for kind in [IndustryKind::Warehouse, IndustryKind::Fabrication] {
        let site = *world
            .industrial_sites()
            .iter()
            .find(|site| site.kind == kind && site.id.y < 0)
            .expect("the seed supplies industrial plans of both kinds");
        assert_ne!(site.id, site.loading_door);
        assert_eq!(earlier.tile(site.access).terrain, Terrain::Road);
        assert_eq!(site.tile(site.access), None);
        let [dx, dy] = site.forward;
        let length = site.access.x.abs_diff(site.apron.x) + site.access.y.abs_diff(site.apron.y);
        for step in 1..=length as i32 {
            let at = Point::new(site.access.x + step * dx, site.access.y + step * dy);
            assert_eq!(site.tile(at), Some(IndustryTile::Drive));
            assert_eq!(world.tile(at).terrain, Terrain::Road);
        }
        let chunks: BTreeSet<_> = site.tiles().map(|(point, _)| point.chunk()).collect();
        assert!(chunks.len() > 1);
        let plan = site.plan();
        let inside = plan_building(&plan);
        assert_eq!(
            inside.above_ground_floors(),
            1 + usize::from(kind == IndustryKind::Fabrication)
                + usize::from(site.mill_gallery().is_some())
        );
        for coord in chunks {
            let streamed = world.chunk(coord);
            let baseline = earlier.chunk(coord);
            assert!(world.industrial_sites_in_chunk(coord).contains(&site));
            if plan.tiles.iter().any(|point| point.chunk() == coord) {
                assert!(world.buildings_in_chunk(coord).contains(&plan));
            }
            for (point, role) in site.tiles().filter(|(point, _)| point.chunk() == coord) {
                let old = baseline.tile(point).unwrap();
                assert!(
                    matches!(old.terrain, Terrain::Grass | Terrain::Field)
                        || (old.terrain == Terrain::Road && role == IndustryTile::Drive)
                );
                let tile = world.tile(point);
                assert_eq!(Some(tile), streamed.tile(point));
                let hall = matches!(
                    role,
                    IndustryTile::Wall | IndustryTile::Door | IndustryTile::Room(_)
                );
                assert_eq!(world.building_id_at(point), hall.then_some(site.id));
                if role == IndustryTile::Pallets {
                    assert!(!tile.walkable());
                }
            }
        }
        for door in [site.id, site.loading_door, site.stockroom_door] {
            assert_eq!(world.tile(door).feature, Some(Feature::Door));
        }
        assert!(
            plan.props
                .iter()
                .all(|prop| world.ground_detail_blocks_at(prop.point))
        );
    }
}
