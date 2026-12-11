//! An on-demand survey of the transition from a metro's core to its suburbs.

use rustc_hash::FxHashSet;
use std::cmp::Reverse;

use crate::{BuildingKind, ChunkCoord, Point, region::LandUse};

use super::{RegionalWorld, Settlement, SettlementKind, SurveyRoute, distance_squared};

const CORE_DEPTH: i32 = 420;
const SUBURB_DEPTH: i32 = 480;
const MAX_SIDE_METRES: usize = 1_050;
const CAMERA_SPACING: usize = 128;
const CAMERA_PROBES: usize = 4;

pub(super) fn metro_survey(world: &RegionalWorld) -> Option<SurveyRoute> {
    let roads = world.stitched.as_ref()?;
    let metro = world
        .atlas
        .settlements()
        .iter()
        .find(|place| place.kind == SettlementKind::Metro)?;
    // A cardinal raster can need two steps per radial metre around bends.
    // Only materialize the beginning of each outbound link.
    let prefix_limit = (2 * (metro.radius / 3)) as usize + 2 * MAX_SIDE_METRES + 1;
    world
        .atlas
        .roads()
        .iter()
        .filter_map(|link| {
            if link.from == metro.id {
                Some(link.to)
            } else if link.to == metro.id {
                Some(link.from)
            } else {
                None
            }
        })
        .filter_map(|target| {
            let points = roads.route(metro.id, target, prefix_limit)?;
            let (rank, route) = crossing(world, *metro, &points)?;
            Some(((rank, Reverse(target)), route))
        })
        .max_by_key(|(rank, _)| *rank)
        .map(|(_, route)| route)
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    both_forms_visible: bool,
    apartments: usize,
    storey_difference: usize,
    suburban_houses: usize,
    length: Reverse<usize>,
}

fn crossing(
    world: &RegionalWorld,
    metro: Settlement,
    points: &[Point],
) -> Option<(Rank, SurveyRoute)> {
    let core = metro.radius / 3;
    let radial = |point| distance_squared(point, metro.center);
    let core_squared = i64::from(core).pow(2);
    let exit = points
        .iter()
        .position(|&point| radial(point) > core_squared)?;
    let lo = exit.saturating_sub(MAX_SIDE_METRES);
    let hi = (exit + MAX_SIDE_METRES).min(points.len() - 1);
    let land = |point| {
        let sample = world.atlas.sample(point)?;
        (sample.settlement?.id == metro.id).then_some(sample.land_use)
    };
    let types: Vec<_> = points[lo..=hi].iter().copied().map(land).collect();
    let at = |i: usize| types[i - lo];
    let urban = (lo..exit)
        .rev()
        .take_while(|&i| matches!(at(i), Some(LandUse::Urban | LandUse::Water)));
    let suburban = (exit..=hi).take_while(|&i| {
        radial(points[i]) > core_squared
            && matches!(at(i), Some(LandUse::Suburban | LandUse::Water))
    });
    let edge = suburban
        .clone()
        .find(|&i| at(i) == Some(LandUse::Suburban))?;

    let inward = i64::from(core - CORE_DEPTH).pow(2);
    let outward = i64::from(core + SUBURB_DEPTH).pow(2);
    let (start, core_form) = urban
        .filter(|&i| radial(points[i]) <= inward && at(i) == Some(LandUse::Urban))
        .step_by(CAMERA_SPACING)
        .take(CAMERA_PROBES)
        .map(|i| (i, camera_form(world, points[i])))
        .max_by_key(|&(i, form)| (form.apartments, form.storeys, i))?;
    let (end, suburb_form) = suburban
        .filter(|&i| radial(points[i]) >= outward && at(i) == Some(LandUse::Suburban))
        .step_by(CAMERA_SPACING)
        .take(CAMERA_PROBES)
        .map(|i| (i, camera_form(world, points[i])))
        .max_by_key(|&(i, form)| (form.houses, Reverse(form.storeys), Reverse(i)))?;

    let bridge = (start..=end)
        .find(|&i| at(i) == Some(LandUse::Water))
        .map(|first| {
            let length = (first..=end)
                .take_while(|&i| at(i) == Some(LandUse::Water))
                .count();
            points[first + length / 2]
        });
    let rank = Rank {
        both_forms_visible: core_form.apartments > 0 && suburb_form.houses > 0,
        apartments: core_form.apartments,
        storey_difference: core_form.storeys.saturating_sub(suburb_form.storeys),
        suburban_houses: suburb_form.houses,
        length: Reverse(end - start),
    };
    let route = SurveyRoute {
        start: points[start],
        edge: points[edge],
        end: points[end],
        points: points[start..=end].to_vec(),
        label: format!("Metro {} core to suburb", metro.id),
        settlement: metro.id,
        bridge,
    };
    Some((rank, route))
}

#[derive(Default, Clone, Copy)]
struct CameraForm {
    apartments: usize,
    houses: usize,
    storeys: usize,
}

fn camera_form(world: &RegionalWorld, point: Point) -> CameraForm {
    let center = point.chunk();
    let mut seen = FxHashSet::default();
    let mut form = CameraForm::default();
    // Count finished plans once in the camera chunk and its immediate neighbours.
    for y in center.y - 1..=center.y + 1 {
        for x in center.x - 1..=center.x + 1 {
            for plan in world.buildings_in_chunk(ChunkCoord::new(x, y)) {
                if seen.insert(plan.id) {
                    form.apartments += usize::from(plan.kind == BuildingKind::Apartment);
                    form.houses += usize::from(plan.kind == BuildingKind::House);
                    form.storeys += usize::from(plan.storeys);
                }
            }
        }
    }
    form
}

#[cfg(test)]
mod tests {
    use rustc_hash::FxHashMap;

    use crate::Terrain;

    use super::*;

    #[test]
    fn seeded_metro_surveys_follow_exact_streamed_roads_between_distinct_forms() {
        for seed in [42, 731, 20_261_117] {
            let world = RegionalWorld::new(seed).unwrap();
            let route = metro_survey(&world).expect("metro survey");
            assert_eq!(metro_survey(&world), Some(route.clone()));
            let metro = world
                .atlas()
                .settlements()
                .iter()
                .find(|site| site.id == route.settlement)
                .unwrap();
            assert_eq!(metro.kind, SettlementKind::Metro);
            let core = metro.radius / 3;
            assert_eq!(route.points.first(), Some(&route.start));
            assert_eq!(route.points.last(), Some(&route.end));
            assert!((900..=2_100).contains(&(route.points.len() - 1)));
            assert!(distance_squared(route.start, metro.center) <= i64::from(core - 400).pow(2));
            assert!(distance_squared(route.end, metro.center) >= i64::from(core + 450).pow(2));
            assert!(
                route
                    .points
                    .windows(2)
                    .all(|p| p[0].x.abs_diff(p[1].x) + p[0].y.abs_diff(p[1].y) == 1)
            );

            let mut chunks = FxHashMap::default();
            let mut first_suburb = None;
            for &point in &route.points {
                let sample = world.atlas().sample(point).unwrap();
                assert_eq!(sample.settlement.unwrap().id, metro.id);
                if sample.land_use == LandUse::Suburban {
                    first_suburb.get_or_insert(point);
                } else if sample.land_use != LandUse::Water {
                    assert_eq!(sample.land_use, LandUse::Urban);
                    assert!(first_suburb.is_none());
                }
                let tile = chunks
                    .entry(point.chunk())
                    .or_insert_with(|| world.chunk(point.chunk()))
                    .tile(point)
                    .unwrap();
                let expected = if sample.water {
                    Terrain::Bridge
                } else {
                    Terrain::Road
                };
                assert_eq!(
                    tile.terrain, expected,
                    "streamed route on seed {seed} at {point:?}"
                );
                assert!(tile.walkable());
                assert_eq!(tile, world.tile(point));
            }
            assert_eq!(first_suburb, Some(route.edge));
            assert_eq!(
                world.atlas().sample(route.start).unwrap().land_use,
                LandUse::Urban
            );
            assert_eq!(
                world.atlas().sample(route.end).unwrap().land_use,
                LandUse::Suburban
            );
            if let Some(bridge) = route.bridge {
                assert_eq!(world.tile(bridge).terrain, Terrain::Bridge);
            }
            let core_form = camera_form(&world, route.start);
            let suburb_form = camera_form(&world, route.end);
            assert!(
                core_form.apartments > suburb_form.apartments
                    && suburb_form.houses > core_form.houses
                    && core_form.storeys > suburb_form.storeys,
                "seed {seed}: core has {} apartments, {} houses and {} storeys, suburb has {} apartments, {} houses and {} storeys",
                core_form.apartments,
                core_form.houses,
                core_form.storeys,
                suburb_form.apartments,
                suburb_form.houses,
                suburb_form.storeys,
            );
            eprintln!(
                "{seed}: {} (start {:?}, transition {:?}, end {:?}, {}m, {} core apartments, {} suburban houses)",
                route.label,
                route.start,
                route.edge,
                route.end,
                route.points.len() - 1,
                core_form.apartments,
                suburb_form.houses
            );
        }
    }
}
