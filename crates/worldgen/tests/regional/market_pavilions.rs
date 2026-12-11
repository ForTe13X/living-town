use std::collections::{BTreeMap, BTreeSet, VecDeque};

use worldgen::{
    CourtKind, Feature, Point, Terrain,
    region::SettlementKind,
    regional::{
        LIVESTOCK_FARM_REGION_GENERATOR_VERSION, MARKET_PAVILION_REGION_GENERATOR_VERSION,
        MarketPavilion, MarketPavilionKind, MarketPavilionTile, MarketStallKind, RegionalWorld,
    },
};

#[test]
fn ordinary_market_pavilions_keep_public_and_vendor_paths_across_chunks() {
    let mut compact = 0;
    let mut extended = 0;
    let mut rejected = 0;
    let mut seam_spans = 0;
    for seed in [42, 731, 83_557] {
        let world = RegionalWorld::with_version(seed, MARKET_PAVILION_REGION_GENERATOR_VERSION)
            .expect("market generation");
        let earlier = RegionalWorld::with_version(seed, LIVESTOCK_FARM_REGION_GENERATOR_VERSION)
            .expect("earlier generation");
        assert!(earlier.market_pavilions().is_empty());
        assert_eq!(world.public_courts(), earlier.public_courts());
        let mut seed_compact = 0;
        let mut seed_extended = 0;
        let mut seed_rejected = 0;
        let mut seed_seams = 0;
        let mut cells = 0;
        let mut stalls = 0;
        let mut settlements = BTreeMap::<_, Vec<Point>>::new();
        for court in world.public_courts() {
            let Some(site) = world.market_pavilion(court.id) else {
                for (point, _) in court.tiles() {
                    assert_eq!(world.tile(point), earlier.tile(point));
                }
                seed_rejected += usize::from(court.kind == CourtKind::Market);
                continue;
            };
            assert_eq!(&site.court, court);
            assert_eq!(court.kind, CourtKind::Market);
            let anchor = world.atlas().sample(court.id).unwrap().settlement.unwrap();
            let installed = settlements.entry((anchor.kind, anchor.id)).or_default();
            let (limit, spacing): (usize, i64) = match anchor.kind {
                SettlementKind::Village => unreachable!("markets require town streets"),
                SettlementKind::Town => (1, 0),
                SettlementKind::Regional => (2, 280),
                SettlementKind::Metro => (12, 450),
            };
            assert!(installed.len() < limit);
            for other in installed.iter() {
                let dx = i64::from(court.id.x) - i64::from(other.x);
                let dy = i64::from(court.id.y) - i64::from(other.y);
                assert!(dx.pow(2) + dy.pow(2) >= spacing.pow(2));
            }
            installed.push(court.id);
            fit_is_supported(&world, &earlier, site);
            working_routes(site);
            let chunks: BTreeSet<_> = site.tiles().map(|(point, _)| point.chunk()).collect();
            seed_seams += usize::from(chunks.len() > 1);
            for coord in chunks {
                assert!(
                    world
                        .market_pavilions_in_chunk(coord)
                        .any(|plan| plan == site)
                );
                assert_eq!(
                    world.buildings_in_chunk(coord),
                    earlier.buildings_in_chunk(coord)
                );
                let chunk = world.chunk(coord);
                for (point, role) in site.tiles().filter(|(point, _)| point.chunk() == coord) {
                    let tile = world.tile(point);
                    assert_eq!(chunk.tile(point), Some(tile));
                    assert_eq!(world.market_pavilion_at(point), Some(site));
                    assert_eq!(tile.walkable(), !role.solid());
                    assert_eq!(tile.feature, role.solid().then_some(Feature::Wall));
                    cells += 1;
                }
            }
            stalls += site.stalls.len();
            match site.kind {
                MarketPavilionKind::Compact => seed_compact += 1,
                MarketPavilionKind::Extended => seed_extended += 1,
            }
        }
        assert!(seed_compact + seed_extended > 0, "seed {seed}");
        println!(
            "seed {seed}: {seed_compact} compact and {seed_extended} extended across {} settlements, {seed_rejected} inherited, {seed_seams} across chunk seams, {stalls} counters and {cells} projected cells",
            settlements.len()
        );
        compact += seed_compact;
        extended += seed_extended;
        rejected += seed_rejected;
        seam_spans += seed_seams;
    }
    assert!(compact > 0 && extended > 0 && rejected > 0 && seam_spans > 0);
}

fn fit_is_supported(world: &RegionalWorld, earlier: &RegionalWorld, site: &MarketPavilion) {
    let expects = match site.kind {
        MarketPavilionKind::Compact => (17, 9, 6),
        MarketPavilionKind::Extended => (21, 11, 8),
    };
    assert_eq!(
        (
            site.max.x - site.min.x,
            site.max.y - site.min.y,
            site.stalls.len()
        ),
        expects
    );
    assert_eq!(site.posts.len(), 6);
    assert_eq!(site.tiles().count(), site.court.tiles().count());
    for (point, role) in site.tiles() {
        let inherited = earlier.tile(point);
        assert!(world.building_id_at(point).is_none());
        assert!(site.court.tile(point).is_some());
        assert!(matches!(
            inherited.terrain,
            Terrain::Pavement | Terrain::Grass
        ));
        if site.contains_roof(point) {
            let sample = world.atlas().sample(point).unwrap();
            assert!(!sample.water);
            assert_eq!(sample.elevation_m, site.deck_elevation_m);
        }
        if role == MarketPavilionTile::Post {
            assert!(site.posts.contains(&point));
            assert!(point.y == site.min.y || point.y == site.max.y - 1);
        }
    }
}

fn working_routes(site: &MarketPavilion) {
    let [west, east] = site.court.entrances;
    for x in west.x..=east.x {
        for offset in -1..=1 {
            assert_eq!(
                site.tile(Point::new(x, west.y + offset)),
                Some(MarketPavilionTile::Walk)
            );
        }
    }
    let customer_half_width = match site.kind {
        MarketPavilionKind::Compact => 1,
        MarketPavilionKind::Extended => 2,
    };
    for x in site.min.x..site.max.x {
        for offset in -customer_half_width..=customer_half_width {
            assert_eq!(
                site.tile(Point::new(x, west.y + offset)),
                Some(MarketPavilionTile::Walk)
            );
        }
    }
    let mut open: BTreeSet<_> = site
        .tiles()
        .filter_map(|(point, role)| (!role.solid()).then_some(point))
        .collect();
    assert!(open.remove(&west));
    let mut pending = VecDeque::from([west]);
    while let Some(at) = pending.pop_front() {
        for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let next = Point::new(at.x + dx, at.y + dy);
            if open.remove(&next) {
                pending.push_back(next);
            }
        }
    }
    assert!(open.is_empty());
    let mut fronts = BTreeSet::new();
    for stall in &site.stalls {
        assert_eq!(site.stall_at(stall.point), Some(stall));
        assert_eq!(site.stall_at(stall.stand), Some(stall));
        assert_eq!(site.stall_at(stall.back), None);
        assert_eq!(site.tile(stall.stand), Some(MarketPavilionTile::Walk));
        let facing_y = if stall.facing == 0 { -1 } else { 1 };
        assert_eq!(
            stall.stand,
            Point::new(stall.point.x, stall.point.y + facing_y)
        );
        assert_eq!(
            stall.back,
            Point::new(stall.point.x, stall.point.y - facing_y)
        );
        assert!(matches!(stall.facing, 0 | 2));
        for x in site.min.x..site.max.x {
            assert_eq!(
                site.tile(Point::new(x, stall.back.y)),
                Some(MarketPavilionTile::Walk)
            );
        }
        for point in stall.front() {
            assert!(fronts.insert(point));
            assert_eq!(site.stall_front_at(point), Some(stall));
            assert_eq!(site.tile(point), Some(MarketPavilionTile::Stall));
        }
    }
    for kind in [
        MarketStallKind::Produce,
        MarketStallKind::Pantry,
        MarketStallKind::Craft,
    ] {
        assert!(
            site.stalls
                .iter()
                .filter(|stall| stall.kind == kind)
                .count()
                >= 2
        );
    }
}
