use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
};

use crate::{Point, Terrain};

use super::super::{IndustrialSite, IndustryTile, RegionalWorld, compound_grocery::distance};

pub(super) const MAX_METRES: u32 = 24_000;
const MAX_VISITS: usize = 240_000;
const DIRECTIONS: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

/// Reuse the existing yard approach until the vehicle reaches the public road.
pub(super) fn factory_exit(
    world: &RegionalWorld,
    factory: &IndustrialSite,
    incoming: &[Point],
) -> Option<Vec<Point>> {
    let mut exit = Vec::new();
    for &point in incoming.iter().rev() {
        let tile = world.tile(point);
        if tile.feature.is_some() {
            return None;
        }
        match factory.tile(point) {
            Some(IndustryTile::Drive | IndustryTile::Yard) => exit.push(point),
            None if tile.terrain == Terrain::Road => {
                exit.push(point);
                return super::super::feed_mills::site::valid_grade(world, &exit).then_some(exit);
            }
            _ => return None,
        }
    }
    None
}

pub(super) fn connect(world: &RegionalWorld, exit: &[Point], inlet: Point) -> Option<Vec<Point>> {
    let start = *exit.last()?;
    let shortest = distance(start, inlet);
    let max_distance = shortest
        .saturating_mul(3)
        .saturating_add(4_000)
        .min(MAX_METRES.saturating_sub(exit.len().saturating_sub(1) as u32));
    let mut grades = HashMap::<Point, Option<u16>>::new();
    let mut grade = |point: Point| {
        *grades.entry(point).or_insert_with(|| {
            let tile = world.tile(point);
            if tile.feature.is_some() || !matches!(tile.terrain, Terrain::Road | Terrain::Bridge) {
                return None;
            }
            let land = world.atlas().sample(point)?;
            (!land.water || tile.terrain == Terrain::Bridge).then_some(land.elevation_m)
        })
    };
    grade(inlet)?;

    let mut pending = BinaryHeap::from([Reverse((shortest, Reverse(0u32), start))]);
    let mut parents = HashMap::from([(start, (0, start))]);
    let mut visited = 0;
    while let Some(Reverse((_, Reverse(spent), point))) = pending.pop() {
        if spent != parents[&point].0 {
            continue;
        }
        if point == inlet {
            let mut road = Vec::new();
            let mut current = inlet;
            while current != start {
                road.push(current);
                current = parents[&current].1;
            }
            road.reverse();
            let mut route = exit.to_vec();
            route.extend(road);
            return Some(route);
        }
        visited += 1;
        if visited == MAX_VISITS {
            return None;
        }
        let height = grade(point)?;
        let step = spent + 1;
        for [dx, dy] in DIRECTIONS {
            let next = Point::new(point.x + dx, point.y + dy);
            let estimate = step.saturating_add(distance(next, inlet));
            if !next.in_bounds()
                || estimate > max_distance
                || parents.get(&next).is_some_and(|&(old, _)| old <= step)
                || grade(next).is_none_or(|other| other.abs_diff(height) > 1)
            {
                continue;
            }
            parents.insert(next, (step, point));
            // Follow a longer partial route when the total estimates tie. Wide
            // regional roads otherwise exhaust the search over equivalent lanes.
            pending.push(Reverse((estimate, Reverse(step), next)));
        }
    }
    None
}
