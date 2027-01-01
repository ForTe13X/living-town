//! Fit a direct public crossing between an occupied civic frontage and its transit stop.

use std::{cmp::Reverse, collections::BTreeSet};

use crate::{Point, Terrain};

use super::{RegionalWorld, TractTile, UrbanCrossing, UrbanDistrict, crossings};
use crate::regional::{BusLoop, BusStopKind, bus::WalkSurvey};

const WALK_LIMIT: usize = 120;
const MIN_SAVING: usize = 12;
const TURN_CLEARANCE: i32 = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CivicCrossingMarker {
    pub point: Point,
    /// Horizontal direction of the sign's readable face.
    pub facing: [i32; 2],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CivicWalkChange {
    pub before_metres: usize,
    pub after_metres: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CivicPedestrianCrossing {
    pub crossing: UrbanCrossing,
    pub postal_branch: Point,
    pub postal_sidewalk: Point,
    pub fieldhouse: Point,
    pub fieldhouse_sidewalk: Point,
    pub bus_boarding: Point,
    /// Optional markers on the entry and exit banks in that order.
    pub markers: [Option<CivicCrossingMarker>; 2],
    /// From the post office's signed sidewalk contact to the fieldhouse sidewalk.
    pub fieldhouse_walk: CivicWalkChange,
    /// From the same postal contact to the fieldhouse-serving bus stop.
    pub bus_walk: CivicWalkChange,
}

impl UrbanDistrict {
    pub fn civic_crossing(&self) -> Option<&CivicPedestrianCrossing> {
        self.civic_crossing.as_ref()
    }
}

impl RegionalWorld {
    pub fn civic_crossing_at(&self, point: Point) -> Option<&CivicPedestrianCrossing> {
        let cross = self.urban_district_at(point)?.civic_crossing()?;
        cross.crossing.tile(point).is_some().then_some(cross)
    }

    pub fn civic_crossing_marker_at(&self, point: Point) -> Option<&CivicCrossingMarker> {
        self.urban.civic_markers.get(&point)
    }
}

pub(super) fn fit(
    world: &RegionalWorld,
    district: &UrbanDistrict,
) -> Option<CivicPedestrianCrossing> {
    let bus = world.bus_loop(district.id)?;
    let stop = bus
        .stops
        .iter()
        .find(|stop| stop.kind == BusStopKind::Fieldhouse)?;
    let fieldhouse = world.park_fieldhouse_access(stop.destination)?;
    let fieldhouse_sidewalk = fieldhouse.sidewalk_mouth;
    let bus_boarding = stop.boarding;
    let mut survey = WalkSurvey::new(world, district);
    let fieldhouse_routes = survey.routes(fieldhouse_sidewalk, WALK_LIMIT);
    let bus_routes = survey.routes(bus_boarding, WALK_LIMIT);
    let reserved = bus_stop_clearance(bus);
    let grid = district.grid;
    let street = grid.front + grid.block_depth;

    let mut best = None;
    for postal in world.postal_branches() {
        let Some(&postal_sidewalk) = postal.street_to_entrance.first() else {
            continue;
        };
        let (Some(&(to_fieldhouse, _)), Some(&(to_bus, _))) = (
            fieldhouse_routes.get(&postal_sidewalk),
            bus_routes.get(&postal_sidewalk),
        ) else {
            continue;
        };
        if to_fieldhouse < MIN_SAVING || to_bus < MIN_SAVING {
            continue;
        }
        let postal_routes = survey.routes(postal_sidewalk, WALK_LIMIT);
        let postal_distance = |p| postal_routes.get(&p).map(|&(metres, _)| metres);
        for side in -grid.half_width + TURN_CLEARANCE..grid.half_width - TURN_CLEARANCE {
            let crossing = UrbanCrossing {
                entry: [side, side + 1].map(|x| grid.at(x, street - super::HALF - 1)),
                heading: grid.forward,
            };
            let Some(fieldhouse_walk) =
                walk_change(crossing, to_fieldhouse, postal_distance, |p| {
                    fieldhouse_routes.get(&p).map(|&(metres, _)| metres)
                })
            else {
                continue;
            };
            let Some(bus_walk) = walk_change(crossing, to_bus, postal_distance, |p| {
                bus_routes.get(&p).map(|&(metres, _)| metres)
            }) else {
                continue;
            };
            if !available(world, district, crossing, &reserved) {
                continue;
            }
            let key = (
                fieldhouse_walk.after_metres + bus_walk.after_metres,
                Reverse(
                    (to_fieldhouse - fieldhouse_walk.after_metres)
                        .min(to_bus - bus_walk.after_metres),
                ),
                postal.id,
                crossing.entry[0],
            );
            if best.as_ref().is_none_or(|(previous, _)| key < *previous) {
                best = Some((
                    key,
                    CivicPedestrianCrossing {
                        crossing,
                        postal_branch: postal.id,
                        postal_sidewalk,
                        fieldhouse: fieldhouse.building,
                        fieldhouse_sidewalk,
                        bus_boarding,
                        markers: [None; 2],
                        fieldhouse_walk,
                        bus_walk,
                    },
                ));
            }
        }
    }
    let (_, mut chosen) = best?;
    chosen.markers = markers(world, district, chosen.crossing, &reserved);
    Some(chosen)
}

fn walk_change(
    crossing: UrbanCrossing,
    before: usize,
    from_post: impl Fn(Point) -> Option<usize>,
    to_destination: impl Fn(Point) -> Option<usize>,
) -> Option<CivicWalkChange> {
    let entry = crossing.entry;
    let exit = crossing.exit();
    let after = [(entry, exit), (exit, entry)]
        .into_iter()
        .flat_map(|(starts, ends)| {
            starts
                .into_iter()
                .flat_map(move |start| ends.into_iter().map(move |end| (start, end)))
        })
        .filter_map(|(start, end)| {
            let crossing_metres = start.x.abs_diff(end.x) + start.y.abs_diff(end.y);
            Some(from_post(start)? + crossing_metres as usize + to_destination(end)?)
        })
        .min()?;
    (after + MIN_SAVING <= before).then_some(CivicWalkChange {
        before_metres: before,
        after_metres: after,
    })
}

fn bus_stop_clearance(bus: &BusLoop) -> BTreeSet<Point> {
    let mut reserved = BTreeSet::new();
    for stop in &bus.stops {
        let [dx, dy] = stop.forward;
        for along in -4..=4 {
            let curb = offset(stop.boarding, stop.forward, along);
            reserved.extend([curb, offset(curb, [-dy, dx], 1)]);
        }
        // The actual fitted berth and its one-metre approach share this clearance.
        let prior = (stop.lane_index + bus.lane.len() - 1) % bus.lane.len();
        reserved.extend(bus.road_footprint(prior).iter().copied());
        reserved.extend(bus.road_footprint(stop.lane_index).iter().copied());
    }
    reserved
}

fn available(
    world: &RegionalWorld,
    district: &UrbanDistrict,
    crossing: UrbanCrossing,
    reserved: &BTreeSet<Point>,
) -> bool {
    let heading = crossing.heading;
    let entries = crossing
        .entry
        .into_iter()
        .flat_map(|p| [p, offset(p, heading, -1)]);
    let exits = crossing
        .exit()
        .into_iter()
        .flat_map(|p| [p, offset(p, heading, 1)]);
    crossing.road_cells().chain(entries).chain(exits).all(|p| {
        district.crossing_at(p).is_none()
            && !reserved.contains(&p)
            && !special_frontage(world, district, p)
    }) && crossings::fits(world, district, crossing)
}

fn special_frontage(world: &RegionalWorld, district: &UrbanDistrict, p: Point) -> bool {
    world.airport_coach_surface_at(p).is_some()
        || world.airport_link_surface_at(p).is_some()
        || world.subway_transfer_surface_at(p).is_some()
        || world.bus_shelter_pad_at(p)
        || world.grocery_service_court_at(p).is_some()
        || world.park_fieldhouse_surface_at(p).is_some()
        || world.airport_coach_bay(district.id).is_some_and(|bay| {
            bay.walk.contains(&p)
                || bay
                    .joins
                    .iter()
                    .any(|join| p.x.abs_diff(join.x) + p.y.abs_diff(join.y) <= 6)
        })
}

fn markers(
    world: &RegionalWorld,
    district: &UrbanDistrict,
    crossing: UrbanCrossing,
    reserved: &BTreeSet<Point>,
) -> [Option<CivicCrossingMarker>; 2] {
    let [dx, dy] = crossing.heading;
    let lateral = [dy, -dx];
    [(crossing.entry, [-dx, -dy]), (crossing.exit(), [dx, dy])].map(|(ramp, away)| {
        let grade = world.atlas().sample(ramp[0])?.elevation_m;
        [offset(ramp[0], lateral, -1), offset(ramp[1], lateral, 1)]
            .into_iter()
            .map(|p| offset(p, away, 2))
            .find(|&p| {
                if !matches!(district.tile(p), Some(TractTile::Meadow | TractTile::Lawn))
                    || world.neighborhood_park_at(p).is_some()
                    || world.building_id_at(p).is_some()
                    || world.parking_pavement_at(p)
                    || world.residential_drive_at(p).is_some()
                    || world.ground_detail_blocks_at(p)
                    || reserved.contains(&p)
                    || special_frontage(world, district, p)
                {
                    return false;
                }
                let tile = world.tile(p);
                tile.terrain == Terrain::Grass
                    && tile.feature.is_none()
                    && world
                        .atlas()
                        .sample(p)
                        .is_some_and(|land| !land.water && grade.abs_diff(land.elevation_m) <= 1)
                    && world
                        .urban_verges
                        .intersecting(&BTreeSet::from([p]))
                        .is_empty()
            })
            .map(|point| CivicCrossingMarker {
                point,
                facing: away,
            })
    })
}

fn offset(point: Point, [dx, dy]: [i32; 2], steps: i32) -> Point {
    Point::new(point.x + dx * steps, point.y + dy * steps)
}
