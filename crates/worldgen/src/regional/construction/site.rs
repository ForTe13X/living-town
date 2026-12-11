use std::collections::BTreeMap;

use crate::{Point, Terrain, region::LandUse, sample};

use super::{
    ConstructionAtlas, ConstructionKind, ConstructionPair, ConstructionTier, ConstructionTile,
    ConstructionYard, YardCells, finishes::FinishZones, layout::Layout,
};
use crate::regional::{
    RegionalWorld,
    feed_mills::site::{
        Frame, append_line, deliver, project, retained_road, road_edge, truck_path, valid_grade,
    },
    roads::Leg,
};

const SIDE: u64 = 0x22ca_1a1f_8781_66d2;
const SHUTTLE_PROBES: [i32; 6] = [152, -152, 184, -184, 208, -208];

#[derive(Clone, Copy)]
pub(super) struct Profile {
    tier: ConstructionTier,
    pub half: i32,
    pub depth: i32,
    pub lane: i32,
    turn: i32,
    pub receiving_depth: i32,
    pub curing_depth: i32,
    pub raw: u16,
    pub aggregate: u16,
    pub fines: u16,
    pub binder: u16,
    pub finished: u16,
    height: u8,
}

const COMPACT: Profile = Profile {
    tier: ConstructionTier::Compact,
    half: 6,
    depth: 24,
    lane: 12,
    turn: 8,
    receiving_depth: 8,
    curing_depth: 8,
    raw: 16,
    aggregate: 9,
    fines: 6,
    binder: 4,
    finished: 6,
    height: 6,
};

const STANDARD: Profile = Profile {
    tier: ConstructionTier::Standard,
    half: 8,
    depth: 32,
    lane: 15,
    turn: 10,
    receiving_depth: 10,
    curing_depth: 9,
    raw: 24,
    aggregate: 15,
    fines: 9,
    binder: 6,
    finished: 10,
    height: 8,
};

pub(super) fn fit_pair(
    world: &RegionalWorld,
    accepted: &ConstructionAtlas,
    road: Leg,
    midpoint: Point,
    preferred: ConstructionTier,
) -> Option<(ConstructionPair, YardCells, YardCells)> {
    let axis = if road.from.x.abs_diff(road.to.x) >= road.from.y.abs_diff(road.to.y) {
        [0, 1]
    } else {
        [1, 0]
    };
    let sign = if sample(world.seed(), SIDE, midpoint.x, midpoint.y).is_multiple_of(2) {
        1
    } else {
        -1
    };
    let profiles = match preferred {
        ConstructionTier::Compact => [COMPACT, STANDARD],
        ConstructionTier::Standard => [STANDARD, COMPACT],
    };

    for profile in profiles {
        for inward in [axis.map(|axis| axis * sign), axis.map(|axis| axis * -sign)] {
            let base = Frame {
                origin: midpoint,
                inward,
            };
            for shift in [0, 74, -74] {
                let frame = base.shift(shift);
                let Some((reclamation, source)) = fit_yard(
                    world,
                    accepted,
                    road,
                    frame,
                    profile,
                    ConstructionKind::Reclamation,
                ) else {
                    continue;
                };
                for offset in SHUTTLE_PROBES {
                    let receiver = frame.shift(offset * sign);
                    let Some((precast, sink)) = fit_yard(
                        world,
                        accepted,
                        road,
                        receiver,
                        profile,
                        ConstructionKind::Precast,
                    ) else {
                        continue;
                    };
                    if source.keys().any(|p| sink.contains_key(p)) {
                        continue;
                    }
                    if let Some(haul_route) =
                        deliver(world, road, reclamation.exit, precast.entrance)
                    {
                        return Some((
                            ConstructionPair {
                                reclamation,
                                precast,
                                haul_route,
                            },
                            source,
                            sink,
                        ));
                    }
                }
            }
        }
    }
    None
}

fn fit_yard(
    world: &RegionalWorld,
    accepted: &ConstructionAtlas,
    road: Leg,
    frame: Frame,
    profile: Profile,
    kind: ConstructionKind,
) -> Option<(ConstructionYard, YardCells)> {
    let lane = profile.lane;
    let edge = |x| road_edge(world, frame, road, x);
    let entry = edge(-lane)?;
    let exit = edge(lane)?;
    let staff = edge(0)?;
    let shoulder = lane + 3;
    let pad = edge(-shoulder)?.max(edge(shoulder)?) + 4;
    let front = pad + 5;
    let back = front + profile.depth;
    let rear = back + 10;
    let grade = world.atlas().sample(frame.at(0, front))?.elevation_m;
    let available = |p| clear(world, accepted, p, grade);

    for y in [pad, rear + 3] {
        for x in [-shoulder, 0, shoulder] {
            if !available(frame.at(x, y)) {
                return None;
            }
        }
    }

    let layout = Layout::fit(kind, frame, front, profile)?;
    let mut approach = vec![Point::new(0, staff)];
    append_line(&mut approach, Point::new(0, front + 1));
    let staff_route = project(frame, approach);
    let truck_route = truck_path(frame, lane, rear, profile.turn, entry, exit);
    let dock_x = match kind {
        ConstructionKind::Reclamation => lane,
        ConstructionKind::Precast => -lane,
    };
    let dock = frame.at(dock_x, layout.dock_row);
    if !truck_route[1..truck_route.len() - 1].contains(&dock)
        || [
            &truck_route,
            &staff_route,
            &layout.operating,
            &layout.service,
        ]
        .into_iter()
        .any(|route| !valid_grade(world, route))
    {
        return None;
    }

    let mut cells = BTreeMap::new();
    for y in pad..=rear + 3 {
        for x in -shoulder..=shoulder {
            cells.insert(frame.at(x, y), ConstructionTile::Ground);
        }
    }
    // Reserve the seven-metre drive and its turns only off retained asphalt.
    for &point in &truck_route {
        for dy in -3i32..=3 {
            for dx in -3i32..=3 {
                if dx.abs() + dy.abs() <= 3 {
                    let p = Point::new(point.x + dx, point.y + dy);
                    if !retained_road(world, road, p) {
                        cells.insert(p, ConstructionTile::Vehicle);
                    }
                }
            }
        }
    }
    for &p in staff_route.iter().chain(&layout.service) {
        if !retained_road(world, road, p)
            && cells.insert(p, ConstructionTile::Staff) == Some(ConstructionTile::Vehicle)
        {
            return None;
        }
    }
    for (&p, &tile) in &layout.cells {
        if !matches!(
            cells.insert(p, tile),
            Some(ConstructionTile::Ground | ConstructionTile::Staff)
        ) {
            return None;
        }
        // Keep the entire enclosed slab and each outdoor fixture on real,
        // level grade. Truck and staff link slopes are checked separately.
        if world.atlas().sample(p)?.elevation_m != grade {
            return None;
        }
    }
    if cells.keys().any(|&p| !available(p)) {
        return None;
    }

    let a = frame.at(-profile.half, front);
    let b = frame.at(profile.half, back);
    let finishes = FinishZones::fit(world, frame, pad, lane, &layout, &cells);
    let yard = ConstructionYard {
        id: frame.at(0, front),
        kind,
        tier: profile.tier,
        intake: layout.intake,
        machine: layout.machine,
        output: layout.output,
        auxiliary: layout.auxiliary,
        curing: layout.curing,
        inward: frame.inward,
        min: Point::new(a.x.min(b.x), a.y.min(b.y)),
        max: Point::new(a.x.max(b.x), a.y.max(b.y)),
        height: layout.building.as_ref().map_or(0, |_| profile.height),
        entrance: *truck_route.first()?,
        exit: *truck_route.last()?,
        dock,
        truck_route,
        staff_route,
        operating_route: layout.operating,
        service_route: layout.service,
        service_door: layout.service_door,
        building: layout.building,
        finishes,
    };
    Some((yard, cells))
}

fn clear(world: &RegionalWorld, accepted: &ConstructionAtlas, p: Point, grade: u16) -> bool {
    let Some(land) = world.atlas().sample(p) else {
        return false;
    };
    if land.settlement.is_some()
        || land.elevation_m.abs_diff(grade) > 4
        || !matches!(land.land_use, LandUse::Cropland | LandUse::Pasture)
        || !world.atlas().is_dry_ground(p)
        || world.atlas().county_road(p)
        || accepted.at(p).is_some()
        || world
            .farmsteads
            .as_ref()
            .is_some_and(|farms| farms.tile(p).is_some())
        || world.projected_site_tile(p, land.elevation_m).is_some()
    {
        return false;
    }
    let tile = world.tile(p);
    tile.feature.is_none() && matches!(tile.terrain, Terrain::Grass | Terrain::Field)
}
