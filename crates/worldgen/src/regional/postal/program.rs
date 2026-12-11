use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};

use crate::{
    BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    storeys::{FloorCellKind, FloorPlan},
};

use super::{PostalBranch, PostalFixture, PostalFixtureKind, PostalTier};

const CARDINAL: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

pub(super) fn offset(p: Point, [dx, dy]: [i32; 2], size: i32) -> Point {
    Point::new(p.x + dx * size, p.y + dy * size)
}

#[derive(Clone, Copy)]
struct Frame {
    door: Point,
    inward: [i32; 2],
    right: [i32; 2],
    left_wall: i32,
    right_wall: i32,
    back_wall: i32,
}

impl Frame {
    fn new(plan: &BuildingPlan, inward: [i32; 2], mirror: i32) -> Option<Self> {
        let [dx, dy] = inward;
        let mut frame = Self {
            door: plan.door,
            inward,
            right: [dy * mirror, -dx * mirror],
            left_wall: i32::MAX,
            right_wall: i32::MIN,
            back_wall: 0,
        };
        let floor = plan.resolved_storeys.as_ref()?.floor(0)?;
        if plan.storeys != 1
            || !floor.edges.is_empty()
            || floor.cell(frame.door) != Some(FloorCellKind::Door)
        {
            return None;
        }
        for cell in &floor.cells {
            let (x, y) = frame.local(cell.point);
            if y < 0 {
                return None;
            }
            frame.left_wall = frame.left_wall.min(x);
            frame.right_wall = frame.right_wall.max(x);
            frame.back_wall = frame.back_wall.max(y);
        }
        let width = frame.right_wall - frame.left_wall + 1;
        if frame.left_wall > -4
            || frame.right_wall < 4
            || frame.back_wall < 8
            || (width * (frame.back_wall + 1)) as usize != floor.cells.len()
        {
            return None;
        }
        Some(frame)
    }

    fn local(self, point: Point) -> (i32, i32) {
        let along =
            |[dx, dy]: [i32; 2]| (point.x - self.door.x) * dx + (point.y - self.door.y) * dy;
        (along(self.right), along(self.inward))
    }

    fn at(self, across: i32, depth: i32) -> Point {
        offset(offset(self.door, self.right, across), self.inward, depth)
    }

    fn fixture(self, kind: PostalFixtureKind, x: i32, y: i32, side: [i32; 2]) -> PostalFixture {
        let at = self.at(x, y);
        let facing = CARDINAL.iter().position(|&step| step == side).unwrap() as u8;
        PostalFixture {
            at,
            approach: offset(at, side, 1),
            facing,
            kind,
        }
    }
}

pub(super) fn fit(
    former: &BuildingPlan,
    inward: [i32; 2],
    mirror: i32,
    street_to_entrance: Vec<Point>,
    staff_walk: impl FnOnce(Point, [i32; 2]) -> Option<Vec<Point>>,
) -> Option<(BuildingPlan, PostalBranch)> {
    use FloorCellKind::{Door, Room, Wall};
    use PostalFixtureKind::{Dispatch, Intake, Lockers, Sort};

    let frame = Frame::new(former, inward, mirror)?;
    let entrance = *street_to_entrance.last()?;
    let (across, depth) = frame.local(entrance);
    if depth != 0 || across <= frame.left_wall || across >= frame.right_wall {
        return None;
    }
    let tier = if frame.back_wall >= 10 {
        PostalTier::District
    } else {
        PostalTier::Local
    };
    let counter_line = if tier == PostalTier::District { 5 } else { 4 };
    let wall_side = frame.right_wall;
    let side_exit = frame.at(wall_side, counter_line + 2);
    let staff_approach = staff_walk(side_exit, frame.right);
    let staff_door = frame.at(3, counter_line);
    let bath_edge = frame.left_wall + 3;
    let bath_front = frame.back_wall - 2;
    let fixtures = vec![
        frame.fixture(Intake, -1, counter_line, inward.map(|axis| -axis)),
        frame.fixture(Lockers, frame.left_wall + 1, 2, frame.right),
        frame.fixture(
            Sort,
            (bath_edge + 1).max(-2),
            counter_line + 2,
            inward.map(|axis| -axis),
        ),
        frame.fixture(
            Dispatch,
            wall_side - 1,
            counter_line + 1,
            frame.right.map(|axis| -axis),
        ),
    ];
    let intake = fixtures[0];
    let mut plan = former.clone();
    plan.id = entrance;
    plan.door = entrance;
    plan.supply = offset(entrance, inward, 1);
    let storeys = plan.resolved_storeys.as_mut()?;
    storeys.id = entrance;
    let floor = storeys.floors.first_mut()?;
    for cell in &mut floor.cells {
        let (x, y) = frame.local(cell.point);
        cell.kind = if cell.point == entrance
            || cell.point == staff_door
            || staff_approach.is_some() && cell.point == side_exit
        {
            Door
        } else if y == 0 || y == frame.back_wall || x == frame.left_wall || x == wall_side {
            Wall
        } else if cell.point == intake.at {
            Room(RoomKind::Service)
        } else if y == counter_line || (x < bath_edge && y == bath_front) {
            Wall
        } else if x == bath_edge && y >= bath_front {
            if y == frame.back_wall - 1 { Door } else { Wall }
        } else if x < bath_edge && y > bath_front {
            Room(RoomKind::Bath)
        } else if y < counter_line {
            Room(RoomKind::Reception)
        } else if x >= wall_side - 3 {
            Room(RoomKind::Storage)
        } else {
            Room(RoomKind::Staff)
        };
    }
    floor.props = fixtures
        .iter()
        .map(|fixture| PropSlot {
            point: fixture.at,
            role: match fixture.kind {
                Intake => PropRole::Counter,
                Lockers | Dispatch => PropRole::Shelf,
                Sort => PropRole::Table,
            },
            facing: fixture.facing,
        })
        .collect();
    let stand = fixtures
        .iter()
        .map(|fixture| fixture.approach)
        .collect::<BTreeSet<_>>();
    let occupied = floor
        .props
        .iter()
        .map(|prop| prop.point)
        .collect::<BTreeSet<_>>();
    if stand.len() != fixtures.len()
        || !stand.is_disjoint(&occupied)
        || occupied.len() != fixtures.len()
        || fixtures
            .iter()
            .any(|f| !matches!(floor.cell(f.at), Some(Room(_))))
    {
        return None;
    }
    let mut routes = BTreeMap::new();
    for fixture in &fixtures {
        let is_public = matches!(fixture.kind, Intake | Lockers);
        let start = if is_public { entrance } else { staff_door };
        let same_side = |p| (frame.local(p).1 < counter_line) == is_public || p == start;
        let path = walk(floor, start, fixture.approach, &occupied, same_side)?;
        routes.insert(fixture.kind, path);
        if !is_public
            && walk(floor, entrance, fixture.approach, &occupied, |p| {
                p != staff_door
            })
            .is_some()
        {
            return None;
        }
    }
    walk(floor, entrance, staff_door, &occupied, |p| {
        frame.local(p).1 <= counter_line
    })?;
    if staff_approach.is_some() {
        walk(floor, side_exit, fixtures[3].approach, &occupied, |p| {
            frame.local(p).1 > counter_line
        })?;
    }
    plan.props.clone_from(&floor.props);
    plan.room_tiles = floor
        .cells
        .iter()
        .filter_map(|cell| match cell.kind {
            Room(kind) => Some((cell.point, kind)),
            Door => Some((cell.point, RoomKind::Circulation)),
            _ => None,
        })
        .collect();
    plan.room_tiles
        .sort_unstable_by_key(|(point, _)| (point.y, point.x));
    let branch = PostalBranch {
        id: plan.id,
        tier,
        entrance: plan.door,
        staff_door,
        fixtures,
        street_to_entrance,
        staff_approach,
        collection: None,
        amenities: Vec::new(),
        routes,
    };
    Some((plan, branch))
}

fn walk(
    floor: &FloorPlan,
    start: Point,
    goal: Point,
    occupied: &BTreeSet<Point>,
    allowed: impl Fn(Point) -> bool,
) -> Option<Vec<Point>> {
    let mut previous = BTreeMap::from([(start, start)]);
    let mut queue = VecDeque::from([start]);
    while let Some(point) = queue.pop_front() {
        if point == goal {
            let mut path = vec![goal];
            while *path.last()? != start {
                path.push(previous[path.last()?]);
            }
            path.reverse();
            return Some(path);
        }
        for side in CARDINAL {
            let next = offset(point, side, 1);
            if floor.cell(next).is_some_and(FloorCellKind::walkable)
                && floor.edge_between(point, next).is_none()
                && !occupied.contains(&next)
                && allowed(next)
                && let Entry::Vacant(entry) = previous.entry(next)
            {
                entry.insert(point);
                queue.push_back(next);
            }
        }
    }
    None
}
