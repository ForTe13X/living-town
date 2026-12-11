use std::collections::HashMap;
#[cfg(feature = "legacy-worldgen")]
use worldgen::Feature;
#[cfg(feature = "legacy-worldgen")]
use worldgen::regional::{LEGACY_REGION_GENERATOR_VERSION, REGION_GENERATOR_VERSION};
use worldgen::{
    Point, Terrain,
    region::{LandUse, SettlementKind},
    regional::{JourneyStop, RegionalWorld},
};

#[test]
fn both_ends_of_every_atlas_link_connect_to_projected_streets() {
    for seed in [42, 731, 20261117] {
        let world = RegionalWorld::new(seed).unwrap();
        let sites: HashMap<_, _> = world
            .atlas()
            .settlements()
            .iter()
            .map(|site| (site.id, site.center))
            .collect();
        for link in world.atlas().roads() {
            let route = world.road_link_route(link.from, link.to).unwrap();
            assert_eq!(route.first(), Some(&sites[&link.from]));
            assert_eq!(route.last(), Some(&sites[&link.to]));
            assert!(route.windows(2).all(|pair| cardinal(pair[0], pair[1])));
            let approaches = route
                .iter()
                .take(800)
                .chain(route.iter().rev().take(800))
                .step_by(5);
            let trunk = route.iter().skip(800).step_by(1031);
            for &point in approaches.chain(trunk) {
                assert!(
                    drivable(world.tile(point).terrain),
                    "seed {seed} link {}-{} at {point:?}",
                    link.from,
                    link.to
                );
            }
        }
    }
}

#[test]
fn survey_runs_from_town_to_fields_and_through_a_bridge() {
    for seed in [42, 731, 20261117] {
        let world = RegionalWorld::new(seed).unwrap();
        let tour = world.survey_route().unwrap();
        assert_eq!(world.survey_route(), Some(tour.clone()));
        assert_eq!(tour.points.first(), Some(&tour.start));
        assert_eq!(tour.points.last(), Some(&tour.end));
        assert!(
            tour.points
                .windows(2)
                .all(|pair| cardinal(pair[0], pair[1]))
        );
        assert!((801..=3_201).contains(&tour.points.len()));
        let start = world
            .atlas()
            .sample(tour.start)
            .unwrap()
            .settlement
            .unwrap();
        assert_eq!(start.id, tour.settlement);
        assert!(matches!(
            start.kind,
            SettlementKind::Town | SettlementKind::Village
        ));
        assert_eq!(world.atlas().sample(tour.edge).unwrap().settlement, None);
        assert_eq!(world.atlas().sample(tour.end).unwrap().settlement, None);
        let bridge = tour.bridge.expect("survey through a river crossing");
        assert_eq!(world.tile(bridge).terrain, Terrain::Bridge);
        let edge = tour
            .points
            .iter()
            .position(|&point| point == tour.edge)
            .unwrap();
        assert!(
            tour.points[edge..].iter().any(|&point| {
                world.atlas().sample(point).unwrap().land_use == LandUse::Cropland
            })
        );
        let mut chunk = world.chunk(tour.start.chunk());
        for point in tour.points {
            if point.chunk() != chunk.coord {
                chunk = world.chunk(point.chunk());
            }
            let tile = chunk.tile(point).unwrap();
            assert_eq!(tile, world.tile(point));
            assert!(drivable(tile.terrain));
            assert!(tile.walkable());
        }
    }
}

#[test]
fn downtown_survey_starts_near_towers_and_has_a_continuous_road_exit() {
    let world = RegionalWorld::new(731).unwrap();
    let route = world.downtown_survey_route().expect("downtown road survey");
    assert_eq!(route.points.first(), Some(&route.start));
    assert_eq!(route.points.last(), Some(&route.end));
    assert!(route.points.contains(&route.edge));
    assert!(route.points.len() > 900);
    assert!(
        route
            .points
            .windows(2)
            .all(|pair| cardinal(pair[0], pair[1]))
    );
    assert!(
        route
            .points
            .iter()
            .all(|&point| drivable(world.tile(point).terrain))
    );
}

#[test]
fn regional_journey_returns_from_the_apron_to_the_same_continuous_atlas_link() {
    for seed in [42, 731, 20261117] {
        let world = RegionalWorld::new(seed).unwrap();
        let journey = world
            .regional_journey()
            .expect("connected regional journey");
        let [from, to] = journey.settlements;
        let link = world
            .atlas()
            .roads()
            .iter()
            .find(|link| (link.from, link.to) == (from, to) || (link.from, link.to) == (to, from))
            .unwrap();
        // Corner ties are direction-sensitive. Reverse the already rasterized
        // atlas link when the journey travels toward its original departure.
        let mut road = world.road_link_route(link.from, link.to).unwrap();
        if link.from != from {
            road.reverse();
        }
        let path = &journey.route.points;
        let marker = |kind| {
            journey
                .waypoints
                .iter()
                .find(|waypoint| waypoint.kind == kind)
                .unwrap()
                .index
        };
        assert_eq!(journey.waypoints.len(), 6);
        assert!(
            journey
                .waypoints
                .windows(2)
                .all(|pair| pair[0].index < pair[1].index)
        );
        assert_eq!(marker(JourneyStop::Departure), 0);
        assert_eq!(marker(JourneyStop::Arrival), path.len() - 1);
        assert_eq!(path.first(), road.first());
        assert_eq!(path.last(), road.last());
        assert_ne!(path.first(), path.last());
        assert!(path.windows(2).all(|pair| cardinal(pair[0], pair[1])));
        assert!(
            path.iter()
                .all(|&point| drivable(world.tile(point).terrain))
        );

        let junction = marker(JourneyStop::Gateway);
        let apron = marker(JourneyStop::Apron);
        let rejoin = apron + (apron - junction);
        let industry = world
            .industrial_sites()
            .iter()
            .find(|site| site.apron == path[apron])
            .unwrap();
        assert!(path[junction..=apron].contains(&industry.access));
        assert!(
            path[junction..=apron]
                .iter()
                .rev()
                .eq(&path[apron..=rejoin])
        );
        assert!(
            path[..=junction].iter().eq(&road[..=junction]),
            "seed {seed} approach"
        );
        assert!(
            path[rejoin + 1..].iter().eq(&road[junction + 1..]),
            "seed {seed} rejoined link"
        );

        let bridge = path[marker(JourneyStop::Bridge)];
        assert_eq!(world.tile(bridge).terrain, Terrain::Bridge);
        assert!(world.atlas().sample(bridge).unwrap().water);
        let fields = path[marker(JourneyStop::Fields)];
        assert!((-20..=20).any(|dy| {
            (-20..=20).any(|dx| {
                world.tile(Point::new(fields.x + dx, fields.y + dy)).terrain == Terrain::Field
            })
        }));
        eprintln!(
            "seed {seed}: {} m from {from} to {to}, {} m apron detour",
            path.len() - 1,
            (apron - junction) * 2
        );
    }
}

#[test]
#[cfg(feature = "legacy-worldgen")]
fn archived_version_keeps_the_seed_731_objective_coordinates() {
    let archived = RegionalWorld::with_version(731, LEGACY_REGION_GENERATOR_VERSION).unwrap();
    assert_eq!(archived.version(), LEGACY_REGION_GENERATOR_VERSION);
    assert_eq!(archived.spawn(), Point::new(53_858, -206_329));
    assert_eq!(archived.first_outpost(), Point::new(53_871, -206_335));
    assert_eq!(archived.supply(), Point::new(53_872, -206_349));
    assert_eq!(archived.relay(), Point::new(53_980, -206_329));
    assert_eq!(
        archived.tile(archived.first_outpost()).feature,
        Some(Feature::Door)
    );
    assert_eq!(
        archived.tile(archived.supply()).feature,
        Some(Feature::Supply)
    );
    assert_eq!(
        archived.tile(archived.relay()).feature,
        Some(Feature::Relay)
    );
    assert_eq!(archived.survey_route(), None);
    assert_eq!(
        RegionalWorld::new(731).unwrap().version(),
        REGION_GENERATOR_VERSION
    );
    assert!(RegionalWorld::with_version(731, u32::MAX).is_none());
}

#[test]
#[ignore = "full atlas road-surface audit; run explicitly in release mode"]
fn every_atlas_link_tile_is_drivable() {
    for seed in [42, 731, 20261117] {
        let world = RegionalWorld::new(seed).unwrap();
        let mut checked = 0usize;
        for link in world.atlas().roads() {
            let route = world.road_link_route(link.from, link.to).unwrap();
            for point in route {
                assert!(
                    drivable(world.tile(point).terrain),
                    "seed {seed} link {}-{} at {point:?}",
                    link.from,
                    link.to
                );
                checked += 1;
            }
        }
        eprintln!(
            "seed {seed}: {checked} road and bridge tiles across {} links",
            world.atlas().roads().len()
        );
    }
}

fn cardinal(a: Point, b: Point) -> bool {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y) == 1
}

fn drivable(terrain: Terrain) -> bool {
    matches!(terrain, Terrain::Road | Terrain::Bridge)
}
