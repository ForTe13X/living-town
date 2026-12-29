use std::collections::BTreeSet;
use worldgen::{
    ChunkCoord, Point, Terrain,
    furnishing::lodging::{GuestTwinFit, guest_rooms},
    motel::MotelPaving,
    region::RoadClass,
    regional::{MotelBuilding, MotelDistrictFit, RegionalWorld},
};

fn independent_measurement(world: &RegionalWorld, archived: &RegionalWorld, m: &MotelBuilding) {
    let floor: Vec<_> = m.plan().room_tiles.iter().map(|(p, _)| *p).collect();
    let gap = |p: Point| {
        floor
            .iter()
            .map(|c| {
                c.x.abs_diff(p.x).saturating_sub(1).pow(2)
                    + c.y.abs_diff(p.y).saturating_sub(1).pow(2)
            })
            .min()
            .unwrap()
    };
    let (lo, hi) = m.site.bounds();
    let d = world.motel_district_measurements(m);
    let radius = (gap(m.street) as f64).sqrt().ceil() as i32 + 1;
    let mut road = [u32::MAX; 2];
    let mut collector = [u32::MAX; 2];
    for x in lo.x - radius..hi.x + radius {
        for y in lo.y - radius..hi.y + radius {
            let p = Point::new(x, y);
            for (i, w) in [world, archived].into_iter().enumerate() {
                if matches!(w.tile(p).terrain, Terrain::Road | Terrain::Bridge) {
                    let distance = gap(p);
                    road[i] = road[i].min(distance);
                    if w.road_link_covers(m.road[0], m.road[1], p) {
                        collector[i] = collector[i].min(distance);
                    }
                }
            }
        }
    }
    assert_eq!(
        road, [d.road_distance_squared; 2],
        "inherited road at {:?}",
        m.site.entrance
    );
    assert_eq!(collector, [d.access_road_distance_squared; 2]);
    let mut parking = u32::MAX;
    for (a, b) in m.parking_bays() {
        assert_eq!((b.x - a.x) * (b.y - a.y), 15);
        for x in a.x..b.x {
            for y in a.y..b.y {
                let p = Point::new(x, y);
                parking = parking.min(gap(p));
                assert_eq!(m.paving_at(p), Some(MotelPaving::Forecourt));
                assert_eq!(world.tile(p).terrain, Terrain::Pavement);
            }
        }
    }
    assert_eq!(parking, d.parking_distance_squared);
    let a = Point::new(lo.x - 151, lo.y - 151).chunk();
    let b = Point::new(hi.x + 151, hi.y + 151).chunk();
    let mut seen = BTreeSet::from([m.site.entrance]);
    let (mut near, mut far) = (0, 0);
    for x in a.x..=b.x {
        for y in a.y..=b.y {
            for n in world.buildings_in_chunk(ChunkCoord::new(x, y)) {
                if seen.insert(n.id) {
                    let distance = n
                        .room_tiles
                        .iter()
                        .map(|(p, _)| gap(*p))
                        .min()
                        .unwrap_or(u32::MAX);
                    near += usize::from(distance <= 2500);
                    far += usize::from(distance <= 22500);
                }
            }
        }
    }
    assert_eq!((near, far), (d.neighbors_within_50, d.neighbors_within_150));
}

#[test]
fn collector_frontages_keep_the_old_streets_and_house_two_distinct_gallery_programs() {
    for seed in [42, 191, 170219] {
        let archived = RegionalWorld::with_version(seed, 59).unwrap();
        let world = RegionalWorld::with_version(seed, 60).unwrap();
        for b in archived.motels() {
            assert_eq!(b.district_fit, None);
            let still = world.motel_building_at(b.site.entrance).unwrap();
            assert_eq!(still.district_fit, None);
            assert_eq!(b.site, still.site);
            assert!(b.parking_bays().eq(still.parking_bays()));
        }
        let mut measured = BTreeSet::new();
        let mut achieved = [false; 2];
        for m in world.motels() {
            let Some(program) = m.district_fit else {
                continue;
            };
            assert_eq!(m.road_class, RoadClass::Collector);
            assert!(world.road_link_covers(m.road[0], m.road[1], m.street));
            assert_eq!(world.tile(m.street).terrain, Terrain::Road);
            let g = m.gallery().unwrap();
            assert_eq!(g.stairs.len(), 2);
            let upper = guest_rooms(m.plan(), 1);
            assert_eq!(upper.len(), 8);
            let d = world.motel_district_measurements(m);
            match program {
                MotelDistrictFit::TownCollector => {
                    assert_eq!(
                        (
                            m.site.grade_bay_depth,
                            g.deck.len(),
                            d.parking_distance_squared
                        ),
                        (9, 66, 4)
                    );
                    assert!(
                        upper
                            .iter()
                            .any(|r| r.twin_fit == GuestTwinFit::SharedDrawers)
                    );
                    achieved[0] |= d.neighbors_within_50 >= 9 && d.neighbors_within_150 >= 45;
                }
                MotelDistrictFit::SparseCollector => {
                    assert_eq!(
                        (
                            m.site.grade_bay_depth,
                            g.deck.len(),
                            d.parking_distance_squared
                        ),
                        (10, 118, 9)
                    );
                    assert!(
                        upper
                            .iter()
                            .any(|r| r.twin_fit == GuestTwinFit::SharedWritingTable)
                    );
                    achieved[1] |= d.neighbors_within_50 == 1 && d.neighbors_within_150 <= 3;
                }
            }
            for room in upper {
                assert_eq!(
                    world
                        .motel_building_on(room.entrance, 1)
                        .map(|b| b.site.entrance),
                    Some(m.site.entrance)
                );
            }
            if measured.insert(program) {
                independent_measurement(&world, &archived, m);
            }
        }
        assert_eq!(measured.len(), 2, "seed {seed}");
        assert_eq!(achieved, [true, true], "seed {seed}");
    }
}

#[test]
fn a_collector_can_serve_both_a_town_and_its_rural_extension() {
    use MotelDistrictFit::{SparseCollector, TownCollector};
    for (seed, version) in [(99173, 300), (573114, 215)] {
        let world = RegionalWorld::with_version(seed, version).unwrap();
        let sites = world.motels();
        let (town, outer) = sites
            .iter()
            .filter(|m| m.district_fit == Some(TownCollector))
            .find_map(|town| {
                sites
                    .iter()
                    .find(|r| r.district_fit == Some(SparseCollector) && r.road == town.road)
                    .map(|r| (town, r))
            })
            .unwrap_or_else(|| panic!("missing shared collector for {seed} in v{version}"));
        assert_eq!(town.settlement, outer.settlement);
        assert!(town.approach_metres < outer.approach_metres);
        for site in [town, outer] {
            assert!(world.road_link_covers(site.road[0], site.road[1], site.street));
            assert_eq!(world.tile(site.street).terrain, Terrain::Road);
        }
        let dense = world.motel_district_measurements(town);
        let sparse = world.motel_district_measurements(outer);
        assert!(dense.neighbors_within_50 >= 6 && dense.neighbors_within_150 >= 25);
        assert!(sparse.neighbors_within_50 == 1 && sparse.neighbors_within_150 <= 3);
    }
}
