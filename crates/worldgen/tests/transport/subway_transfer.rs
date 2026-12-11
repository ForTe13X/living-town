use std::collections::BTreeSet;

use worldgen::{
    Point, Terrain,
    regional::{
        AIRPORT_LINK_REGION_GENERATOR_VERSION, RegionalWorld, SubwayTransferFixtureKind,
        SubwayTransferSurface,
    },
};

fn shift(p: Point, [x, y]: [i32; 2]) -> Point {
    Point::new(p.x + x, p.y + y)
}

#[test]
fn fitted_courts_connect_real_berths_and_keep_the_pedestrian_approach_open() {
    for seed in [42, 731] {
        let world = RegionalWorld::new(seed).unwrap();
        assert!(world.subway_transfer_courts().count() >= 2, "seed {seed}");
        let mut bays = BTreeSet::new();
        for court in world.subway_transfer_courts() {
            let station = world.subway_station(court.station).unwrap();
            let bus = &world.bus_loop(court.line).unwrap().stops[court.stop];
            assert!(world.subway_rail_stop(station.id).is_some());
            assert_eq!(station.transfer, court.walk);
            assert_eq!(court.walk.first(), Some(&bus.boarding));
            assert_eq!(court.walk.last(), Some(&station.id));
            let mut marked_cells = 0;
            for pair in court.walk.windows(2) {
                let [from, to] = [pair[0], pair[1]];
                let towards = [to.x - from.x, to.y - from.y];
                assert_eq!(towards[0].abs() + towards[1].abs(), 1);
                assert!(!world.ground_detail_blocks_at(from));
                let terrain = world.tile(from).terrain;
                assert!(matches!(terrain, Terrain::Pavement | Terrain::Road));
                match world.subway_transfer_surface_at(from) {
                    Some(SubwayTransferSurface::Walk { toward_station }) => {
                        assert_eq!(terrain, Terrain::Pavement);
                        assert_eq!(toward_station, towards);
                        marked_cells += 1;
                    }
                    Some(SubwayTransferSurface::Crossing { toward_station }) => {
                        assert_eq!(terrain, Terrain::Road);
                        assert_eq!(toward_station, towards);
                        marked_cells += 1;
                    }
                    None => {
                        assert!(world.subway_transfer_courts().any(|other| {
                            other
                                .walk
                                .windows(2)
                                .any(|arc| arc[0] == from && arc[1] != to)
                        }));
                    }
                    Some(role) => {
                        panic!("a fixture or apron overlaps the signed walk at {from:?}: {role:?}")
                    }
                }
            }
            assert!(marked_cells > 0);
            assert_eq!(court.fixtures.len(), 2);
            assert_eq!(
                court.fixtures[0].kind,
                SubwayTransferFixtureKind::Information
            );
            for fixture in &court.fixtures {
                assert_eq!(fixture.facing, station.inward.map(|axis| -axis));
                let cells_expected = match fixture.kind {
                    SubwayTransferFixtureKind::Information | SubwayTransferFixtureKind::Planter => {
                        1
                    }
                    SubwayTransferFixtureKind::Bench | SubwayTransferFixtureKind::BicycleRack => 2,
                };
                assert_eq!(fixture.footprint.len(), cells_expected);
                assert!(fixture.footprint.contains(&fixture.anchor));
                for &point in &fixture.footprint {
                    assert!(bays.insert(point));
                    assert_eq!(world.tile(point).terrain, Terrain::Pavement);
                    assert_eq!(
                        world.subway_transfer_surface_at(point),
                        Some(SubwayTransferSurface::FixtureBay)
                    );
                    assert!(world.subway_transfer_blocks_at(point));
                    assert!(world.ground_detail_blocks_at(point));
                    assert!(world.building_id_at(point).is_none());
                    assert!(world.neighborhood_park_at(point).is_none());
                    let stand = shift(point, fixture.facing);
                    let clear = shift(stand, fixture.facing);
                    for p in [stand, clear] {
                        assert_eq!(
                            world.subway_transfer_surface_at(p),
                            Some(SubwayTransferSurface::Apron)
                        );
                        assert_eq!(world.tile(p).terrain, Terrain::Pavement);
                        assert!(!world.ground_detail_blocks_at(p));
                    }
                    let sidewalk = shift(clear, fixture.facing);
                    assert_eq!(world.tile(sidewalk).terrain, Terrain::Pavement);
                    assert!(!world.ground_detail_blocks_at(sidewalk));
                }
            }
        }
    }
}

#[test]
fn archived_v176_retains_its_transport_without_the_new_courts() {
    let world = RegionalWorld::with_version(42, AIRPORT_LINK_REGION_GENERATOR_VERSION).unwrap();
    assert_eq!(world.subway_transfer_courts().count(), 0);
    assert!(world.subway_rail_lines().count() > 0);
    assert!(world.airport_links().count() > 0);
}
