use std::collections::BTreeMap;

use crate::{Point, Terrain, region::LandUse, sample, storeys::FloorCellKind};

use super::{OilseedAtlas, OilseedPress, OilseedTier, OilseedTile, interior::Interior};
use crate::regional::{
    FeedMill, RegionalWorld,
    feed_mills::site::{
        Frame, append_line, deliver, project, retained_road, road_edge, truck_path, valid_grade,
    },
    roads::Leg,
};

const SITE_SHAPE: u64 = 0xb417_3fff_1cc4_b108;
const OFFSETS: [i32; 16] = [
    68, -68, 92, -92, 124, -124, 166, -166, 222, -222, 294, -294, 396, -396, 540, -540,
];

#[derive(Clone, Copy)]
pub(super) struct Profile {
    tier: OilseedTier,
    lane: i32,
    turn: i32,
    pub half: i32,
    pub depth: i32,
    pub receiving_depth: i32,
    pub dispatch_depth: i32,
    crop_width: i32,
    crop_depth: i32,
    pub meal_capacity: u16,
    pub oil_capacity: u16,
    height: u8,
}

const COMPACT: Profile = Profile {
    tier: OilseedTier::Compact,
    lane: 10,
    turn: 7,
    half: 5,
    depth: 24,
    receiving_depth: 8,
    dispatch_depth: 8,
    crop_width: 4,
    crop_depth: 8,
    meal_capacity: 9,
    oil_capacity: 3,
    height: 5,
};

const EXPANDED: Profile = Profile {
    tier: OilseedTier::Expanded,
    lane: 13,
    turn: 8,
    half: 7,
    depth: 32,
    receiving_depth: 10,
    dispatch_depth: 9,
    crop_width: 5,
    crop_depth: 10,
    meal_capacity: 18,
    oil_capacity: 6,
    height: 7,
};

#[derive(Clone, Copy)]
pub(super) struct RouteFrame {
    pub frame: Frame,
    pub front: i32,
    pub lane: i32,
}

pub(super) fn fit(
    world: &RegionalWorld,
    accepted: &OilseedAtlas,
    mill: &FeedMill,
    road: Leg,
) -> Option<(OilseedPress, BTreeMap<Point, OilseedTile>)> {
    let roll = sample(world.seed(), SITE_SHAPE, mill.id.x, mill.id.y);
    let profiles = if roll & 1 == 0 {
        [COMPACT, EXPANDED]
    } else {
        [EXPANDED, COMPACT]
    };
    let directions = [mill.inward, mill.inward.map(|axis| -axis)];
    let side = if roll & 2 == 0 { 1 } else { -1 };
    for profile in profiles {
        for inward in directions {
            let adjacent = Frame {
                origin: mill.exit,
                inward,
            };
            let center = adjacent.local(mill.id).x;
            for offset in OFFSETS {
                let frame = adjacent.shift(center + offset * side);
                if let Some((mut press, cells)) =
                    compound(world, accepted, mill, road, frame, profile)
                    && let Some(route) = deliver(world, road, press.exit, mill.entrance)
                {
                    press.delivery_route = route;
                    return Some((press, cells));
                }
            }
        }
    }
    None
}

fn compound(
    world: &RegionalWorld,
    accepted: &OilseedAtlas,
    mill: &FeedMill,
    road: Leg,
    frame: Frame,
    profile: Profile,
) -> Option<(OilseedPress, BTreeMap<Point, OilseedTile>)> {
    let lane = profile.lane;
    let edge = |x| road_edge(world, frame, road, x);
    let enter_y = edge(-lane)?;
    let exit_y = edge(lane)?;
    let walk_y = edge(0)?;
    let apron = edge(-lane - 2)?.max(edge(lane + 2)?) + 4;
    let front = apron + 5;
    let back = front + profile.depth;
    let rear_lane = back + 8;
    let grade = world.atlas().sample(frame.at(0, front))?.elevation_m;
    let available = |point| clear(world, accepted, point, grade);
    for y in [apron, rear_lane + 2] {
        for x in [-lane - 2, 0, lane + 2] {
            if !available(frame.at(x, y)) {
                return None;
            }
        }
    }
    let crop = [1, -1].into_iter().find_map(|side| {
        let mut strip = Vec::new();
        for y in front + 4..front + 4 + profile.crop_depth {
            for x in lane + 3..lane + 3 + profile.crop_width {
                let point = frame.at(side * x, y);
                if !available(point)
                    || !world
                        .atlas()
                        .sample(point)
                        .is_some_and(|land| land.land_use == LandUse::Cropland)
                {
                    return None;
                }
                strip.push(point);
            }
        }
        Some(strip)
    })?;
    let raw_capacity = 4 * u16::try_from(crop.len() / 5).ok()?;
    let interior = Interior::fit(RouteFrame { frame, front, lane }, profile, raw_capacity)?;
    let mut staff = vec![Point::new(0, walk_y)];
    append_line(&mut staff, Point::new(0, front + 1));
    let staff_route = project(frame, staff);
    let truck_route = truck_path(frame, lane, rear_lane, profile.turn, enter_y, exit_y);
    if [
        &staff_route,
        &truck_route,
        &interior.operating_route,
        &interior.receiving_route,
        &interior.dispatch_route,
    ]
    .into_iter()
    .any(|route| !valid_grade(world, route))
    {
        return None;
    }

    let entrance = *truck_route.first()?;
    let exit = *truck_route.last()?;
    let receiving_truck = frame.at(-lane, frame.local(interior.receiving_door).y);
    let dispatch_truck = frame.at(lane, frame.local(interior.dispatch_door).y);
    let pickup = truck_route.iter().position(|&p| p == receiving_truck)?;
    let dropoff = truck_route.iter().position(|&p| p == dispatch_truck)?;
    if pickup == 0 || pickup >= dropoff || dropoff + 1 == truck_route.len() {
        return None;
    }

    let mut cells = BTreeMap::new();
    for y in apron..=rear_lane + 2 {
        for x in -lane - 2..=lane + 2 {
            cells.insert(frame.at(x, y), OilseedTile::Ground);
        }
    }
    // The new driveway has two signed mouths. Preserve every metre of the
    // retained county road while paving the five-metre swept width on site.
    for &point in &truck_route {
        for dy in -2i32..=2 {
            for dx in -2i32..=2 {
                if dx.abs() + dy.abs() <= 2 {
                    let p = Point::new(point.x + dx, point.y + dy);
                    if !retained_road(world, road, p) {
                        cells.insert(p, OilseedTile::Vehicle);
                    }
                }
            }
        }
    }
    for &point in staff_route
        .iter()
        .chain(&interior.receiving_route)
        .chain(&interior.dispatch_route)
    {
        if !retained_road(world, road, point)
            && cells.insert(point, OilseedTile::Staff) == Some(OilseedTile::Vehicle)
        {
            return None;
        }
    }
    let floor = interior.plan.resolved_storeys.as_ref()?.floor(0)?;
    for cell in &floor.cells {
        let role = match cell.kind {
            FloorCellKind::Wall => OilseedTile::Wall,
            FloorCellKind::Door => OilseedTile::Door,
            FloorCellKind::Room(room)
                if floor.props.iter().any(|prop| prop.point == cell.point) =>
            {
                OilseedTile::Fixture(room)
            }
            FloorCellKind::Room(room) => OilseedTile::Room(room),
            FloorCellKind::Opening => return None,
        };
        if !matches!(
            cells.insert(cell.point, role),
            Some(OilseedTile::Ground | OilseedTile::Staff)
        ) {
            return None;
        }
    }
    for &point in &crop {
        if cells.insert(point, OilseedTile::Crop).is_some() {
            return None;
        }
    }
    if cells.keys().any(|&point| !available(point)) {
        return None;
    }
    let a = frame.at(-profile.half, front);
    let b = frame.at(profile.half, back);
    Some((
        OilseedPress {
            id: interior.plan.id,
            mill: mill.id,
            raw: interior.raw,
            press: interior.press,
            meal: interior.meal,
            oil: interior.oil,
            delivery_route: Vec::new(),
            entrance,
            exit,
            truck_route,
            receiving_truck,
            dispatch_truck,
            staff_route,
            operating_route: interior.operating_route,
            receiving_door: interior.receiving_door,
            dispatch_door: interior.dispatch_door,
            receiving_route: interior.receiving_route,
            dispatch_route: interior.dispatch_route,
            crop,
            building: interior.plan,
            inward: frame.inward,
            min: Point::new(a.x.min(b.x), a.y.min(b.y)),
            max: Point::new(a.x.max(b.x), a.y.max(b.y)),
            height: profile.height,
            tier: profile.tier,
        },
        cells,
    ))
}

fn clear(world: &RegionalWorld, accepted: &OilseedAtlas, point: Point, grade: u16) -> bool {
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
