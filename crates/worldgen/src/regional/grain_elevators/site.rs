use std::collections::BTreeMap;

use crate::{Point, Terrain, region::LandUse, sample};

use super::super::{RegionalWorld, roads::Leg};
use super::{
    FarmsteadSite, GrainAtlas, GrainElevator, GrainSilo, GrainStation, GrainTier, GrainTile,
};

const SITE_STYLE: u64 = 0xada8_7595_8862_d350;
const ROAD_PROBES: [i32; 5] = [0, 34, -34, 68, -68];
const FIELD_PROBES: [[i32; 2]; 7] = [
    [23, -17],
    [-23, -17],
    [0, -40],
    [15, -38],
    [-15, -38],
    [30, -29],
    [-30, -29],
];

#[derive(Clone, Copy)]
struct Frame {
    origin: Point,
    inward: [i32; 2],
}

impl Frame {
    fn opposite_farm(farm: FarmsteadSite) -> Option<Self> {
        let inward = [
            (farm.access.x - farm.yard.x).signum(),
            (farm.access.y - farm.yard.y).signum(),
        ];
        (inward[0].abs() + inward[1].abs() == 1).then_some(Self {
            origin: farm.access,
            inward,
        })
    }

    fn at(self, x: i32, y: i32) -> Point {
        let [dx, dy] = self.inward;
        Point::new(
            self.origin.x + dy * x + dx * y,
            self.origin.y - dx * x + dy * y,
        )
    }

    fn local(self, point: Point) -> Point {
        let x = point.x - self.origin.x;
        let y = point.y - self.origin.y;
        let [dx, dy] = self.inward;
        Point::new(x * dy - y * dx, x * dx + y * dy)
    }

    fn shift(self, x: i32) -> Self {
        Self {
            origin: self.at(x, 0),
            ..self
        }
    }
}

#[derive(Clone, Copy)]
struct Profile {
    tier: GrainTier,
    lane: i32,
    back: i32,
    turn: i32,
    walk: i32,
    loadout: i32,
    tower: i32,
    bin_row: i32,
    bin_columns: &'static [i32],
    bin_radius: u8,
    bin_height: u8,
    field_width: i32,
    field_depth: i32,
    capacity: u16,
}

const COMPACT: Profile = Profile {
    tier: GrainTier::Compact,
    lane: 11,
    back: 29,
    turn: 6,
    walk: 0,
    loadout: 20,
    tower: 24,
    bin_row: 13,
    bin_columns: &[-4, 4],
    bin_radius: 3,
    bin_height: 8,
    field_width: 9,
    field_depth: 8,
    capacity: 24,
};

const COUNTY: Profile = Profile {
    tier: GrainTier::County,
    lane: 18,
    back: 38,
    turn: 8,
    walk: 5,
    loadout: 24,
    tower: 28,
    bin_row: 16,
    bin_columns: &[-10, 0, 10],
    bin_radius: 4,
    bin_height: 11,
    field_width: 13,
    field_depth: 10,
    capacity: 40,
};

struct Field {
    address: Point,
    rows: Vec<Point>,
    cells: Vec<Point>,
}

pub(super) fn fit(
    world: &RegionalWorld,
    accepted: &GrainAtlas,
    farm: FarmsteadSite,
    road: Leg,
) -> Option<(GrainElevator, BTreeMap<Point, GrainTile>)> {
    let near_farm = Frame::opposite_farm(farm)?;
    let roll = sample(world.seed(), SITE_STYLE, farm.id.x, farm.id.y);
    let order = if roll & 1 == 0 {
        [COUNTY, COMPACT]
    } else {
        [COMPACT, COUNTY]
    };
    for profile in order {
        let Some(field) = field(world, accepted, near_farm, profile, roll & 2 == 0) else {
            continue;
        };
        for offset in ROAD_PROBES {
            if let Some((mut plan, mut cells)) = compound(
                world,
                accepted,
                near_farm.shift(offset),
                road,
                farm,
                profile,
            ) {
                if field.cells.iter().any(|point| cells.contains_key(point)) {
                    continue;
                }
                plan.field = field.address;
                plan.field_capacity = u16::try_from(field.rows.len()).ok()?;
                plan.field_rows = field.rows;
                for point in field.cells {
                    let old = cells.insert(point, GrainTile::Crop);
                    debug_assert!(old.is_none());
                }
                return Some((plan, cells));
            }
        }
    }
    None
}

fn field(
    world: &RegionalWorld,
    accepted: &GrainAtlas,
    frame: Frame,
    profile: Profile,
    east_first: bool,
) -> Option<Field> {
    let half = profile.field_width / 2;
    FIELD_PROBES.into_iter().find_map(|[side, near]| {
        let x = if east_first { side } else { -side };
        let address = frame.at(x, near);
        let grade = world.atlas().sample(address)?.elevation_m;
        let mut rows = Vec::new();
        let mut cells = Vec::new();
        for row in 0..profile.field_depth {
            for column in -half..=half {
                let point = frame.at(x + column, near - row);
                let land = world.atlas().sample(point)?;
                if land.land_use != LandUse::Cropland || !clear(world, accepted, point, grade, 3) {
                    return None;
                }
                if row % 2 == 0 {
                    rows.push(point);
                }
                cells.push(point);
            }
        }
        rows.sort_unstable();
        Some(Field {
            address,
            rows,
            cells,
        })
    })
}

fn compound(
    world: &RegionalWorld,
    accepted: &GrainAtlas,
    frame: Frame,
    road: Leg,
    farm: FarmsteadSite,
    profile: Profile,
) -> Option<(GrainElevator, BTreeMap<Point, GrainTile>)> {
    let lane = profile.lane;
    let edge = |x| county_edge(world, frame, road, x);
    let enter_y = edge(-lane)?;
    let exit_y = edge(lane)?;
    let walk_y = edge(profile.walk)?;
    // Both widened mouths stay outside the platform until the signed road
    // shoulder passes the full width of the compound.
    let front = (edge(-lane - 2)?.max(edge(lane + 2)?)) + 4;
    let back = front + profile.back;
    let grade = world.atlas().sample(frame.at(0, front))?.elevation_m;
    // Check the far end and all four main corners before expanding the yard.
    for point in [
        frame.at(0, front),
        frame.at(-lane - 2, front),
        frame.at(lane + 2, front),
        frame.at(-lane - 2, back),
        frame.at(lane + 2, back),
    ] {
        if !clear(world, accepted, point, grade, 4) {
            return None;
        }
    }

    let truck_route = truck_path(frame, lane, back, profile.turn, enter_y, exit_y);
    let entrance = *truck_route.first()?;
    let exit = *truck_route.last()?;
    let intake_at = Point::new(-lane + 3, front + 6);
    let loadout_at = Point::new(lane - 3, front + profile.loadout);
    let intake = station(frame, intake_at, 1, profile.capacity);
    let loadout = station(frame, loadout_at, -1, profile.capacity / 3);

    let walk = |to: Point, side: i32| {
        let mut route = vec![Point::new(profile.walk, walk_y)];
        append_line(&mut route, Point::new(profile.walk, to.y));
        append_line(&mut route, Point::new(to.x + side, to.y));
        project(frame, route)
    };
    let staff_route = walk(loadout_at, -1);
    let intake_route = walk(intake_at, 1);

    if [&truck_route, &staff_route, &intake_route]
        .into_iter()
        .any(|route| !valid_grade(world, route))
    {
        return None;
    }

    let mut cells = BTreeMap::new();
    for y in front..=back + 2 {
        for x in -lane - 2..=lane + 2 {
            cells.insert(frame.at(x, y), GrainTile::Ground);
        }
    }

    // Five-metre lane, with a rounded shoulder following the actual turning
    // centerline. Preserve all original county asphalt under either mouth.
    for &point in &truck_route {
        for oy in -2i32..=2 {
            for ox in -2i32..=2 {
                if ox.abs() + oy.abs() <= 2 {
                    let paving = Point::new(point.x + ox, point.y + oy);
                    if frame.local(paving).y >= front || !retained_road(world, road, paving) {
                        cells.insert(paving, GrainTile::Vehicle);
                    }
                }
            }
        }
    }

    let mut scale = Vec::new();
    for y in front + 2..=front + 8 {
        for x in -lane - 1..=-lane + 1 {
            let point = frame.at(x, y);
            if cells.insert(point, GrainTile::Scale) != Some(GrainTile::Vehicle) {
                return None;
            }
            scale.push(point);
        }
    }

    for &point in staff_route.iter().chain(&intake_route).skip(1) {
        if retained_road(world, road, point) {
            continue;
        }
        if matches!(
            cells.insert(point, GrainTile::Staff),
            Some(GrainTile::Vehicle | GrainTile::Scale)
        ) {
            return None;
        }
    }
    for (station, role) in [(intake, GrainTile::Intake), (loadout, GrainTile::Loadout)] {
        if cells.insert(station.point, role) != Some(GrainTile::Ground)
            || cells.get(&station.stand) != Some(&GrainTile::Staff)
        {
            return None;
        }
    }

    let radius = i32::from(profile.bin_radius);
    let mut bins = Vec::new();
    for &column in profile.bin_columns {
        let center = frame.at(column, front + profile.bin_row);
        bins.push(GrainSilo {
            center,
            radius: profile.bin_radius,
            height: profile.bin_height,
        });
        // Include occupied partial squares at the circular wall, leaving
        // the corners of its bounding box open for walking.
        for y in -radius..=radius {
            for x in -radius..=radius {
                let nearest = |value: i32| (value.abs() * 2 - 1).max(0);
                if nearest(x).pow(2) + nearest(y).pow(2) <= (2 * radius).pow(2)
                    && cells.insert(
                        frame.at(column + x, front + profile.bin_row + y),
                        GrainTile::Silo,
                    ) != Some(GrainTile::Ground)
                {
                    return None;
                }
            }
        }
    }

    let tower = frame.at(0, front + profile.tower);
    if cells.insert(tower, GrainTile::Tower) != Some(GrainTile::Ground) {
        return None;
    }
    if cells
        .keys()
        .any(|&point| !clear(world, accepted, point, grade, 4))
    {
        return None;
    }

    Some((
        GrainElevator {
            id: frame.at(0, front),
            farm,
            field: Point::new(0, 0),
            field_capacity: 0,
            field_rows: Vec::new(),
            intake,
            loadout,
            truck_route,
            entrance,
            exit,
            scale,
            staff_route,
            intake_route,
            bins,
            tower,
            inward: frame.inward,
            tier: profile.tier,
        },
        cells,
    ))
}

fn retained_road(world: &RegionalWorld, road: Leg, point: Point) -> bool {
    if !road.covers(point) || !world.atlas().county_road(point) {
        return false;
    }
    let tile = world.tile(point);
    tile.terrain == Terrain::Road && tile.feature.is_none()
}

fn county_edge(world: &RegionalWorld, frame: Frame, road: Leg, x: i32) -> Option<i32> {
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

fn clear(
    world: &RegionalWorld,
    accepted: &GrainAtlas,
    point: Point,
    grade: u16,
    relief: u16,
) -> bool {
    let Some(land) = world.atlas().sample(point) else {
        return false;
    };
    if land.settlement.is_some()
        || land.elevation_m.abs_diff(grade) > relief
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

fn valid_grade(world: &RegionalWorld, route: &[Point]) -> bool {
    let mut last: Option<u16> = None;
    route.iter().all(|&point| {
        world.atlas().sample(point).is_some_and(|land| {
            let grade = land.elevation_m;
            let gentle = last.is_none_or(|prev| prev.abs_diff(grade) <= 1);
            last = Some(grade);
            gentle && !land.water
        })
    })
}

fn station(frame: Frame, local: Point, side: i32, capacity: u16) -> GrainStation {
    let point = frame.at(local.x, local.y);
    let stand = frame.at(local.x + side, local.y);
    let facing = match (stand.x - point.x, stand.y - point.y) {
        (0, -1) => 0,
        (1, 0) => 1,
        (0, 1) => 2,
        (-1, 0) => 3,
        _ => unreachable!(),
    };
    GrainStation {
        point,
        stand,
        facing,
        capacity,
    }
}

fn truck_path(frame: Frame, lane: i32, back: i32, turn: i32, enter: i32, exit: i32) -> Vec<Point> {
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

fn append_line(path: &mut Vec<Point>, goal: Point) {
    let Some(mut point) = path.last().copied() else {
        path.push(goal);
        return;
    };
    let dy = (goal.y - point.y).signum();
    for _ in 0..point.y.abs_diff(goal.y) {
        point.y += dy;
        path.push(point);
    }
    let dx = (goal.x - point.x).signum();
    for _ in 0..point.x.abs_diff(goal.x) {
        point.x += dx;
        path.push(point);
    }
}

fn project(frame: Frame, path: Vec<Point>) -> Vec<Point> {
    path.into_iter().map(|p| frame.at(p.x, p.y)).collect()
}

#[cfg(test)]
mod tests {
    use super::{COMPACT, COUNTY, Frame, Point, truck_path};
    use std::collections::BTreeSet;

    #[test]
    fn rounded_freight_centreline_has_distinct_mouths_in_all_orientations() {
        for profile in [COMPACT, COUNTY] {
            for inward in [[0, 1], [-1, 0], [0, -1], [1, 0]] {
                let frame = Frame {
                    origin: Point::new(-54, 119),
                    inward,
                };
                let lane = profile.lane;
                let back = profile.back;
                let turn = profile.turn;
                let route = truck_path(frame, lane, back, turn, -4, 6);
                assert_eq!(route[0], frame.at(-lane, -4));
                assert_eq!(route.last(), Some(&frame.at(lane, 6)));
                assert_eq!(
                    route.iter().copied().collect::<BTreeSet<_>>().len(),
                    route.len()
                );
                assert!(
                    route
                        .windows(2)
                        .all(|p| { p[0].x.abs_diff(p[1].x) + p[0].y.abs_diff(p[1].y) == 1 })
                );
                assert!(route.contains(&frame.at(-lane + turn, back)));
                assert!(route.contains(&frame.at(lane - turn, back)));
                assert!(!route.contains(&frame.at(-lane, back)));
                assert!(!route.contains(&frame.at(lane, back)));
            }
        }
    }
}
