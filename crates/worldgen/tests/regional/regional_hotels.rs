use std::collections::{BTreeSet, HashSet};
use worldgen::{
    BuildingKind, Point, Terrain,
    regional::{
        HOTEL_INTERIOR_REGION_GENERATOR_VERSION, HOTEL_REGION_GENERATOR_VERSION, HotelBuilding,
        MOTEL_REGION_GENERATOR_VERSION, RegionalWorld,
    },
    storeys::{FloorCellKind, FloorEdgeKind},
};

fn witness(old: &RegionalWorld, w: &RegionalWorld, b: &HotelBuilding) {
    let s = b.site;
    let plan = b.plan();
    assert_eq!(plan.kind, BuildingKind::Hotel);
    assert!(plan.dwellings.is_empty());
    assert_eq!(plan.id, s.entrance);
    if b.frontage.is_none() {
        assert!(b.neighboring_entrances >= 12);
    }
    let levels = plan.resolved_storeys.as_ref().unwrap();
    assert_eq!(levels.floors.len(), 8);
    let floor = levels.floor(0).unwrap();
    let props: HashSet<_> = floor.props.iter().map(|prop| prop.point).collect();
    let tiles: BTreeSet<_> = plan.tiles.iter().copied().collect();
    let mut chunks: BTreeSet<_> = levels
        .floors
        .iter()
        .flat_map(|f| &f.cells)
        .map(|c| c.point.chunk())
        .collect();
    chunks.insert(b.street.chunk());
    let (min, max) = s.bounds();
    for x in [min.x - 1, max.x] {
        for y in [min.y - 1, max.y] {
            chunks.insert(Point::new(x, y).chunk());
        }
    }
    for c in chunks {
        let prev = old.chunk(c);
        let now = w.chunk(c);
        let original_plans = old.buildings_in_chunk(c);
        let mut new_plans = w.buildings_in_chunk(c);
        let owns = levels
            .floors
            .iter()
            .any(|f| f.cells.iter().any(|cell| cell.point.chunk() == c));
        assert_eq!(
            new_plans.iter().filter(|p| p.id == s.entrance).count(),
            usize::from(owns)
        );
        new_plans.retain(|p| p.id != s.entrance);
        assert_eq!(original_plans, new_plans);
        let base = c.origin();
        for dy in 0..worldgen::CHUNK_SIZE {
            for dx in 0..worldgen::CHUNK_SIZE {
                let p = Point::new(base.x + dx, base.y + dy);
                let previous = prev.tile(p).unwrap();
                let current = now.tile(p).unwrap();
                assert_eq!(w.tile(p), current);
                if tiles.contains(&p) {
                    assert!(matches!(previous.terrain, Terrain::Grass | Terrain::Field));
                    assert_eq!(old.building_id_at(p), None);
                    assert_eq!(w.building_id_at(p), Some(s.entrance));
                    assert_eq!(current.terrain, Terrain::Floor);
                    assert_eq!(
                        w.ground_detail_blocks_at(p),
                        props.contains(&p) || floor.cell(p) == Some(FloorCellKind::Opening)
                    );
                } else if current != previous {
                    assert!(matches!(previous.terrain, Terrain::Grass | Terrain::Field));
                    assert_eq!(current.terrain, Terrain::Pavement);
                    assert!(w.hotel_building_at(p).is_none());
                }
            }
        }
    }
    for f in &levels.floors {
        for cell in &f.cells {
            assert_eq!(w.hotel_building_on(cell.point, f.level).unwrap().site, s);
        }
        for edge in &f.edges {
            assert_eq!(w.hotel_edge_between(edge.a, edge.b, f.level), Some(*edge));
            if matches!(edge.kind, FloorEdgeKind::Door { .. }) {
                assert_eq!(w.hotel_edge_between(edge.b, edge.a, f.level), Some(*edge));
            }
        }
    }
    assert_eq!(old.tile(b.street).terrain, Terrain::Road);
    assert_eq!(w.tile(b.street), old.tile(b.street));
    let path: Vec<_> = b.street_to_lobby().collect();
    assert_eq!(path.first(), Some(&b.street));
    assert_eq!(path[path.len() - 2..], [b.sidewalk, s.entrance]);
    assert!(
        path.iter()
            .all(|&p| w.tile(p).walkable() && !w.ground_detail_blocks_at(p))
    );
    assert!(
        path.windows(2)
            .take(path.len() - 2)
            .all(|p| w.hotel_edge_between(p[0], p[1], 0).is_none())
    );
    assert!(
        matches!(w.hotel_edge_between(b.sidewalk,s.entrance,0).unwrap().kind,FloorEdgeKind::Door{anchor} if anchor==s.entrance)
    );
    assert!(w.hotel_building_on(s.entrance, 8).is_none());
}

#[test]
fn metropolitan_hotel_infill_preserves_prior_owners_and_streams_every_storey() {
    let old = RegionalWorld::with_version(42, MOTEL_REGION_GENERATOR_VERSION).unwrap();
    let w = RegionalWorld::with_version(42, HOTEL_REGION_GENERATOR_VERSION).unwrap();
    assert_eq!(w.version(), HOTEL_REGION_GENERATOR_VERSION);
    assert!(old.hotel_buildings().is_empty());
    let b = w.first_hotel().unwrap();
    assert_eq!(b.site.entrance, Point::new(63728, -214184));
    assert_eq!(
        old.motels().iter().map(|m| m.site).collect::<Vec<_>>(),
        w.motels().iter().map(|m| m.site).collect::<Vec<_>>()
    );
    witness(&old, &w, b);
}

#[test]
#[ignore = "paired parcel, owner and physical edge checks across eight statewide catalogs"]
fn all_hotel_sites_preserve_residential_and_commercial_properties() {
    for seed in [42, 731, 20261117, 101, 271828, 806573, 260319, 11282026] {
        let old = RegionalWorld::with_version(seed, MOTEL_REGION_GENERATOR_VERSION).unwrap();
        let w = RegionalWorld::with_version(seed, HOTEL_REGION_GENERATOR_VERSION).unwrap();
        for b in w.hotel_buildings() {
            witness(&old, &w, b);
        }
        eprintln!(
            "{seed}: {} complete streamed sites",
            w.hotel_buildings().len()
        );
    }
}

fn corridor_witness(old: &RegionalWorld, world: &RegionalWorld, b: &HotelBuilding) {
    let frontage = b.frontage.unwrap();
    assert_eq!(frontage.link[0], b.settlement);
    assert!(
        old.road_link_route(frontage.link[0], frontage.link[1])
            .unwrap()
            .contains(&b.street)
    );
    assert!((4..=17).contains(&frontage.neighboring_plots_50m));
    assert!((30..=64).contains(&frontage.neighboring_plots_150m));
    assert!(frontage.road_separation_squared <= 13 * 13);
    let n = b.site.inward;
    let along = Point::new(n.y.abs(), n.x.abs());
    for lane in 0..2 {
        let curb = Point::new(
            frontage.curb.x + lane * along.x,
            frontage.curb.y + lane * along.y,
        );
        let first_walk = Point::new(curb.x + n.x, curb.y + n.y);
        assert!(old.road_link_covers(frontage.link[0], frontage.link[1], curb));
        assert_eq!(old.tile(curb).terrain, Terrain::Road);
        assert_eq!(old.tile(curb), world.tile(curb));
        assert!(matches!(
            old.tile(first_walk).terrain,
            Terrain::Pavement | Terrain::Grass | Terrain::Field
        ));
        assert_eq!(world.tile(first_walk).terrain, Terrain::Pavement);
    }
    witness(old, world, b);
}

#[test]
fn town_hotel_fronts_a_named_collector_and_preserves_prior_plots() {
    let old = RegionalWorld::with_version(42, HOTEL_REGION_GENERATOR_VERSION).unwrap();
    assert!(old.first_corridor_hotel().is_none());
    let world = RegionalWorld::with_version(42, HOTEL_INTERIOR_REGION_GENERATOR_VERSION).unwrap();
    let site = world.first_corridor_hotel().unwrap();
    assert_eq!(site.site.entrance, Point::new(-86880, -171076));
    assert_eq!(site.frontage.unwrap().link, [203, 225]);
    assert_eq!(
        site.frontage.unwrap().class,
        worldgen::region::RoadClass::Collector
    );
    corridor_witness(&old, &world, site);
}

#[test]
#[ignore = "paired physical parcel, streamed ownership and unchanged road checks for every new approach"]
fn every_corridor_hotel_preserves_prior_occupants_and_faces_its_road() {
    for seed in [42, 731, 20261117, 101, 271828, 806573, 260319, 11282026] {
        let old = RegionalWorld::with_version(seed, HOTEL_REGION_GENERATOR_VERSION).unwrap();
        let world =
            RegionalWorld::with_version(seed, HOTEL_INTERIOR_REGION_GENERATOR_VERSION).unwrap();
        let core_sites = |w: &RegionalWorld| {
            w.hotel_buildings()
                .iter()
                .filter(|b| b.frontage.is_none())
                .map(|b| (b.site.entrance, b.site.inward, b.street))
                .collect::<BTreeSet<_>>()
        };
        assert_eq!(core_sites(&old), core_sites(&world));
        let sites: Vec<_> = world
            .hotel_buildings()
            .iter()
            .filter(|b| b.frontage.is_some())
            .collect();
        let mut admissions = 0;
        for (_, _, _, stats) in world.hotel_corridor_stats() {
            assert_eq!(
                stats.frontages_examined,
                (stats.road_faces - stats.unsuitable_curbs) * 6
            );
            assert_eq!(
                stats.frontages_examined,
                stats.blocked_by_property
                    + stats.blocked_by_neighbors
                    + stats.blocked_by_ground
                    + stats.lower_rank
                    + stats.sites
            );
            admissions += stats.sites;
        }
        assert_eq!(admissions, sites.len());
        for b in sites {
            corridor_witness(&old, &world, b);
        }
        eprintln!("seed {seed} verified {admissions} new frontages");
    }
}
