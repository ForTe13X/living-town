//! Exact cyclic street witness for the native neighborhood walkthrough.

use std::collections::{BTreeSet, VecDeque};
use worldgen::{
    Point, PropRole, RoomKind,
    regional::{RegionalWorld, TractParcel, TractParcelKind, TractTile, UrbanDistrict},
};

use super::{
    Building, Stage, Upstairs, Visit, Zone, append_exit, append_visit, grade, inside, manhattan,
    public_surface, road, route_between, structure, target,
};

pub(super) const IMAGES: [&str; 8] = [
    "01-urban-public-road-link.png",
    "02-urban-occupied-streets.png",
    "03-urban-workplace-cutaway.png",
    "04-urban-common-green.png",
    "05-urban-home-cutaway.png",
    "06-urban-restored-home.png",
    "08-urban-returned-to-public-road.png",
    "07-urban-loop-closed.png",
];

pub(super) struct Circumference {
    pub(super) entrances: [Point; 2],
    pub(super) ingress: Vec<Point>,
    pub(super) walk: Vec<Point>,
    service: usize,
    green: usize,
    home: usize,
}

enum Stop {
    Service,
    CommonGreen,
    Home,
}

fn station(
    world: &RegionalWorld,
    site: &UrbanDistrict,
    loop_cells: &[Point],
    parcel: &TractParcel,
) -> Option<usize> {
    let mut closest = (0..loop_cells.len() - 1).collect::<Vec<_>>();
    closest.sort_unstable_by_key(|&index| (manhattan(loop_cells[index], parcel.approach), index));
    closest.into_iter().take(12).find(|&index| {
        route_between(loop_cells[index], parcel.approach, false, |point| {
            public_surface(site.tile(point)) && world.tile(point).walkable()
        })
        .is_some()
    })
}

pub(super) fn select(world: &RegionalWorld, site: &UrbanDistrict) -> Option<Visit> {
    let mut loop_cells = site.street_loop();
    if loop_cells.len() < 5 || loop_cells.first() != loop_cells.last() {
        return None;
    }
    loop_cells.pop();
    if loop_cells.iter().copied().collect::<BTreeSet<_>>().len() != loop_cells.len()
        || !loop_cells.iter().all(|&point| {
            site.tile(point) == Some(TractTile::Street) && road(world.tile(point).terrain)
        })
    {
        return None;
    }

    let ingress = site.road_connection(0)?;
    let joint = *ingress.last()?;
    let rotation = loop_cells.iter().position(|&point| point == joint)?;
    loop_cells.rotate_left(rotation);
    loop_cells.push(joint);
    let approach = site.road_approach(0)?;
    let old = approach[approach.len().saturating_sub(13)..].to_vec();
    if old.len() < 2
        || old.last() != Some(&site.accesses[0])
        || !old.iter().all(|&point| road(world.tile(point).terrain))
        || !old
            .iter()
            .chain(&ingress)
            .zip(old.iter().chain(&ingress).skip(1))
            .all(|(&a, &b)| manhattan(a, b) == 1)
        || !loop_cells
            .windows(2)
            .all(|pair| manhattan(pair[0], pair[1]) == 1)
    {
        return None;
    }

    let service = site
        .parcels
        .iter()
        .find(|parcel| parcel.kind == TractParcelKind::Service)?;
    let service_station = station(world, site, &loop_cells, service)?;
    let service_floor = structure(service)?.floor(0)?.clone();
    let service_room = target(
        &service_floor,
        service.id,
        &[
            (RoomKind::Staff, PropRole::Counter),
            (RoomKind::Meeting, PropRole::Table),
        ],
    )?;
    let service = Building {
        parcel: service.clone(),
        grade: service_floor,
        room: service_room,
    };
    let commons = site
        .parcels
        .iter()
        .find(|parcel| parcel.kind == TractParcelKind::Commons)?
        .clone();
    let commons_station = station(world, site, &loop_cells, &commons)?;
    let [dx, dy] = site.forward;
    let green = [6, -6, 4, -4].into_iter().find_map(|offset| {
        let point = Point::new(
            commons.approach.x + dx * offset,
            commons.approach.y + dy * offset,
        );
        (inside(&commons, point) && site.tile(point) == Some(TractTile::Lawn)).then_some(point)
    })?;

    let mut homes: Vec<_> = site
        .parcels
        .iter()
        .filter_map(|parcel| {
            if parcel.kind != TractParcelKind::Home || parcel.forward == service.parcel.forward {
                return None;
            }
            let stop = station(world, site, &loop_cells, parcel)?;
            let plan = structure(parcel)?;
            let floor = plan.floor(0)?.clone();
            let room = target(
                &floor,
                parcel.id,
                &[
                    (RoomKind::Living, PropRole::Table),
                    (RoomKind::Rest, PropRole::Cot),
                ],
            )?;
            let upper = plan.stairs.iter().find_map(|&stairs| {
                route_between(room.at.point, stairs.lower.point, false, |point| {
                    (matches!(
                        floor.cell(point),
                        Some(worldgen::storeys::FloorCellKind::Room(_))
                    ) || room.gates.iter().any(|gate| gate.door.point == point))
                        && floor.props.iter().all(|prop| prop.point != point)
                })?;
                let above = plan.floor(stairs.upper.level)?.clone();
                let room = target(
                    &above,
                    stairs.upper.point,
                    &[(RoomKind::Rest, PropRole::Cot)],
                )?;
                Some(Upstairs {
                    floor: above,
                    stairs,
                    room,
                })
            });
            Some((
                Building {
                    parcel: parcel.clone(),
                    grade: floor,
                    room,
                },
                stop,
                upper,
            ))
        })
        .collect();
    homes.sort_unstable_by_key(|(home, stop, upper)| (upper.is_none(), *stop, home.parcel.id));
    let (home, mut home_station, upper) = homes.into_iter().next()?;
    let (mut service_station, mut commons_station) = (service_station, commons_station);
    if home_station < service_station {
        // Visit the workplace before saving in the home. Reversing the circuit
        // keeps the same entrance and preserves every measured street segment.
        loop_cells.reverse();
        let last = loop_cells.len() - 1;
        service_station = last - service_station;
        commons_station = last - commons_station;
        home_station = last - home_station;
    }
    let urban = Circumference {
        entrances: site.accesses,
        ingress,
        walk: loop_cells.clone(),
        home: home_station,
        service: service_station,
        green: commons_station,
    };
    Some(Visit {
        tract: site.id,
        blocks: site.blocks.len(),
        settlement: site.settlement,
        old,
        street: loop_cells,
        home,
        neighbor: None,
        paired_block: None,
        service,
        commons,
        green,
        upper,
        urban: Some(urban),
    })
}

impl Circumference {
    pub(super) fn stages(&self, visit: &Visit) -> VecDeque<Stage> {
        use Stage::{Cycle, Frame, Still, Street, Walk};
        let mut stages = VecDeque::from([
            Street(visit.old.clone()),
            Frame(0),
            Still(0),
            Street(self.ingress.clone()),
        ]);
        let mut stops = [
            (self.service, Stop::Service),
            (self.green, Stop::CommonGreen),
            (self.home, Stop::Home),
        ];
        stops.sort_by_key(|(index, _)| *index);
        let mut previous = 0;
        // Take a street vista shortly after the junction before opening a building.
        let ahead = stops[0].0.min(15);
        stages.extend([Cycle(self.walk[..=ahead].to_vec()), Frame(1), Still(1)]);
        if ahead > 0 {
            previous = ahead;
        }
        for (index, stop) in stops {
            let street = grade(self.walk[index]);
            stages.push_back(Cycle(self.walk[previous..=index].to_vec()));
            match stop {
                Stop::Service => {
                    append_visit(&mut stages, &visit.service, Zone::Service);
                    stages.extend([Frame(2), Still(2)]);
                    append_exit(&mut stages, &visit.service, Zone::Service);
                }
                Stop::CommonGreen => stages.extend([
                    Walk(grade(visit.commons.approach), Zone::Footpath),
                    Walk(grade(visit.green), Zone::Commons),
                    Frame(3),
                    Still(3),
                    Walk(grade(visit.commons.approach), Zone::Commons),
                ]),
                Stop::Home => {
                    append_visit(&mut stages, &visit.home, Zone::Home);
                    stages.extend([Frame(4), Still(4)]);
                    visit.append_checkpoint(&mut stages);
                    append_exit(&mut stages, &visit.home, Zone::Home);
                }
            }
            stages.push_back(Walk(street, Zone::Footpath));
            previous = index;
        }
        stages.extend([
            Cycle(self.walk[previous..].to_vec()),
            Frame(7),
            Still(7),
            Street(self.ingress.iter().rev().copied().collect()),
            Street(visit.old.iter().rev().copied().collect()),
            Frame(6),
            Still(6),
        ]);
        stages
    }
}
