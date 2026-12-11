//! Recess a new headhouse into public paving only where street circulation survives.
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::super::super::{CARDINAL, SubwaySurface, grade_roles};
use super::{
    BusLoop, Orientation, Point, RegionalWorld, SubwayAtlas, Terrain, TractTile, UrbanDistrict,
    grade, shift, walk_graph, within,
};
use crate::regional::{ParkPlantKind, landscape::clearance_squared};
use crate::storeys::StoreyPosition;

const FRONTAGE_WALK: usize = 18;

pub(super) fn recess(
    world: &RegionalWorld,
    district: &UrbanDistrict,
    atlas: &SubwayAtlas,
    bus: &BusLoop,
    o: Orientation,
    transfer: &[Point],
) -> Option<bool> {
    let mut footprint = grade_roles(o, None);
    if recess_clear(world, district, atlas, bus, o, transfer, &footprint) {
        return Some(false);
    }
    if !(1..=4).all(|z| {
        let point = o.point(-1, z);
        let tile = world.tile(point);
        district.tile(point) == Some(TractTile::Sidewalk)
            && tile.terrain == Terrain::Pavement
            && tile.feature.is_none()
            && !world.ground_detail_blocks_at(point)
            && world.building_id_at(point).is_none()
            && atlas.station_on(o.at(0, -1, z)).is_none()
    }) {
        return None;
    }
    open_outer_edge(o, &mut footprint);
    recess_clear(world, district, atlas, bus, o, transfer, &footprint).then_some(true)
}

pub(super) fn open_outer_edge(o: Orientation, roles: &mut BTreeMap<StoreyPosition, SubwaySurface>) {
    for z in 1..=4 {
        roles.remove(&o.at(0, -1, z));
    }
}

fn recess_clear(
    world: &RegionalWorld,
    district: &UrbanDistrict,
    atlas: &SubwayAtlas,
    bus: &BusLoop,
    o: Orientation,
    transfer: &[Point],
    footprint: &BTreeMap<StoreyPosition, SubwaySurface>,
) -> bool {
    let Some(datum) = grade(world, o.point(0, -1)) else {
        return false;
    };
    let mut blocked = BTreeSet::new();
    let mut altered_paving = BTreeSet::new();
    for (&at, &role) in footprint {
        let point = at.point;
        let tile = world.tile(point);
        let paving =
            district.tile(point) == Some(TractTile::Sidewalk) && tile.terrain == Terrain::Pavement;
        let verge = matches!(
            district.tile(point),
            Some(TractTile::Meadow | TractTile::Lawn)
        ) && tile.terrain == Terrain::Grass;
        if (!paving && !verge)
            || tile.feature.is_some()
            || grade(world, point) != Some(datum)
            || district.parcels.iter().any(|p| within(point, p.min, p.max))
            || world.neighborhood_park_at(point).is_some()
            || world.park_fieldhouse_surface_at(point).is_some()
            || world.civic_site_at(point).is_some()
            || world.bus_shelter_pad_at(point)
            || world.ground_detail_blocks_at(point)
            || world.building_id_at(point).is_some()
            || world.airport_coach_surface_at(point).is_some()
            || world.subway_transfer_surface_at(point).is_some()
        {
            return false;
        }
        if role != SubwaySurface::Entry {
            blocked.insert(point);
            if paving {
                altered_paving.insert(point);
            }
        }
    }
    let points = footprint.keys().map(|p| p.point).collect();
    if world
        .urban_verges
        .intersecting(&points)
        .iter()
        .any(|plant| {
            let radius_squared = i32::from(plant.radius_dm).pow(2);
            // A low shrub may meet a guard edge with its full planted envelope
            // intact and clear of public circulation.
            plant.kind != ParkPlantKind::Shrub
                || plant.height_dm >= 10
                || clearance_squared(plant.at, |point| !points.contains(&point)) < radius_squared
                || clearance_squared(plant.at, |point| {
                    footprint
                        .get(&StoreyPosition { point, level: 0 })
                        .is_none_or(|role| *role == SubwaySurface::Guard)
                }) <= radius_squared
        })
    {
        return false;
    }
    let walk_is_clear = |walk: &[Point]| walk.iter().all(|point| !blocked.contains(point));
    if !walk_is_clear(transfer)
        || world
            .airport_coach_bay(bus.id)
            .is_some_and(|bay| !walk_is_clear(&bay.walk))
        || bus.stops.iter().any(|stop| {
            blocked.contains(&stop.pole)
                || blocked.contains(&stop.boarding)
                || !walk_is_clear(&stop.walk)
        })
        || atlas.sites.values().any(|station| {
            !walk_is_clear(&station.transfer)
                || station
                    .exit_transfer
                    .as_deref()
                    .is_some_and(|walk| !walk_is_clear(walk))
        })
    {
        return false;
    }
    frontage_connected(world, district, &blocked, &altered_paving)
}

fn frontage_connected(
    world: &RegionalWorld,
    district: &UrbanDistrict,
    blocked: &BTreeSet<Point>,
    altered_paving: &BTreeSet<Point>,
) -> bool {
    let neighbors = |point| CARDINAL.map(|direction| shift(point, direction, 1));
    let joins = |a, b| {
        grade(world, a)
            .zip(grade(world, b))
            .is_some_and(|(a, b)| a.abs_diff(b) <= 1)
    };
    let mut checked = BTreeSet::new();
    for &paving in altered_paving {
        if checked.contains(&paving) {
            continue;
        }
        let before = walk_graph(world, district, paving, FRONTAGE_WALK);
        let affected: BTreeSet<_> = altered_paving
            .iter()
            .copied()
            .filter(|point| before.contains_key(point))
            .collect();
        checked.extend(affected.iter().copied());
        let links: BTreeSet<_> = affected
            .iter()
            .flat_map(|&point| {
                neighbors(point)
                    .into_iter()
                    .filter(move |&neighbor| joins(point, neighbor))
            })
            .filter(|point| before.contains_key(point) && !blocked.contains(point))
            .collect();
        let Some(&start) = links.first() else {
            return false;
        };
        let mut queue = VecDeque::from([start]);
        let mut reached = BTreeSet::from([start]);
        while let Some(point) = queue.pop_front() {
            for next in neighbors(point) {
                if before.contains_key(&next)
                    && !blocked.contains(&next)
                    && joins(point, next)
                    && reached.insert(next)
                {
                    queue.push_back(next);
                }
            }
        }
        if !links.is_subset(&reached) {
            return false;
        }
    }
    true
}
