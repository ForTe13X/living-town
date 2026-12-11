use std::{cmp::Reverse, collections::BTreeSet};

use crate::{ChunkCoord, Point, Terrain};

use super::{
    DOWNTOWN_RADIUS_METRES, DOWNTOWN_REGION_GENERATOR_VERSION, RegionalWorld, SettlementKind,
    SurveyRoute, distance_squared,
};

const APPROACH_PROBE_METRES: usize = 48;
const INNER_ROUTE_LIMIT: usize = 420;
const AFTER_DISTRICT_METRES: usize = 288;

pub(super) fn route(world: &RegionalWorld) -> Option<SurveyRoute> {
    if world.version() < DOWNTOWN_REGION_GENERATOR_VERSION {
        return None;
    }
    let roads = world.stitched.as_ref()?;
    let metro = world
        .atlas
        .settlements()
        .iter()
        .find(|metro| metro.kind == SettlementKind::Metro)?;
    let radius_squared = i64::from(DOWNTOWN_RADIUS_METRES).pow(2);
    let prefix = 2 * DOWNTOWN_RADIUS_METRES as usize + AFTER_DISTRICT_METRES + 1;
    let mut best = None;
    for link in world.atlas.roads() {
        let other = if link.from == metro.id {
            link.to
        } else if link.to == metro.id {
            link.from
        } else {
            continue;
        };
        let Some(path) = roads.route(metro.id, other, prefix) else {
            continue;
        };
        let Some(edge) = path
            .iter()
            .position(|&point| distance_squared(point, metro.center) > radius_squared)
        else {
            continue;
        };
        let end = edge + AFTER_DISTRICT_METRES;
        if end >= path.len() {
            continue;
        }
        let Some((start, skyline)) = (0..edge.min(INNER_ROUTE_LIMIT))
            .step_by(APPROACH_PROBE_METRES)
            .filter(|&index| world.tile(path[index]).terrain == Terrain::Road)
            .map(|index| (index, nearby_tower_score(world, path[index])))
            .filter(|&(_, (count, _))| count > 0)
            .max_by_key(|&(index, score)| (score, Reverse(index)))
        else {
            continue;
        };
        let rank = (skyline, Reverse(start), Reverse(other));
        if best.as_ref().is_some_and(|(previous, _)| *previous >= rank) {
            continue;
        }
        let bridge = path[start..=end]
            .iter()
            .copied()
            .find(|&point| world.tile(point).terrain == Terrain::Bridge);
        best = Some((
            rank,
            SurveyRoute {
                start: path[start],
                end: path[end],
                edge: path[edge],
                bridge,
                points: path[start..=end].to_vec(),
                label: format!("Metro {} downtown to mid-rise neighborhoods", metro.id),
                settlement: metro.id,
            },
        ));
    }
    best.map(|(_, route)| route)
}

fn nearby_tower_score(world: &RegionalWorld, point: Point) -> (usize, usize) {
    let center = point.chunk();
    let mut seen = BTreeSet::new();
    let mut floors = 0;
    for y in center.y - 1..=center.y + 1 {
        for x in center.x - 1..=center.x + 1 {
            for plan in world.buildings_in_chunk(ChunkCoord::new(x, y)) {
                if plan.storeys >= 7 && seen.insert(plan.id) {
                    floors += usize::from(plan.storeys);
                }
            }
        }
    }
    (seen.len(), floors)
}
