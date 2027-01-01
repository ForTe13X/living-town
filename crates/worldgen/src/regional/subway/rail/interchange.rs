//! Fit the pair of stations together where a coach already serves the district.
use super::{
    BETWEEN_PLATFORMS, COMPACT_SPAN, HALF_PLATFORM, Orientation, PlatformSurvey, SubwayAtlas,
    SubwayRailLine, SubwayRailStop, SubwayStation, TRAIN_TAIL, TRANSFER_BUDGET, at, below_clear,
    build_span, grade, plan_roles_span, shift, surface_clear, sweep_with,
};
use crate::{
    Point, Terrain,
    regional::{
        BusLoop, RegionalWorld, TractTile, UrbanDistrict, bus::walk_graph, tract::site::within,
    },
};
use std::collections::BTreeSet;

mod pavement;

const INTERCHANGE_MAX_SPACING: i32 = 160;

struct Entrance {
    station: SubwayStation,
    half_platform: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Siting {
    Street,
    DryPlatform,
    DeepPublicTunnel,
}

pub(super) fn connect(world: &RegionalWorld, atlas: &mut SubwayAtlas, preferred: &[Point]) {
    let preferred: BTreeSet<_> = preferred.iter().copied().collect();
    for line in preferred {
        let already_served = atlas.rail.lines.values().any(|rail| {
            rail.stops.iter().any(|stop| {
                atlas
                    .sites
                    .get(&stop.station)
                    .is_some_and(|s| s.line == line)
            })
        });
        if already_served {
            continue;
        }
        let Some((district, bus)) = world
            .urban_districts()
            .iter()
            .find(|district| district.id == line)
            .zip(world.bus_loop(line))
        else {
            continue;
        };
        let stop = world.airport_coach_bay(line).map_or(1, |bay| bay.stop);
        let retained: Vec<_> = atlas
            .sites
            .values()
            .filter(|station| station.line == line)
            .map(|station| Entrance {
                half_platform: (station.track.len() as i32 - 1) / 2,
                station: station.clone(),
            })
            .collect();
        for siting in [
            Siting::Street,
            Siting::DryPlatform,
            Siting::DeepPublicTunnel,
        ] {
            let candidates = entrances(world, atlas, district, bus, stop, siting);
            let fitted = if world.features.real_scale_buildings {
                let mut best = None;
                let mut best_score = (0i32, 0i32);
                for first in retained.iter().chain(&candidates) {
                    for last in &candidates {
                        let score = (
                            first.half_platform.min(last.half_platform),
                            first.half_platform + last.half_platform,
                        );
                        if score <= best_score {
                            continue;
                        }
                        if let Some(fit) = fit_pair(world, atlas, district, first, last, siting) {
                            best_score = score;
                            best = Some((first, (last, fit)));
                            if best_score == (31, 62) {
                                break;
                            }
                        }
                    }
                    if best_score == (31, 62) {
                        break;
                    }
                }
                best
            } else {
                retained.iter().chain(&candidates).find_map(|first| {
                    let last = candidates.iter().find_map(|last| {
                        fit_pair(world, atlas, district, first, last, siting).map(|fit| (last, fit))
                    })?;
                    Some((first, last))
                })
            };
            if let Some((first, (last, (rail, corridor)))) = fitted {
                if !atlas.sites.contains_key(&first.station.id) {
                    atlas.insert(first.station.clone());
                }
                atlas.insert(last.station.clone());
                atlas.rail.corridor.extend(corridor);
                atlas.rail.lines.insert(rail.id, rail);
                break;
            }
        }
    }
}

fn entrances(
    world: &RegionalWorld,
    atlas: &SubwayAtlas,
    district: &UrbanDistrict,
    bus: &BusLoop,
    preferred_stop: usize,
    siting: Siting,
) -> Vec<Entrance> {
    let mut result = Vec::new();
    // Favor approaches reachable from the coach's local bus boarding contact.
    let mut signed = BTreeSet::new();
    let mut survey = PlatformSurvey::new(world, district);
    for stop in [preferred_stop, 1 - preferred_stop] {
        let boarding = bus.stops[stop].boarding;
        let routes = walk_graph(world, district, boarding, TRANSFER_BUDGET);
        let mut mouths: Vec<_> = routes
            .iter()
            .filter(|(point, _)| district.tile(**point) == Some(TractTile::Sidewalk))
            .map(|(&point, &(distance, _))| (distance, point))
            .collect();
        mouths.sort_unstable();
        for (_, mouth) in mouths {
            for inward in super::super::CARDINAL {
                let origin = shift(mouth, inward, 1);
                if atlas.sites.contains_key(&origin)
                    || !section(
                        &mut survey,
                        Orientation {
                            origin,
                            inward,
                            mirror: 1,
                        },
                        COMPACT_SPAN,
                        siting,
                    )
                {
                    continue;
                }
                for mirror in [1, -1] {
                    if signed.contains(&(origin, inward, mirror)) {
                        continue;
                    }
                    let orientation = Orientation {
                        origin,
                        inward,
                        mirror,
                    };
                    let mut transfer = vec![origin, mouth];
                    let mut point = mouth;
                    while point != boarding {
                        point = routes[&point].1;
                        transfer.push(point);
                    }
                    transfer.reverse();
                    let narrow = if surface_clear(world, district, orientation, None) {
                        false
                    } else {
                        if siting == Siting::Street {
                            continue;
                        }
                        let Some(narrow) =
                            pavement::recess(world, district, atlas, bus, orientation, &transfer)
                        else {
                            continue;
                        };
                        narrow
                    };
                    signed.insert((origin, inward, mirror));
                    let candidate_halves: &[i32] = if world.features.real_scale_buildings {
                        &[31, 23, 22, HALF_PLATFORM, COMPACT_SPAN]
                    } else {
                        &[HALF_PLATFORM, COMPACT_SPAN]
                    };
                    for &half_platform in candidate_halves {
                        if half_platform != COMPACT_SPAN
                            && !section(&mut survey, orientation, half_platform, siting)
                        {
                            continue;
                        }
                        let mut roles = plan_roles_span(orientation, None, half_platform);
                        if narrow {
                            pavement::open_outer_edge(orientation, &mut roles);
                        }
                        if !below_clear(world, &roles)
                            || roles.keys().any(|at| {
                                atlas.owners.contains_key(at)
                                    || (at.level == -2 && atlas.rail.corridor.contains(&at.point))
                            })
                        {
                            continue;
                        }
                        let station = build_span(
                            orientation,
                            roles,
                            half_platform,
                            None,
                            bus.id,
                            stop,
                            transfer.clone(),
                            None,
                        );
                        result.push(Entrance {
                            station,
                            half_platform,
                        });
                    }
                }
            }
        }
    }
    result
}

fn section(
    survey: &mut PlatformSurvey<'_>,
    orientation: Orientation,
    half_platform: i32,
    siting: Siting,
) -> bool {
    if siting == Siting::Street {
        return survey.permits(orientation, half_platform);
    }
    let world = survey.world;
    let district = survey.district;
    if ![-1, -2]
        .into_iter()
        .all(|z| district.tile(orientation.point(0, z)) == Some(TractTile::Sidewalk))
    {
        return false;
    }
    let Some(datum) = grade(world, orientation.origin) else {
        return false;
    };
    // A deeper tunnel can use a dry public verge without changing its surface.
    (-half_platform..=half_platform).all(|x| {
        (-9..=-3).all(|z| {
            let point = orientation.point(x, z);
            let ground = world.tile(point);
            let within_road =
                district.tile(point) == Some(TractTile::Street) && ground.terrain == Terrain::Road;
            let dry_platform = z >= -6
                && matches!(
                    ground.terrain,
                    Terrain::Road | Terrain::Pavement | Terrain::Grass
                )
                && ground.feature.is_none();
            let reserved = if world.features.real_scale_buildings && x.abs() > TRAIN_TAIL {
                world.building_id_at(point).is_none()
                    && !matches!(ground.terrain, Terrain::Water | Terrain::Bridge)
            } else {
                match siting {
                    Siting::Street => within_road,
                    Siting::DryPlatform => within_road || dry_platform,
                    Siting::DeepPublicTunnel => dry_public_ground(world, district, point),
                }
            };
            reserved
                && world.atlas().is_dry_ground(point)
                && grade(world, point).is_some_and(|height| height.abs_diff(datum) <= 2)
        })
    })
}

fn dry_public_ground(world: &RegionalWorld, district: &UrbanDistrict, point: Point) -> bool {
    let ground = world.tile(point);
    matches!(
        district.tile(point),
        Some(TractTile::Street | TractTile::Sidewalk | TractTile::Meadow | TractTile::Lawn)
    ) && matches!(
        ground.terrain,
        Terrain::Road | Terrain::Pavement | Terrain::Grass
    ) && ground.feature.is_none()
        && world.atlas().is_dry_ground(point)
        && !district.parcels.iter().any(|p| within(point, p.min, p.max))
}

fn alignment(first: &Entrance, last: &Entrance) -> Option<(Point, Point, i32, [i32; 2])> {
    let a = &first.station;
    let b = &last.station;
    let first_berth = shift(a.id, a.inward, -8);
    let last_berth = shift(b.id, b.inward, -8);
    let spacing = first_berth.x.abs_diff(last_berth.x) + first_berth.y.abs_diff(last_berth.y);
    let spacing = spacing as i32;
    let minimum = first.half_platform + last.half_platform + BETWEEN_PLATFORMS;
    if !(minimum..=INTERCHANGE_MAX_SPACING).contains(&spacing)
        || a.inward != b.inward && a.inward != b.inward.map(|axis| -axis)
    {
        return None;
    }
    let forward = [a.platform_axis, a.platform_axis.map(|axis| -axis)]
        .into_iter()
        .find(|&direction| shift(first_berth, direction, spacing) == last_berth)?;
    Some((first_berth, last_berth, spacing, forward))
}

fn fit_pair(
    world: &RegionalWorld,
    atlas: &SubwayAtlas,
    district: &UrbanDistrict,
    first: &Entrance,
    last: &Entrance,
    siting: Siting,
) -> Option<(SubwayRailLine, Vec<Point>)> {
    let a = &first.station;
    let b = &last.station;
    let (first_berth, last_berth, spacing, forward) = alignment(first, last)?;
    let datum = grade(world, a.id)?;
    let end_datum = grade(world, b.id)?;
    // The track and both boarding edges share the underground level. A metre
    // of surface relief changes the cover over the tunnel.
    if datum.abs_diff(end_datum) > 1 || b.roles.keys().any(|point| a.roles.contains_key(point)) {
        return None;
    }
    let (lane, corridor) = sweep_with(
        (world, atlas),
        datum,
        a,
        first_berth,
        forward,
        spacing,
        |point| {
            let substrate = if siting == Siting::DeepPublicTunnel {
                dry_public_ground(world, district, point)
            } else {
                district.tile(point) == Some(TractTile::Street)
                    && world.tile(point).terrain == Terrain::Road
            };
            substrate && grade(world, point).is_some_and(|height| height.abs_diff(end_datum) <= 2)
        },
    )?;
    let stops = [(a, first_berth, 0), (b, last_berth, spacing)].map(|(station, berth, index)| {
        SubwayRailStop {
            station: station.id,
            boarding: at(shift(berth, station.inward, 2)),
            lane_index: (TRAIN_TAIL + index) as usize,
            side: station.inward,
        }
    });
    Some((
        SubwayRailLine {
            id: a.id,
            stops,
            lane,
            forward,
        },
        corridor,
    ))
}

#[cfg(all(test, feature = "legacy-worldgen"))]
mod tests {
    use super::*;
    use crate::{Terrain, regional::AIRPORT_COACH_CIRCUIT_REGION_GENERATOR_VERSION};

    #[test]
    fn the_retained_seed_42_coach_reaches_an_operating_rail_pair() {
        let mut world =
            RegionalWorld::with_version(42, AIRPORT_COACH_CIRCUIT_REGION_GENERATOR_VERSION)
                .unwrap();
        let preferred: Vec<_> = world
            .airport_coach_circuits()
            .map(|circuit| circuit.bus)
            .collect();
        assert!(!preferred.is_empty());
        let mut atlas = std::mem::take(&mut world.subway);
        let original: Vec<_> = atlas.sites.values().cloned().collect();
        let old_lines = atlas.rail.lines.len();
        super::super::connect_interchanges(&world, &mut atlas, &preferred);
        assert!(atlas.rail.lines.len() > old_lines);
        for stationed in original {
            assert_eq!(atlas.sites.get(&stationed.id), Some(&stationed));
        }
        for bus_id in preferred {
            let district = world
                .urban_districts()
                .iter()
                .find(|d| d.id == bus_id)
                .unwrap();
            let bus = world.bus_loop(bus_id).unwrap();
            let rail = atlas
                .rail
                .lines
                .values()
                .find(|line| atlas.sites[&line.stops[0].station].line == bus_id)
                .unwrap();
            let [first, last] = rail.stops;
            assert!(first.lane_index >= TRAIN_TAIL as usize);
            assert!(rail.lane.len() - last.lane_index > TRAIN_TAIL as usize);
            for stop in rail.stops {
                let station = &atlas.sites[&stop.station];
                let berth = rail.lane[stop.lane_index];
                assert_eq!(stop.boarding, at(shift(berth, stop.side, 2)));
                assert_eq!(
                    station.surface(stop.boarding),
                    Some(crate::regional::SubwaySurface::Tactile)
                );
                assert_eq!(station.transfer[0], bus.stops[station.stop].boarding);
                assert_eq!(station.transfer.last(), Some(&station.id));
                assert!(
                    station
                        .transfer
                        .windows(2)
                        .all(|p| { p[0].x.abs_diff(p[1].x) + p[0].y.abs_diff(p[1].y) == 1 })
                );
                println!(
                    "coach bus {bus_id:?}, headhouse {:?}, berth {berth:?}, Platform {} m, stop {}, walk {} m",
                    station.id,
                    station.track.len(),
                    station.stop,
                    station.transfer.len() - 1
                );
            }
            let datum = grade(&world, first.station).unwrap();
            let mut off_road = 0;
            for &point in &rail.lane {
                for lateral in -1..=1 {
                    let swept = shift(point, first.side, lateral);
                    if world.tile(swept).terrain != Terrain::Road {
                        off_road += 1;
                        assert!(dry_public_ground(&world, district, swept));
                    }
                    assert!(world.building_id_at(swept).is_none());
                    assert!(grade(&world, swept).unwrap().abs_diff(datum) <= 2);
                }
            }
            println!(
                "coach-to-rail fit {} m between berths, {} m whole centreline, {off_road} non-road envelope cells",
                last.lane_index - first.lane_index,
                rail.lane.len()
            );
        }
    }
}
