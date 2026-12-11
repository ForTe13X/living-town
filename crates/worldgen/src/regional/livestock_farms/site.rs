use std::collections::BTreeMap;

use crate::{Point, Terrain, region::LandUse, sample};

pub(super) use super::super::feed_mills::site::{Frame, append_line, project};
use super::super::{
    FeedMill, RegionalWorld,
    feed_mills::site::{deliver, retained_road, road_edge, truck_path, valid_grade},
    roads::Leg,
};
use super::{
    LivestockAtlas, LivestockFarm, LivestockHandling, LivestockTier, LivestockTile, building,
};

const ROLL: u64 = 0x85da_2710_5ebe_659d;
const ROAD_PROBES: [i32; 14] = [
    81, -81, 111, -111, 149, -149, 199, -199, 252, -252, 310, -310, 380, -380,
];

#[derive(Clone, Copy)]
pub(super) struct Profile {
    tier: LivestockTier,
    lane: i32,
    turn: i32,
    pub(super) half: i32,
    pub(super) rows: i32,
    pub(super) pen_depth: i32,
    pub(super) height: u8,
    pub(super) feed: u16,
    pub(super) feeder: u16,
    pub(super) drinker: u16,
    pub(super) herd: u8,
}

const COMPACT: Profile = Profile {
    tier: LivestockTier::Compact,
    lane: 15,
    turn: 8,
    half: 8,
    rows: 2,
    pen_depth: 7,
    height: 4,
    feed: 64,
    feeder: 8,
    drinker: 12,
    herd: 4,
};

const COUNTY: Profile = Profile {
    tier: LivestockTier::County,
    lane: 17,
    turn: 9,
    half: 9,
    rows: 4,
    pen_depth: 8,
    height: 5,
    feed: 112,
    feeder: 12,
    drinker: 18,
    herd: 6,
};

pub(super) fn fit(
    world: &RegionalWorld,
    accepted: &LivestockAtlas,
    source: &FeedMill,
    road: Leg,
) -> Option<(LivestockFarm, BTreeMap<Point, LivestockTile>)> {
    let roll = sample(world.seed(), ROLL, source.id.x, source.id.y);
    let profiles = if roll & 1 == 0 {
        [COUNTY, COMPACT]
    } else {
        [COMPACT, COUNTY]
    };
    for profile in profiles {
        for inward in [source.inward, source.inward.map(|axis| -axis)] {
            let adjacent = Frame {
                origin: source.exit,
                inward,
            };
            let centered = adjacent.local(source.id).x;
            for offset in ROAD_PROBES {
                let side = if roll & 2 == 0 { offset } else { -offset };
                let frame = adjacent.shift(centered + side);
                if let Some((mut plan, tiles)) =
                    fit_compound(world, accepted, source, frame, road, profile)
                    && let Some(route) = deliver(world, road, source.exit, plan.entrance)
                {
                    plan.delivery_route = route;
                    return Some((plan, tiles));
                }
            }
        }
    }
    None
}

fn fit_compound(
    world: &RegionalWorld,
    accepted: &LivestockAtlas,
    source: &FeedMill,
    frame: Frame,
    road: Leg,
    profile: Profile,
) -> Option<(LivestockFarm, BTreeMap<Point, LivestockTile>)> {
    let lane = profile.lane;
    let edge = |x| road_edge(world, frame, road, x);
    let [enter_y, exit_y, staff_y] = [edge(-lane)?, edge(lane)?, edge(0)?];
    let apron_start = edge(-lane - 2)?.max(edge(lane + 2)?) + 4;
    let front = apron_start + 5;
    let rear_lane = building::back(front, profile) + 8;
    let grade = world.atlas().sample(frame.at(0, front))?.elevation_m;
    for y in [apron_start, rear_lane + 2] {
        for x in [-lane - 2, 0, lane + 2] {
            if !clear(world, accepted, frame.at(x, y), grade) {
                return None;
            }
        }
    }

    let mut staff = vec![Point::new(0, staff_y)];
    append_line(&mut staff, Point::new(0, front + 1));
    let staff_route = project(frame, staff);
    let truck_route = truck_path(frame, lane, rear_lane, profile.turn, enter_y, exit_y);
    if !valid_grade(world, &staff_route) || !valid_grade(world, &truck_route) {
        return None;
    }
    let interior = building::Interior::fit(frame, front, profile)?;
    let entrance = *truck_route.first()?;
    let exit = *truck_route.last()?;
    let feed_y = frame.local(interior.feed_door).y;
    let load_y = frame.local(interior.handling_door).y;
    let feed_truck = frame.at(-lane, feed_y);
    let handling_truck = frame.at(lane, load_y);
    let feed_stop = truck_route.iter().position(|&p| p == feed_truck)?;
    let load_stop = truck_route.iter().position(|&p| p == handling_truck)?;
    if feed_stop == 0 || feed_stop >= load_stop || load_stop + 1 == truck_route.len() {
        return None;
    }

    let mut cells = BTreeMap::new();
    for y in apron_start..=rear_lane + 2 {
        for x in -lane - 2..=lane + 2 {
            cells.insert(frame.at(x, y), LivestockTile::Ground);
        }
    }
    // Keep the original pavement at both entries and stamp the turn envelope
    // across the farm pad, including a five-metre drive down each side.
    for &point in &truck_route {
        for y in -2i32..=2 {
            for x in -2i32..=2 {
                if x.abs() + y.abs() <= 2 {
                    let p = Point::new(point.x + x, point.y + y);
                    if frame.local(p).y >= apron_start || !retained_road(world, road, p) {
                        cells.insert(p, LivestockTile::Vehicle);
                    }
                }
            }
        }
    }

    let mut feed_apron = vec![Point::new(-lane + 3, feed_y)];
    append_line(&mut feed_apron, Point::new(-profile.half - 1, feed_y));
    let feed_apron = project(frame, feed_apron);
    let mut load_apron = vec![Point::new(profile.half + 1, load_y)];
    append_line(&mut load_apron, Point::new(lane - 3, load_y));
    let load_apron = project(frame, load_apron);
    for &point in staff_route.iter().chain(&feed_apron).chain(&load_apron) {
        if !retained_road(world, road, point)
            && cells.insert(point, LivestockTile::Staff) == Some(LivestockTile::Vehicle)
        {
            return None;
        }
    }
    for (point, role) in interior.cells {
        if !matches!(
            cells.insert(point, role),
            Some(LivestockTile::Ground | LivestockTile::Staff)
        ) {
            return None;
        }
    }

    let feed_route: Vec<_> = feed_apron.into_iter().chain(interior.feed_route).collect();
    let handling_route: Vec<_> = interior
        .handling_route
        .into_iter()
        .chain(load_apron)
        .collect();
    if cells
        .keys()
        .any(|&point| !clear(world, accepted, point, grade))
        || [&feed_route, &handling_route, &interior.aisle]
            .into_iter()
            .any(|route| !valid_grade(world, route))
    {
        return None;
    }
    let stand = *handling_route.last()?;
    Some((
        LivestockFarm {
            id: interior.plan.id,
            source: source.id,
            feed: interior.feed,
            feed_door: interior.feed_door,
            feed_truck,
            feed_route,
            delivery_route: Vec::new(),
            entrance,
            exit,
            truck_route,
            staff_route,
            aisle: interior.aisle,
            pens: interior.pens,
            fences: interior.fences,
            handling: Some(LivestockHandling {
                gate: interior.handling_gate,
                door: interior.handling_door,
                stand,
                truck: handling_truck,
                route: handling_route,
            }),
            building: interior.plan,
            volume: interior.volume,
            inward: frame.inward,
            tier: profile.tier,
        },
        cells,
    ))
}

fn clear(world: &RegionalWorld, accepted: &LivestockAtlas, point: Point, grade: u16) -> bool {
    let Some(land) = world.atlas().sample(point) else {
        return false;
    };
    if land.settlement.is_some()
        || land.elevation_m.abs_diff(grade) > 4
        || !matches!(land.land_use, LandUse::Cropland | LandUse::Pasture)
        || !world.atlas().is_dry_ground(point)
        || accepted.at(point).is_some()
        || world
            .farmsteads
            .as_ref()
            .is_some_and(|farms| farms.tile(point).is_some())
        || world.projected_site_tile(point, land.elevation_m).is_some()
    {
        return false;
    }
    let tile = world.tile(point);
    tile.feature.is_none() && matches!(tile.terrain, Terrain::Grass | Terrain::Field)
}
