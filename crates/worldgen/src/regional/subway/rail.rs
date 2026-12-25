//! Fit a separate rail terminal on the same retained street reserve.
use super::{
    HALF_PLATFORM, Orientation, SubwayAtlas, SubwayStation, SubwaySurface, below_clear, build_span,
    grade, plan_roles_span, street_section_span, surface_clear,
};
use crate::regional::{RegionalWorld, TractTile, UrbanDistrict};
use crate::{Point, Terrain, storeys::StoreyPosition};
use std::collections::{BTreeMap, BTreeSet};

mod interchange;

const COMPACT_SPAN: i32 = 9;
const MAX_SPACING: i32 = 88;
const TRAIN_TAIL: i32 = 8;
const TRANSFER_BUDGET: usize = 156;
const BETWEEN_PLATFORMS: i32 = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SubwayRailStop {
    pub station: Point,
    pub boarding: StoreyPosition,
    pub lane_index: usize,
    /// Cardinal direction from the center line toward the boarding edge.
    pub side: [i32; 2],
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SubwayRailLine {
    pub id: Point,
    pub stops: [SubwayRailStop; 2],
    /// Ordered metre centers with the full car envelope reserved beyond both berths.
    pub lane: Vec<Point>,
    pub forward: [i32; 2],
}

impl SubwayRailLine {
    pub const fn level(&self) -> i8 {
        -2
    }

    pub const fn elevation(&self) -> f32 {
        -8.3
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(super) struct RailAtlas {
    lines: BTreeMap<Point, SubwayRailLine>,
    corridor: BTreeSet<Point>,
}

impl RegionalWorld {
    pub fn subway_rail_lines(&self) -> impl Iterator<Item = &SubwayRailLine> {
        self.subway.rail.lines.values()
    }

    pub fn subway_rail_line(&self, id: Point) -> Option<&SubwayRailLine> {
        self.subway.rail.lines.get(&id)
    }

    pub fn subway_rail_stop(&self, station: Point) -> Option<&SubwayRailStop> {
        self.subway_rail_lines()
            .flat_map(|line| &line.stops)
            .find(|stop| stop.station == station)
    }
}

fn shift(p: Point, [x, y]: [i32; 2], metres: i32) -> Point {
    Point::new(p.x + x * metres, p.y + y * metres)
}

fn at(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: -2 }
}

pub(super) fn connect(world: &RegionalWorld, atlas: &mut SubwayAtlas) {
    use rayon::prelude::*;
    let starts: Vec<_> = atlas.sites.keys().copied().collect();
    let optimistic: Vec<_> = starts
        .par_iter()
        .map(|&id| fit(world, atlas, &atlas.sites[&id]))
        .collect();
    let mut prior_corridors: Vec<Point> = Vec::new();
    for (id, cand) in starts.into_iter().zip(optimistic) {
        let near_prior = prior_corridors
            .iter()
            .any(|&p| p.x.abs_diff(id.x) < 400 && p.y.abs_diff(id.y) < 400);
        let result = if near_prior {
            fit(world, atlas, &atlas.sites[&id])
        } else {
            cand
        };
        if let Some((end, line, corridor)) = result {
            prior_corridors.push(id);
            prior_corridors.push(end.id);
            atlas.insert(end);
            atlas.rail.corridor.extend(corridor);
            atlas.rail.lines.insert(id, line);
        }
    }
}

/// Fit rail connections in coach-served districts after the two road services are reserved.
pub(super) fn connect_interchanges(
    world: &RegionalWorld,
    atlas: &mut SubwayAtlas,
    preferred: &[Point],
) {
    interchange::connect(world, atlas, preferred);
}

fn fit(
    world: &RegionalWorld,
    atlas: &SubwayAtlas,
    start: &SubwayStation,
) -> Option<(SubwayStation, SubwayRailLine, Vec<Point>)> {
    let district = world
        .urban_districts()
        .iter()
        .find(|site| site.id == start.line)?;
    let first_berth = shift(start.id, start.inward, -8);
    let datum = grade(world, start.id)?;
    let origin_bus_stop = *start.transfer.first()?;
    let transfer_budget = if world.features.real_scale_buildings {
        TRANSFER_BUDGET + 60
    } else {
        TRANSFER_BUDGET
    };
    let walk = crate::regional::bus::walk_graph(world, district, origin_bus_stop, transfer_budget);
    let start_half = if world.features.real_scale_buildings {
        ((start.track.len() as i32) - 1).max(HALF_PLATFORM * 2) / 2
    } else {
        HALF_PLATFORM
    };
    let halves: &[i32] = if world.features.real_scale_buildings {
        &[31, 23, 22, HALF_PLATFORM, COMPACT_SPAN]
    } else {
        &[HALF_PLATFORM, COMPACT_SPAN]
    };
    let max_spacing = if world.features.real_scale_buildings {
        160
    } else {
        MAX_SPACING
    };
    for &half in halves {
        for metres in start_half + half + BETWEEN_PLATFORMS..=max_spacing {
            for sense in [1, -1] {
                let along = start.platform_axis.map(|axis| axis * sense);
                let end_berth = shift(first_berth, along, metres);
                for inward in [start.inward, start.inward.map(|axis| -axis)] {
                    let origin = shift(end_berth, inward, 8);
                    let mouth = shift(origin, inward, -1);
                    if !walk.contains_key(&mouth)
                        || grade(world, origin) != Some(datum)
                        || atlas.sites.contains_key(&origin)
                    {
                        continue;
                    }
                    let Some((lane, corridor)) = sweep(
                        (world, atlas),
                        (district, datum),
                        start,
                        first_berth,
                        along,
                        metres,
                    ) else {
                        continue;
                    };
                    for mirror in [1, -1] {
                        let o = Orientation {
                            origin,
                            inward,
                            mirror,
                        };
                        if !street_section_span(world, district, o, half)
                            || !surface_clear(world, district, o, None)
                        {
                            continue;
                        }
                        let roles = plan_roles_span(o, None, half);
                        if !below_clear(world, &roles)
                            || roles
                                .keys()
                                .any(|at| at.level == -2 && atlas.rail.corridor.contains(&at.point))
                        {
                            continue;
                        }
                        let mut transfer = vec![origin, mouth];
                        while *transfer.last()? != origin_bus_stop {
                            transfer.push(walk.get(transfer.last()?)?.1);
                        }
                        transfer.reverse();
                        let end = build_span(
                            o, roles, half, None, start.line, start.stop, transfer, None,
                        );
                        if atlas.overlaps(&end) {
                            continue;
                        }
                        let stops = [(start, first_berth, 0), (&end, end_berth, metres)].map(
                            |(station, berth, index)| SubwayRailStop {
                                station: station.id,
                                boarding: at(shift(berth, station.inward, 2)),
                                lane_index: (index + TRAIN_TAIL) as usize,
                                side: station.inward,
                            },
                        );
                        let line = SubwayRailLine {
                            id: start.id,
                            stops,
                            lane,
                            forward: along,
                        };
                        return Some((end, line, corridor));
                    }
                }
            }
        }
    }
    None
}

fn sweep(
    (world, atlas): (&RegionalWorld, &SubwayAtlas),
    (district, datum): (&UrbanDistrict, u16),
    start: &SubwayStation,
    berth: Point,
    along: [i32; 2],
    metres: i32,
) -> Option<(Vec<Point>, Vec<Point>)> {
    sweep_with(
        (world, atlas),
        datum,
        start,
        berth,
        along,
        metres,
        |point| {
            district.tile(point) == Some(TractTile::Street)
                && world.tile(point).terrain == Terrain::Road
        },
    )
}

fn sweep_with(
    (world, atlas): (&RegionalWorld, &SubwayAtlas),
    datum: u16,
    start: &SubwayStation,
    berth: Point,
    along: [i32; 2],
    metres: i32,
    public_ground: impl Fn(Point) -> bool,
) -> Option<(Vec<Point>, Vec<Point>)> {
    let axis_cross = start.inward;
    let mut lane = Vec::new();
    let mut corridor = Vec::new();
    for distance in -TRAIN_TAIL..=metres + TRAIN_TAIL {
        let middle = shift(berth, along, distance);
        lane.push(middle);
        for lateral in -1..=1 {
            let point = shift(middle, axis_cross, lateral);
            if !public_ground(point)
                || grade(world, point).is_none_or(|height| height.abs_diff(datum) > 2)
                || world.building_id_at(point).is_some()
                || atlas.rail.corridor.contains(&point)
                || atlas.station_on(at(point)).is_some_and(|owner| {
                    owner.id != start.id || owner.surface(at(point)) != Some(SubwaySurface::Track)
                })
            {
                return None;
            }
            corridor.push(point);
        }
    }
    Some((lane, corridor))
}
