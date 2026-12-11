use std::collections::{BTreeSet, HashSet};

use worldgen::{
    Point, Terrain,
    regional::{
        MARKET_PAVILION_REGION_GENERATOR_VERSION, MARKET_PORTER_REGION_GENERATOR_VERSION,
        MARKET_RECEIVING_REGION_GENERATOR_VERSION, MarketReceiving, MarketReceivingKind,
        MarketReceivingTile, MarketStallKind, PrimaryCrop, RegionalWorld,
    },
};

#[test]
fn market_annexes_fit_actual_streets_and_keep_public_market_paths() {
    let mut families = [0, 0];
    let mut seeded = 0;
    for seed in [42, 731, 83_557] {
        let old =
            RegionalWorld::with_version(seed, MARKET_PAVILION_REGION_GENERATOR_VERSION).unwrap();
        let world =
            RegionalWorld::with_version(seed, MARKET_RECEIVING_REGION_GENERATOR_VERSION).unwrap();
        assert!(old.market_receivers().is_empty());
        assert_eq!(world.market_pavilions(), old.market_pavilions());
        let mut occupied = BTreeSet::new();
        let mut plans = [0, 0];
        let mut samples = [None, None];
        let mut swept = 0;
        for site in world.market_receivers() {
            let kind = usize::from(site.kind == MarketReceivingKind::Extended);
            plans[kind] += 1;
            samples[kind].get_or_insert((
                site.court,
                site.source,
                site.vehicle_bay,
                site.cart_door,
            ));
            audit_site(&world, &old, site);
            swept += audit_swept_van(&world, &old, site);
            for (point, _) in site.tiles() {
                assert!(occupied.insert(point));
            }
        }
        seeded += usize::from(!occupied.is_empty());
        println!(
            "seed {seed}: compact {}, extended {}, {} tiles, {swept} van poses; samples {samples:?}",
            plans[0],
            plans[1],
            occupied.len()
        );
        families[0] += plans[0];
        families[1] += plans[1];
    }
    assert!(seeded >= 2);
    assert!(families.into_iter().all(|count| count > 0));
}

#[test]
fn staff_wash_fits_without_moving_receiving_routes_or_archived_tiles() {
    use MarketReceivingTile::{Floor, StaffWash, Wall};

    let mut plans = [false; 2];
    let mut orientations = [false; 4];
    for seed in [42, 731, 83_557] {
        let archived =
            RegionalWorld::with_version(seed, MARKET_RECEIVING_REGION_GENERATOR_VERSION).unwrap();
        let world =
            RegionalWorld::with_version(seed, MARKET_PORTER_REGION_GENERATOR_VERSION).unwrap();
        assert_eq!(
            world.market_receivers().len(),
            archived.market_receivers().len()
        );
        for site in world.market_receivers() {
            let previous = archived.market_receiving(site.court).unwrap();
            let wash = site.staff_wash.expect("staff alcove fits the signed plan");
            plans[usize::from(site.kind == MarketReceivingKind::Extended)] = true;
            orientations[usize::from(wash.facing)] = true;

            assert_eq!(previous.staff_wash, None);
            assert_eq!((site.min, site.max), (previous.min, previous.max));
            assert_eq!(site.receiving, previous.receiving);
            assert_eq!(site.sort, previous.sort);
            assert_eq!(site.reserve, previous.reserve);
            assert_eq!(site.truck_route, previous.truck_route);
            assert_eq!(site.cart_routes, previous.cart_routes);
            assert_eq!(site.tiles().count(), previous.tiles().count());
            for (point, role) in site.tiles() {
                if point == wash.point {
                    assert_eq!(role, StaffWash);
                    assert_eq!(previous.tile(point), Some(Floor));
                    assert!(archived.tile(point).walkable());
                    assert!(!world.tile(point).walkable());
                } else {
                    assert_eq!(previous.tile(point), Some(role));
                    assert_eq!(archived.tile(point), world.tile(point));
                }
            }
            let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(wash.facing)];
            assert_eq!(wash.stand, Point::new(wash.point.x + dx, wash.point.y + dy));
            assert_eq!(
                site.receiving.stand,
                Point::new(wash.stand.x + dx, wash.stand.y + dy)
            );
            assert_eq!(
                wash.backing,
                Point::new(wash.point.x - dx, wash.point.y - dy)
            );
            assert_eq!(site.tile(wash.backing), Some(Wall));
            assert_eq!(site.tile(wash.stand), Some(Floor));
            assert!(world.tile(wash.stand).walkable());
            assert!(site.cart_routes.iter().all(|route| {
                !route.path.contains(&wash.point) && !route.path.contains(&wash.stand)
            }));
            assert!(!site.truck_route.contains(&wash.point));
            assert!(!site.truck_route.contains(&wash.stand));
        }
    }
    assert_eq!(plans, [true, true]);
    assert_eq!(orientations, [true, false, true, false]);
}

fn audit_site(world: &RegionalWorld, old: &RegionalWorld, site: &MarketReceiving) {
    use MarketReceivingTile::*;
    let pavilion = world.market_pavilion(site.court).unwrap();
    let plots = world
        .farmsteads()
        .iter()
        .find(|farm| farm.id == site.source.farm)
        .unwrap();
    assert_eq!(
        world.primary_plot(*plots, PrimaryCrop::Orchard),
        Some(site.source)
    );
    assert_eq!(
        (plots.shed, plots.access),
        (site.source_shed, site.source_access)
    );
    assert!(world.atlas().county_road(site.source_access));
    assert_eq!(world.tile(site.source_access).terrain, Terrain::Road);
    assert!(distance(site.source_access, site.delivery_road) <= 36_000);
    assert_eq!(world.market_receiving(site.court), Some(site));
    let size = match site.kind {
        MarketReceivingKind::Compact => (6, 6),
        MarketReceivingKind::Extended => (8, 7),
    };
    assert_eq!((site.max.x - site.min.x, site.max.y - site.min.y), size);
    assert_eq!(site.tile(site.dock_door), Some(Door));
    assert_eq!(site.tile(site.cart_door), Some(Door));
    assert_ne!(site.dock_door, site.cart_door);
    if let Some(cooler) = site.cooler_door {
        assert_eq!(site.kind, MarketReceivingKind::Extended);
        assert_eq!(site.tile(cooler), Some(Door));
        assert_eq!(site.tile(site.reserve.stand), Some(ColdFloor));
        assert_eq!(cooler.y, site.reserve.stand.y);
        assert!(
            cooler.x.abs_diff(site.dock_door.x) < site.reserve.stand.x.abs_diff(site.dock_door.x)
        );
        for x in site.dock_door.x.min(site.cart_door.x)..=site.dock_door.x.max(site.cart_door.x) {
            assert!(world.tile(Point::new(x, cooler.y)).walkable());
        }
        for y in site.min.y..site.max.y {
            if y != cooler.y {
                assert_eq!(site.tile(Point::new(cooler.x, y)), Some(Wall));
            }
        }
    } else {
        assert_eq!(site.kind, MarketReceivingKind::Compact);
        assert_eq!(site.tile(site.reserve.stand), Some(Floor));
    }
    let mut stations = HashSet::new();
    for (station, role) in [
        (site.receiving, Receiving),
        (site.sort, Sort),
        (site.reserve, Reserve),
    ] {
        assert_eq!(site.tile(station.point), Some(role));
        assert!(stations.insert(station.point));
        assert!(matches!(site.tile(station.stand), Some(Floor | ColdFloor)));
        let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(station.facing)];
        assert_eq!(
            station.stand,
            Point::new(station.point.x + dx, station.point.y + dy)
        );
    }
    let mut verified = BTreeSet::new();
    for (point, role) in site.tiles() {
        assert_eq!(world.market_receiving_at(point), Some((site, role)));
        assert!(world.building_id_at(point).is_none());
        let original = old.tile(point);
        let fitted = world.tile(point);
        assert_eq!(fitted.walkable(), !role.blocks());
        if role == Vehicle || role == Crossing {
            assert_eq!(original, fitted);
        } else {
            assert_eq!(original.terrain, Terrain::Grass, "{point:?}");
            assert_eq!(fitted.terrain, Terrain::Pavement);
        }
        if verified.insert(point.chunk()) {
            let chunk = world.chunk(point.chunk());
            for (p, _) in site.tiles().filter(|(p, _)| p.chunk() == point.chunk()) {
                assert_eq!(chunk.tile(p), Some(world.tile(p)));
            }
            assert!(
                world
                    .market_receivers_in_chunk(point.chunk())
                    .any(|s| s == site)
            );
        }
    }
    for [a, b] in pavilion.court.entrances.windows(2).map(|p| [p[0], p[1]]) {
        for x in a.x..=b.x {
            for y in a.y - 1..=a.y + 1 {
                let point = Point::new(x, y);
                assert_eq!(world.tile(point), old.tile(point));
            }
        }
    }
    let mut endpoints = HashSet::new();
    for cart in &site.cart_routes {
        let stall = pavilion.stall_at(cart.stall).unwrap();
        assert_eq!(stall.kind, MarketStallKind::Produce);
        assert_eq!(cart.path.first().copied(), Some(site.reserve.stand));
        assert_eq!(cart.path.last().copied(), Some(stall.back));
        assert!(cart.path.contains(&site.cart_door));
        assert!(!cart.path.contains(&site.dock_door));
        assert!(endpoints.insert(cart.stall));
        assert!(cart.path.iter().all(|&p| world.tile(p).walkable()));
        assert!(cart.path.windows(2).all(|p| distance(p[0], p[1]) == 1));
        let crossing: Vec<_> = cart
            .path
            .iter()
            .filter(|&&p| site.tile(p) == Some(Crossing))
            .collect();
        if (site.cart_door.y - site.court.y).signum() != (stall.back.y - site.court.y).signum() {
            assert_eq!(crossing.len(), 3);
            assert!(crossing.windows(2).all(|p| p[0].x == p[1].x));
            assert!(crossing.iter().all(|&&p| !pavilion.contains_roof(p)));
        } else {
            assert!(crossing.is_empty());
        }
    }
    assert_eq!(
        endpoints.len(),
        pavilion
            .stalls
            .iter()
            .filter(|s| s.kind == MarketStallKind::Produce)
            .count()
    );
}

fn audit_swept_van(world: &RegionalWorld, old: &RegionalWorld, site: &MarketReceiving) -> usize {
    let start = site.truck_route[0];
    let last = *site.truck_route.last().unwrap();
    assert_eq!(start, site.delivery_road);
    assert_eq!(
        site.truck_route
            .iter()
            .filter(|&&p| p == site.vehicle_bay)
            .count(),
        1
    );
    assert!(
        site.truck_route
            .windows(2)
            .all(|p| distance(p[0], p[1]) == 1)
    );
    assert_eq!(start.x, last.x);
    let subdivisions = usize::try_from(distance(start, last)).unwrap() * 8;
    for sample in 0..=subdivisions {
        let cy =
            f64::from(start.y) + f64::from(last.y - start.y) * sample as f64 / subdivisions as f64;
        for x in start.x - 2..=start.x + 2 {
            for y in cy.floor() as i32 - 4..=cy.ceil() as i32 + 4 {
                if f64::from(x.abs_diff(start.x)) >= 0.95 + 0.25 + 0.5
                    || (f64::from(y) - cy).abs() >= 2.25 + 0.25 + 0.5
                {
                    continue;
                }
                let point = Point::new(x, y);
                assert_eq!(world.tile(point), old.tile(point));
                assert_eq!(world.tile(point).terrain, Terrain::Road);
                assert!(world.tile(point).feature.is_none());
            }
        }
    }
    subdivisions + 1
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}
