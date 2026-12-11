use std::collections::{BTreeSet, VecDeque};

use worldgen::{
    CourtKind, Feature, Point, Terrain,
    region::SettlementKind,
    regional::{
        DOWNTOWN_REGION_GENERATOR_VERSION, PUBLIC_COURT_REGION_GENERATOR_VERSION, RegionalWorld,
    },
};

#[test]
fn court_paths_connect_two_sidewalks_without_displacing_any_building() {
    let world = RegionalWorld::with_version(731, PUBLIC_COURT_REGION_GENERATOR_VERSION).unwrap();
    let baseline = RegionalWorld::with_version(731, DOWNTOWN_REGION_GENERATOR_VERSION).unwrap();
    assert!(baseline.public_courts().is_empty());
    for kind in [CourtKind::Garden, CourtKind::Market] {
        let court = *world
            .public_courts()
            .iter()
            .find(|court| {
                court.kind == kind
                    && court.id.y < 0
                    && court.entrances[0].chunk() != court.entrances[1].chunk()
                    && world
                        .atlas()
                        .sample(court.id)
                        .and_then(|sample| sample.settlement)
                        .is_some_and(|site| site.kind == SettlementKind::Metro)
            })
            .expect("both families occur across a signed metro chunk seam");
        let chunks: BTreeSet<_> = court.tiles().map(|(point, _)| point.chunk()).collect();
        for coord in chunks {
            let chunk = world.chunk(coord);
            let old = baseline.chunk(coord);
            assert!(world.courts_in_chunk(coord).contains(&court));
            assert_eq!(
                world.buildings_in_chunk(coord),
                baseline.buildings_in_chunk(coord)
            );
            for (point, role) in court.tiles().filter(|(point, _)| point.chunk() == coord) {
                let tile = world.tile(point);
                assert_eq!(chunk.tile(point), Some(tile));
                assert_eq!(tile.walkable(), !role.solid());
                assert_eq!(tile.feature, role.solid().then_some(Feature::Wall));
                assert!(matches!(
                    old.tile(point).unwrap().terrain,
                    Terrain::Grass | Terrain::Pavement
                ));
                assert!(world.building_id_at(point).is_none());
            }
        }
        let mut open: BTreeSet<_> = court
            .tiles()
            .filter_map(|(point, role)| (!role.solid()).then_some(point))
            .collect();
        let [west, east] = court.entrances;
        assert!(open.remove(&west));
        let mut pending = VecDeque::from([west]);
        while let Some(point) = pending.pop_front() {
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let adjacent = Point::new(point.x + dx, point.y + dy);
                if open.remove(&adjacent) {
                    pending.push_back(adjacent);
                }
            }
        }
        assert!(open.is_empty());
        for entrance in [west, east] {
            for dy in [-2, 0, 2] {
                let at = Point::new(entrance.x, entrance.y + dy);
                assert_eq!(world.tile(at).terrain, Terrain::Pavement);
                assert!(world.tile(at).walkable());
            }
        }
    }
}
