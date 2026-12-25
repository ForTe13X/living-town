//! Connect operating coach and rail services through their signed passenger contacts.

use std::collections::{BTreeMap, BTreeSet};

use super::{SubwayTransferAtlas, SubwayTransferSurface};
use crate::{
    Point, Terrain,
    regional::{
        CoachBay, CoachBaySurface, RegionalWorld, SubwayStation, UrbanCrossingTile, UrbanDistrict,
        bus::walk_graph,
    },
};

const PREFERRED_WALK_METRES: usize = 100;
const BUS_CHANGE_WALK_EQUIVALENT: usize = 100;

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum CoachSubwayAccess {
    /// Includes the coach door contact and the public station threshold.
    Walk { route: Vec<Point> },
    /// Two signed curb walks joined by a ride on the already scheduled local bus.
    Bus {
        from_stop: usize,
        to_stop: usize,
        to_boarding: Vec<Point>,
        from_alighting: Vec<Point>,
    },
}

impl CoachSubwayAccess {
    fn cost(&self) -> usize {
        match self {
            Self::Walk { route } => route.len(),
            Self::Bus {
                to_boarding,
                from_alighting,
                ..
            } => to_boarding.len() + from_alighting.len() + BUS_CHANGE_WALK_EQUIVALENT,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CoachSubwayInterchange {
    pub airport: Point,
    pub bus: Point,
    pub station: Point,
    pub rail: Point,
    pub rail_stop: usize,
    pub access: CoachSubwayAccess,
}

impl RegionalWorld {
    pub fn coach_subway_interchanges(&self) -> impl Iterator<Item = &CoachSubwayInterchange> {
        self.subway_transfers.coach_interchanges.values()
    }

    pub fn coach_subway_interchange(&self, airport: Point) -> Option<&CoachSubwayInterchange> {
        self.subway_transfers.coach_interchanges.get(&airport)
    }

    pub(in crate::regional) fn fit_coach_subway_interchanges(&mut self) {
        let buses: Vec<_> = self.airport_coach_circuits().map(|line| line.bus).collect();
        if buses.is_empty() {
            return;
        }
        let mut subway = std::mem::take(&mut self.subway);
        subway.connect_interchanges(self, &buses);
        self.subway = subway;

        // Fit new courts against the finished street uses, including the coach bays.
        self.subway_transfers = SubwayTransferAtlas::default();
        self.subway_transfers = SubwayTransferAtlas::fit(self);
        self.subway_transfers.coach_interchanges = self
            .airport_coach_circuits()
            .filter_map(|coach| match_interchange(self, coach.airport, coach.bus))
            .map(|interchange| (interchange.airport, interchange))
            .collect();
        self.mark_coach_walks();
    }

    fn mark_coach_walks(&mut self) {
        let station_walks: BTreeSet<_> = self
            .subway_transfer_courts()
            .flat_map(|court| court.walk.iter().copied())
            .collect();
        let markings = self
            .coach_subway_interchanges()
            .filter_map(|interchange| match &interchange.access {
                CoachSubwayAccess::Walk { route } => Some(route),
                CoachSubwayAccess::Bus { .. } => None,
            })
            .flat_map(|route| route.windows(2))
            .filter_map(|pair| {
                let [from, to] = [pair[0], pair[1]];
                if self.tile(from).terrain != Terrain::Pavement
                    || self.subway_transfers.surface(from).is_some()
                    || station_walks.contains(&from)
                {
                    return None;
                }
                Some((
                    from,
                    SubwayTransferSurface::Walk {
                        toward_station: [to.x - from.x, to.y - from.y],
                    },
                ))
            })
            .fold(BTreeMap::new(), |mut marks, (point, direction)| {
                marks
                    .entry(point)
                    .and_modify(|valid| {
                        if *valid != Some(direction) {
                            *valid = None;
                        }
                    })
                    .or_insert(Some(direction));
                marks
            });
        for (point, marking) in markings {
            if let Some(marking) = marking {
                self.subway_transfers.insert(point, marking);
            }
        }
    }
}

fn match_interchange(
    world: &RegionalWorld,
    airport: Point,
    bus: Point,
) -> Option<CoachSubwayInterchange> {
    let bay = world.airport_coach_bay(bus)?;
    let local = world.bus_loop(bus)?;
    let district = world.urban_districts().iter().find(|site| site.id == bus)?;
    let coach_curb = local.stops.get(bay.stop)?.boarding;
    if !walk_clear(world, district, &bay.walk, bay.boarding, coach_curb) {
        return None;
    }
    world
        .subway_rail_lines()
        .flat_map(|line| {
            line.stops
                .iter()
                .enumerate()
                .map(move |(index, stop)| (line.id, index, stop))
        })
        .filter_map(|(rail, rail_stop, stop)| {
            let station = world.subway_station(stop.station)?;
            if station.line != bus {
                return None;
            }
            let rail_curb = local.stops.get(station.stop)?.boarding;
            if !walk_clear(world, district, &station.transfer, rail_curb, station.id) {
                return None;
            }
            let route = direct_walk(world, district, bay, station);
            let access = match route {
                Some(route) => CoachSubwayAccess::Walk { route },
                None if bay.stop == station.stop => {
                    let route = bay
                        .walk
                        .iter()
                        .chain(station.transfer.iter().skip(1))
                        .copied()
                        .collect();
                    CoachSubwayAccess::Walk { route }
                }
                None => CoachSubwayAccess::Bus {
                    from_stop: bay.stop,
                    to_stop: station.stop,
                    to_boarding: bay.walk.clone(),
                    from_alighting: station.transfer.clone(),
                },
            };
            Some(CoachSubwayInterchange {
                airport,
                bus,
                station: station.id,
                rail,
                rail_stop,
                access,
            })
        })
        .min_by_key(|record| {
            (
                world.subway_transfer_court(record.station).is_none(),
                record.access.cost(),
                record.station,
                record.rail,
            )
        })
}

fn direct_walk(
    world: &RegionalWorld,
    district: &UrbanDistrict,
    bay: &CoachBay,
    station: &SubwayStation,
) -> Option<Vec<Point>> {
    let &mouth = station.transfer.iter().rev().nth(1)?;
    let routes = walk_graph(world, district, mouth, PREFERRED_WALK_METRES);
    let (_, contact) = bay
        .walk
        .iter()
        .enumerate()
        .filter_map(|(prefix, point)| Some((prefix + routes.get(point)?.0 + 1, prefix)))
        .filter(|&(distance, _)| distance <= PREFERRED_WALK_METRES)
        .min()?;
    let mut route = bay.walk[..=contact].to_vec();
    let mut step = bay.walk[contact];
    while step != mouth {
        step = routes.get(&step)?.1;
        route.push(step);
    }
    route.push(station.id);
    walk_clear(world, district, &route, bay.boarding, station.id).then_some(route)
}

fn walk_clear(
    world: &RegionalWorld,
    district: &UrbanDistrict,
    route: &[Point],
    start: Point,
    end: Point,
) -> bool {
    route.first() == Some(&start)
        && route.last() == Some(&end)
        && route
            .windows(2)
            .all(|pair| super::distance(pair[0], pair[1]) == 1)
        && route.iter().all(|&point| {
            let tile = world.tile(point);
            tile.feature.is_none()
                && !world.ground_detail_blocks_at(point)
                && match tile.terrain {
                    Terrain::Pavement => true,
                    Terrain::Road => {
                        matches!(
                            district.crossing_at(point),
                            Some(UrbanCrossingTile::Road { .. })
                        ) || world.airport_coach_surface_at(point)
                            == Some(CoachBaySurface::Crossing)
                    }
                    _ => false,
                }
        })
}
