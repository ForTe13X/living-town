use std::collections::{BTreeMap, VecDeque};

use crate::{Point, Terrain, region::LandUse, sample, storeys::FloorCellKind};

use super::super::{GrainElevator, RegionalWorld, roads::Leg};
use super::{FeedAtlas, FeedMill, FeedTier, FeedTile, building::Interior};

const ROLL: u64 = 0xd0c2_5092_dcdf_49bd;
const ROAD_PROBES: [i32; 10] = [72, -72, 106, -106, 146, -146, 204, -204, 276, -276];
const DIRS: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

#[derive(Clone, Copy)]
pub(in crate::regional) struct Frame {
    pub(in crate::regional) origin: Point,
    pub(in crate::regional) inward: [i32; 2],
}

impl Frame {
    pub(in crate::regional) fn at(self, x: i32, y: i32) -> Point {
        let [dx, dy] = self.inward;
        Point::new(
            self.origin.x + dy * x + dx * y,
            self.origin.y - dx * x + dy * y,
        )
    }

    pub(in crate::regional) fn local(self, point: Point) -> Point {
        let x = point.x - self.origin.x;
        let y = point.y - self.origin.y;
        let [dx, dy] = self.inward;
        Point::new(x * dy - y * dx, x * dx + y * dy)
    }

    pub(in crate::regional) fn shift(self, x: i32) -> Self {
        Self {
            origin: self.at(x, 0),
            ..self
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Profile {
    tier: FeedTier,
    lane: i32,
    turn: i32,
    pub(super) half: i32,
    pub(super) depth: i32,
    pub(super) receiving: i32,
    pub(super) dispatch: i32,
    pub(super) wing_height: u8,
    pub(super) core_height: u8,
    pub(super) corn: u16,
    pub(super) meal: u16,
    pub(super) process: u16,
    pub(super) finished: u16,
    external_meal: u16,
}

const COMPACT: Profile = Profile {
    tier: FeedTier::Compact,
    lane: 13,
    turn: 7,
    half: 7,
    depth: 39,
    receiving: 14,
    dispatch: 10,
    wing_height: 5,
    core_height: 14,
    corn: 20,
    meal: 14,
    process: 6,
    finished: 12,
    external_meal: 24,
};

const COUNTY: Profile = Profile {
    tier: FeedTier::County,
    lane: 17,
    turn: 9,
    half: 9,
    depth: 50,
    receiving: 16,
    dispatch: 13,
    wing_height: 6,
    core_height: 19,
    corn: 40,
    meal: 28,
    process: 12,
    finished: 24,
    external_meal: 54,
};

pub(super) fn fit(
    world: &RegionalWorld,
    accepted: &FeedAtlas,
    grain: &GrainElevator,
    road: Leg,
) -> Option<(FeedMill, BTreeMap<Point, FeedTile>)> {
    let roll = sample(world.seed(), ROLL, grain.id.x, grain.id.y);
    let profiles = if roll & 1 == 0 {
        [COUNTY, COMPACT]
    } else {
        [COMPACT, COUNTY]
    };
    for profile in profiles {
        for inward in [grain.inward, grain.inward.map(|axis| -axis)] {
            let adjacent = Frame {
                origin: grain.farm.access,
                inward,
            };
            let centered = adjacent.local(grain.id).x;
            for offset in ROAD_PROBES {
                let side = if roll & 2 == 0 { offset } else { -offset };
                let frame = adjacent.shift(centered + side);
                if let Some((mut plan, cells)) =
                    fit_compound(world, accepted, grain, frame, road, profile)
                    && let Some(route) = deliver(world, road, grain.exit, plan.entrance)
                {
                    plan.delivery_route = route;
                    return Some((plan, cells));
                }
            }
        }
    }
    None
}

fn fit_compound(
    world: &RegionalWorld,
    accepted: &FeedAtlas,
    grain: &GrainElevator,
    frame: Frame,
    road: Leg,
    profile: Profile,
) -> Option<(FeedMill, BTreeMap<Point, FeedTile>)> {
    let lane = profile.lane;
    let edge = |x| road_edge(world, frame, road, x);
    let enter_y = edge(-lane)?;
    let exit_y = edge(lane)?;
    let walk_y = edge(0)?;
    let apron_start = edge(-lane - 2)?.max(edge(lane + 2)?) + 4;
    let front = apron_start + 5;
    let rear_lane = front + profile.depth + 8;
    let grade = world.atlas().sample(frame.at(0, front))?.elevation_m;
    // Refuse expensive tests on a pad that already fails at its signed bounds.
    for y in [apron_start, rear_lane + 2] {
        for x in [-lane - 2, 0, lane + 2] {
            if !clear(world, accepted, frame.at(x, y), grade) {
                return None;
            }
        }
    }

    let mut staff = vec![Point::new(0, walk_y)];
    append_line(&mut staff, Point::new(0, front + 1));
    let staff_route = project(frame, staff);
    let truck_route = truck_path(frame, lane, rear_lane, profile.turn, enter_y, exit_y);
    if !valid_grade(world, &staff_route) || !valid_grade(world, &truck_route) {
        return None;
    }
    let interior = Interior::fit(frame, front, profile)?;
    let entrance = *truck_route.first()?;
    let exit = *truck_route.last()?;
    let corn_truck = frame.at(-lane, frame.local(interior.receiving_doors[0]).y);
    let meal_truck = frame.at(-lane, frame.local(interior.receiving_doors[1]).y);
    let finished_truck = frame.at(lane, frame.local(interior.dispatch_door).y);
    let mut previous = 0;
    for point in [corn_truck, meal_truck, finished_truck] {
        let index = truck_route.iter().position(|&p| p == point)?;
        if index <= previous || index + 1 >= truck_route.len() {
            return None;
        }
        previous = index;
    }

    let mut cells = BTreeMap::new();
    for y in apron_start..=rear_lane + 2 {
        for x in -lane - 2..=lane + 2 {
            cells.insert(frame.at(x, y), FeedTile::Ground);
        }
    }
    // Five metres of paved roadway support the signed through loop and its
    // turns. Original county asphalt is excluded from both stamped mouths.
    for &point in &truck_route {
        for y in -2i32..=2 {
            for x in -2i32..=2 {
                if x.abs() + y.abs() > 2 {
                    continue;
                }
                let p = Point::new(point.x + x, point.y + y);
                if frame.local(p).y >= apron_start || !retained_road(world, road, p) {
                    cells.insert(p, FeedTile::Vehicle);
                }
            }
        }
    }
    for &point in staff_route.iter().skip(1) {
        if !retained_road(world, road, point)
            && cells.insert(point, FeedTile::Staff) == Some(FeedTile::Vehicle)
        {
            return None;
        }
    }
    let floor = interior.plan.resolved_storeys.as_ref()?.floor(0)?;
    for cell in &floor.cells {
        let role = match cell.kind {
            FloorCellKind::Wall => FeedTile::Wall,
            FloorCellKind::Door => FeedTile::Door,
            FloorCellKind::Room(room) if floor.props.iter().any(|p| p.point == cell.point) => {
                FeedTile::Fixture(room)
            }
            FloorCellKind::Room(room) => FeedTile::Room(room),
            FloorCellKind::Opening => return None,
        };
        if !matches!(
            cells.insert(cell.point, role),
            Some(FeedTile::Ground | FeedTile::Staff)
        ) {
            return None;
        }
    }
    if cells
        .keys()
        .any(|&point| !clear(world, accepted, point, grade))
        || !valid_grade(world, &interior.operating_route)
    {
        return None;
    }

    Some((
        FeedMill {
            id: interior.plan.id,
            source: grain.id,
            corn: interior.corn,
            meal: interior.meal,
            process: interior.process,
            finished: interior.finished,
            external_meal_capacity: profile.external_meal,
            delivery_route: Vec::new(),
            entrance,
            exit,
            truck_route,
            corn_truck,
            meal_truck,
            finished_truck,
            staff_route,
            operating_route: interior.operating_route,
            receiving_doors: interior.receiving_doors,
            dispatch_door: interior.dispatch_door,
            building: interior.plan,
            volumes: interior.volumes,
            equipment: interior.equipment,
            inward: frame.inward,
            tier: profile.tier,
        },
        cells,
    ))
}

pub(in crate::regional) fn retained_road(world: &RegionalWorld, road: Leg, p: Point) -> bool {
    if !road.covers(p) || !world.atlas().county_road(p) {
        return false;
    }
    let tile = world.tile(p);
    tile.terrain == Terrain::Road && tile.feature.is_none()
}

pub(in crate::regional) fn road_edge(
    world: &RegionalWorld,
    frame: Frame,
    road: Leg,
    x: i32,
) -> Option<i32> {
    let a = frame.local(road.from);
    let b = frame.local(road.to);
    let [left, right] = if a.x < b.x { [a, b] } else { [b, a] };
    if x < left.x + 6 || x > right.x - 6 {
        return None;
    }
    let rise = i64::from(x - left.x) * i64::from(right.y - left.y) / i64::from(right.x - left.x);
    let center = left.y + i32::try_from(rise).ok()?;
    (center - 8..=center + 8)
        .rev()
        .find(|&y| retained_road(world, road, frame.at(x, y)))
}

fn clear(world: &RegionalWorld, accepted: &FeedAtlas, point: Point, grade: u16) -> bool {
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

pub(in crate::regional) fn valid_grade(world: &RegionalWorld, route: &[Point]) -> bool {
    let mut last: Option<u16> = None;
    route.iter().all(|&point| {
        world.atlas().sample(point).is_some_and(|land| {
            let grade = land.elevation_m;
            let reachable = last.is_none_or(|old| old.abs_diff(grade) <= 1);
            last = Some(grade);
            reachable && !land.water
        })
    })
}

pub(in crate::regional) fn deliver(
    world: &RegionalWorld,
    road: Leg,
    start: Point,
    goal: Point,
) -> Option<Vec<Point>> {
    let distance = |a: Point, b: Point| a.x.abs_diff(b.x) + a.y.abs_diff(b.y);
    let limit = distance(start, goal).saturating_add(24);
    let start_grade = world.atlas().sample(start)?.elevation_m;
    let mut parents = BTreeMap::from([(start, start)]);
    let mut pending = VecDeque::from([(start, start_grade)]);
    while let Some((point, grade)) = pending.pop_front() {
        if point == goal {
            let mut path = vec![goal];
            let mut current = goal;
            while current != start {
                current = parents[&current];
                path.push(current);
            }
            path.reverse();
            return (path.len() > 1).then_some(path);
        }
        for [dx, dy] in DIRS {
            let next = Point::new(point.x + dx, point.y + dy);
            if parents.contains_key(&next)
                || distance(start, next) + distance(next, goal) > limit
                || !retained_road(world, road, next)
            {
                continue;
            }
            let Some(land) = world.atlas().sample(next) else {
                continue;
            };
            if !land.water && grade.abs_diff(land.elevation_m) <= 1 {
                parents.insert(next, point);
                pending.push_back((next, land.elevation_m));
            }
        }
    }
    None
}

pub(in crate::regional) fn truck_path(
    frame: Frame,
    lane: i32,
    back: i32,
    turn: i32,
    enter: i32,
    exit: i32,
) -> Vec<Point> {
    let tangent = back - turn;
    let mut quarter = vec![Point::new(-lane, tangent)];
    for step in 1..=turn {
        let height = ((turn * turn - (turn - step).pow(2)) as u32).isqrt() as i32;
        append_line(&mut quarter, Point::new(-lane + step, tangent + height));
    }
    let mut path = vec![Point::new(-lane, enter)];
    append_line(&mut path, quarter[0]);
    path.extend(quarter.iter().copied().skip(1));
    append_line(&mut path, Point::new(lane - turn, back));
    path.extend(quarter.iter().rev().skip(1).map(|p| Point::new(-p.x, p.y)));
    append_line(&mut path, Point::new(lane, exit));
    project(frame, path)
}

pub(in crate::regional) fn append_line(path: &mut Vec<Point>, goal: Point) {
    let Some(mut at) = path.last().copied() else {
        path.push(goal);
        return;
    };
    let dy = (goal.y - at.y).signum();
    for _ in 0..at.y.abs_diff(goal.y) {
        at.y += dy;
        path.push(at);
    }
    let dx = (goal.x - at.x).signum();
    for _ in 0..at.x.abs_diff(goal.x) {
        at.x += dx;
        path.push(at);
    }
}

pub(in crate::regional) fn project(frame: Frame, path: Vec<Point>) -> Vec<Point> {
    path.into_iter()
        .map(|point| frame.at(point.x, point.y))
        .collect()
}
