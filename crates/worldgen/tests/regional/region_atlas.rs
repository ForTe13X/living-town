use std::collections::{BTreeMap, BTreeSet, VecDeque};

use worldgen::{
    Point, Terrain,
    region::{
        LandUse, REGION_AREA_KM2, REGION_HEIGHT, REGION_MIN_X, REGION_MIN_Y, REGION_WIDTH,
        RegionAtlas, SettlementKind,
    },
};

#[test]
fn region_matches_the_area_contract_and_is_repeatable() {
    let west_north = Point::new(REGION_MIN_X, REGION_MIN_Y);
    let east_south = Point::new(
        west_north.x + REGION_WIDTH - 1,
        west_north.y + REGION_HEIGHT - 1,
    );
    let atlas = RegionAtlas::new(42);
    let repeated = RegionAtlas::new(42);
    let changed = RegionAtlas::new(43);
    assert_eq!(REGION_AREA_KM2, 144_000);
    assert_eq!(atlas.summary(), repeated.summary());
    assert_eq!(atlas.settlements(), repeated.settlements());
    assert_eq!(atlas.rivers(), repeated.rivers());
    assert_eq!(atlas.roads(), repeated.roads());
    assert_ne!(atlas.settlements(), changed.settlements());
    assert_ne!(atlas.rivers(), changed.rivers());
    for point in [west_north, east_south, Point::new(-1, 0), Point::new(0, -1)] {
        assert!(RegionAtlas::contains(point));
        assert_eq!(atlas.sample(point), repeated.sample(point));
        assert!(repeated.sample(point).is_some());
    }
    for invalid in [
        Point::new(west_north.x - 1, 0),
        Point::new(0, west_north.y - 1),
        Point::new(east_south.x + 1, 0),
        Point::new(0, east_south.y + 1),
        Point::new(i32::MIN, i32::MAX),
    ] {
        assert!(!RegionAtlas::contains(invalid));
        assert_eq!(atlas.sample(invalid), None);
    }
}

#[test]
fn all_settlement_centers_connect_to_one_road_network() {
    for seed in [0, 42, 731, u64::MAX] {
        let atlas = RegionAtlas::new(seed);
        let summary = atlas.summary();
        assert_eq!(summary.metros, 1);
        assert_eq!(summary.regional_centers, 16);
        assert_eq!(summary.towns, 108);
        assert_eq!(summary.villages, 295);
        let by_id: BTreeMap<_, _> = atlas
            .settlements()
            .iter()
            .map(|site| (site.id, site))
            .collect();
        assert_eq!(by_id.len(), atlas.settlements().len());
        let mut pairs = BTreeSet::new();
        let mut neighbors = BTreeMap::<_, Vec<_>>::new();
        for link in atlas.roads() {
            assert!(link.from < link.to);
            assert!(pairs.insert((link.from, link.to)));
            assert_eq!(link.points.first(), Some(&by_id[&link.from].center));
            assert_eq!(link.points.last(), Some(&by_id[&link.to].center));
            neighbors.entry(link.from).or_default().push(link.to);
            neighbors.entry(link.to).or_default().push(link.from);
            for point in &link.points {
                let sample = atlas.sample(*point).expect("road point inside the atlas");
                assert!(sample.road.unwrap() >= link.class);
                assert_eq!(sample.terrain, Terrain::Road);
            }
        }
        let metro = atlas.settlements()[0];
        let mut visited = BTreeSet::from([metro.id]);
        let mut queue = VecDeque::from([metro.id]);
        while let Some(site) = queue.pop_front() {
            queue.extend(neighbors[&site].iter().filter(|&&id| visited.insert(id)));
        }
        assert_eq!(visited.len(), by_id.len());
        for site in by_id.values() {
            let at = atlas.sample(site.center).unwrap();
            assert!(!at.water);
            assert_eq!(at.settlement.as_ref(), Some(*site));
            let expected = match site.kind {
                SettlementKind::Metro | SettlementKind::Regional => LandUse::Urban,
                SettlementKind::Town => LandUse::Town,
                SettlementKind::Village => LandUse::Village,
            };
            assert_eq!(at.land_use, expected);
        }
    }
}

#[test]
fn channels_share_downstream_endpoints_and_reach_the_regional_edge() {
    for seed in [0, 42, 731] {
        let atlas = RegionAtlas::new(seed);
        let downstream: BTreeMap<_, _> = atlas
            .rivers()
            .iter()
            .map(|river| (river.from, river))
            .collect();
        assert_eq!(downstream.len(), atlas.rivers().len());
        assert!(downstream.len() > 100);
        let edge_y = REGION_MIN_Y + REGION_HEIGHT - 1;
        let mut outlets = BTreeSet::new();
        for river in atlas.rivers() {
            assert!(river.to.y > river.from.y);
            assert!(atlas.sample(river.from).unwrap().water);
            assert!(atlas.sample(river.to).unwrap().water);
            if let Some(next) = downstream.get(&river.to) {
                assert!(next.width_m >= river.width_m);
            } else {
                assert_eq!(river.to.y, edge_y);
                outlets.insert(river.to);
            }
        }
        // Strict downstream order plus the endpoint check proves there are no
        // cycles or interior dead ends anywhere in the directed network.
        assert!(!outlets.is_empty());
    }
}
