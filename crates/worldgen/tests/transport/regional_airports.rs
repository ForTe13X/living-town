use std::collections::{BTreeSet, VecDeque};

use worldgen::{
    Feature, Point, Terrain,
    regional::{
        AirportSurface, AirportTerminal, AirportTier, RegionalWorld,
        SUBWAY_RAIL_REGION_GENERATOR_VERSION,
    },
};

fn reachable(region: &RegionalWorld, site: &AirportTerminal, from: Point) -> BTreeSet<Point> {
    let mut reached = BTreeSet::from([from]);
    let mut queue = VecDeque::from([from]);
    while let Some(point) = queue.pop_front() {
        for next in neighbours(point) {
            if !region.ground_detail_blocks_at(next)
                && matches!(site.surface(next), Some(AirportSurface::Terminal(cell)) if cell.walkable())
                && reached.insert(next)
            {
                queue.push_back(next);
            }
        }
    }
    reached
}

fn neighbours(point: Point) -> [Point; 4] {
    [[1, 0], [-1, 0], [0, 1], [0, -1]].map(|[x, y]| Point::new(point.x + x, point.y + y))
}

#[test]
fn ordinary_counties_fit_airfields_without_consuming_retained_roads() {
    for seed in [42, 731] {
        let region = RegionalWorld::new(seed).unwrap();
        let old = RegionalWorld::with_version(seed, SUBWAY_RAIL_REGION_GENERATOR_VERSION).unwrap();
        assert!(old.airports().is_empty());
        assert!(region.airports().len() >= 2, "seed {seed}");
        for tier in [AirportTier::Municipal, AirportTier::Regional] {
            assert!(
                region.airports().iter().any(|site| site.tier == tier),
                "seed {seed}, {tier:?}"
            );
        }
        let mut municipalities = BTreeSet::new();
        for site in region.airports() {
            assert!(municipalities.insert(site.municipality));
            assert_eq!(site.public_walk.first(), Some(&site.road_join));
            assert_eq!(site.public_walk.last(), Some(&site.id));
            assert_eq!(region.tile(site.road_join), old.tile(site.road_join));
            assert_eq!(region.tile(site.road_join).terrain, Terrain::Road);
            assert!(
                site.public_walk
                    .windows(2)
                    .all(|pair| neighbours(pair[0]).contains(&pair[1]))
            );
            assert!(site.public_walk.iter().all(|&p| {
                let tile = region.tile(p);
                (tile.walkable() || (p == site.id && tile.feature == Some(Feature::Door)))
                    && !region.ground_detail_blocks_at(p)
            }));
            assert_eq!(region.building_id_at(site.id), Some(site.id));
            assert!(
                region
                    .buildings_in_chunk(site.id.chunk())
                    .contains(&site.terminal)
            );

            let (length, width) = site.tier.runway();
            let runway = site.runway;
            assert_eq!(runway.width_metres, width);
            assert_eq!(site.local(runway.start).x, -length / 2);
            assert_eq!(site.local(runway.end).x, length / 2 - 1);
            for spot in [runway.start, runway.end, site.stands[0]] {
                assert_eq!(old.tile(spot).terrain, Terrain::Grass);
                assert_eq!(region.tile(spot).terrain, Terrain::Pavement);
                assert!(region.ground_detail_blocks_at(spot));
                assert_eq!(
                    region.chunk(spot.chunk()).tile(spot),
                    Some(region.tile(spot))
                );
            }
            assert!(
                site.stands
                    .iter()
                    .all(|&p| site.surface(p) == Some(AirportSurface::Apron))
            );
            let deck = reachable(&region, site, site.id);
            let arrived = reachable(&region, site, site.arrival);
            for contact in [site.check_in, site.gate, site.claim] {
                assert!(deck.contains(&contact.stand));
                assert!(region.ground_detail_blocks_at(contact.point));
                assert!(!region.ground_detail_blocks_at(contact.stand));
            }
            assert!(arrived.contains(&site.claim.stand) && arrived.contains(&site.id));
            println!(
                "seed {seed}: {:?}, terminal {:?}, road {:?}, runway {length} by {width}",
                site.tier, site.id, site.road_join
            );
        }
    }
}
