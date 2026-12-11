//! Two independently owned two-storey homes on the same continuous frontage.

use super::*;
use worldgen::{region::SettlementKind, regional::AttachedHomes, storeys::FloorEdgeKind};

const CAPTURES: [&str; 7] = [
    "01-attached-street.png",
    "02-first-front-door.png",
    "03-first-upstairs-bedroom.png",
    "04-second-front-door.png",
    "05-private-stair.png",
    "06-restored-upstairs-bedroom.png",
    "07-back-on-the-street.png",
];

const JOG_CAPTURES: [&str; 7] = [
    CAPTURES[0],
    CAPTURES[1],
    CAPTURES[2],
    CAPTURES[3],
    "05-kitchen-across-the-bay.png",
    CAPTURES[5],
    CAPTURES[6],
];

const COMPACT_JOG_CAPTURES: [&str; 8] = [
    JOG_CAPTURES[0],
    JOG_CAPTURES[1],
    JOG_CAPTURES[2],
    JOG_CAPTURES[3],
    JOG_CAPTURES[4],
    JOG_CAPTURES[5],
    JOG_CAPTURES[6],
    "03b-bedroom-above-neighbors-kitchen.png",
];
pub(super) struct Group {
    homes: AttachedHomes,
    lower_doors: [Vec<Door>; 2],
    kitchen: Option<Kitchen>,
}

impl Group {
    pub(super) fn captures(&self) -> &'static [&'static str] {
        if self.kitchen.is_some() && self.homes.bays[0].compact {
            &COMPACT_JOG_CAPTURES
        } else if self.kitchen.is_some() {
            &JOG_CAPTURES
        } else {
            &CAPTURES
        }
    }
}
struct Kitchen {
    index: usize,
    point: Point,
    doors: Vec<Door>,
    upstairs_doors: Vec<Door>,
}

pub(super) fn select(world: &RegionalWorld, jogged: bool, door: Option<Point>) -> Option<Visit> {
    if let Some(door) = door {
        let group = world.attached_homes_at(door)?;
        if !group.bays.iter().any(|b| b.compact && b.door == door) {
            return None;
        }
        return visit(world, group, jogged, Some(door));
    }
    let example = match (world.seed(), jogged) {
        (42, true) => Some(Point::new(52004, -213124)),
        (42, false) => Some(Point::new(52144, -212954)),
        (101, false) => Some(Point::new(43501, -205368)),
        _ => None,
    };
    if let Some(group) = example.and_then(|at| world.attached_homes_at(at))
        && (jogged || group.bays.len() <= 4 && group.bays[0].sidewalk.y > group.bays[0].door.y)
        && let Some(visit) = visit(world, group, jogged, None)
    {
        return Some(visit);
    }
    let mut tried = BTreeSet::new();
    for city in world
        .atlas()
        .settlements()
        .iter()
        .filter(|s| s.kind == SettlementKind::Metro)
    {
        for direction in [-1, 1] {
            let center = Point::new(city.center.x + direction * city.radius / 2, city.center.y);
            for r in 0i32..=30 {
                for dy in -r..=r {
                    for dx in -r..=r {
                        if dx.abs().max(dy.abs()) != r {
                            continue;
                        }
                        let probe = Point::new(center.x + 62 * dx, center.y + 62 * dy);
                        if let Some(group) = world.attached_homes_at(probe)
                            && tried.insert((group.settlement, group.block))
                            && group.bays[0].sidewalk.y > group.bays[0].door.y
                            && (3..=4).contains(&group.bays.len())
                            && let Some(visit) = visit(world, group, jogged, None)
                        {
                            return Some(visit);
                        }
                    }
                }
            }
        }
    }
    None
}

fn openable_route(floor: &FloorPlan, from: Point, to: Point) -> Option<Vec<Door>> {
    let path = route_crossings(from, to, false, |a, b| {
        clear(floor, b, |_| true)
            && floor
                .edge_between(a, b)
                .is_none_or(|edge| matches!(edge.kind, FloorEdgeKind::Door { .. }))
    })?;
    let at = |point| StoreyPosition {
        point,
        level: floor.level,
    };
    Some(
        std::iter::once(from)
            .chain(path.iter().copied())
            .zip(path.iter().copied())
            .filter(|(a, b)| {
                floor.cell(*b) == Some(FloorCellKind::Door)
                    || floor
                        .edge_between(*a, *b)
                        .is_some_and(|e| matches!(e.kind, FloorEdgeKind::Door { .. }))
            })
            .map(|(prev, p)| Door {
                from: at(prev),
                at: at(p),
            })
            .collect(),
    )
}

fn visit(
    world: &RegionalWorld,
    homes: AttachedHomes,
    jogged: bool,
    door: Option<Point>,
) -> Option<Visit> {
    // Select the seam nearest the middle of the row to keep every roof resident.
    let center = door.map_or(
        (homes.bays.first()?.min.x + homes.bays.last()?.max.x) / 2,
        |p| p.x,
    );
    if homes.bays.iter().any(|bay| bay.rear_wall_offsets != [0, 0]) != jogged {
        return None;
    }
    let units = homes
        .bays
        .windows(2)
        .filter(|pair| !jogged || pair[0].rear_wall_offsets[1] != 0)
        .min_by_key(|pair| ((pair[0].door.x + pair[1].door.x) / 2 - center).abs())?;
    let units = if jogged && units[0].rear_wall_offsets[1] > 0 {
        [&units[1], &units[0]]
    } else {
        [&units[0], &units[1]]
    };
    let [first, next] = units;
    let mut crossing = vec![first.sidewalk];
    crossing.extend(route_between(first.sidewalk, next.sidewalk, false, |p| {
        p.y == first.sidewalk.y
            && world.tile(p).terrain == worldgen::Terrain::Pavement
            && world.tile(p).walkable()
    })?);
    let mut stacks: Vec<Stack> = Vec::new();
    let mut lower_doors = Vec::new();
    let mut kitchen = None;
    for (index, bay) in units.iter().enumerate() {
        let plan = world
            .buildings_in_chunk(bay.door.chunk())
            .into_iter()
            .find(|p| p.id == bay.door)?;
        let storeys = plan.resolved_storeys.as_deref()?;
        let stair = *storeys.stairs.first()?;
        if storeys.stairs.len() != 1 || plan.dwellings.len() != 1 || stair.upper.level != 1 {
            return None;
        }
        let grade_floor = storeys.floor(0)?;
        let outside = |p: Point| p.x < bay.min.x || p.x >= bay.max.x;
        if jogged && (bay.rear_wall_offsets[0] < 0 || bay.rear_wall_offsets[1] > 0) {
            kitchen = Some(
                grade_floor
                    .cells
                    .iter()
                    .filter(|cell| {
                        outside(cell.point)
                            && cell.kind == FloorCellKind::Room(RoomKind::Kitchen)
                            && clear(grade_floor, cell.point, |_| false)
                    })
                    .find_map(|cell| {
                        let upstairs_doors = if bay.compact {
                            let neighbor = stacks.first()?;
                            let upper = neighbor.plan.resolved_storeys.as_ref()?.floor(1)?;
                            if upper.cell(cell.point) != Some(FloorCellKind::Room(RoomKind::Rest))
                                || !clear(upper, cell.point, |_| false)
                            {
                                return None;
                            }
                            let across = Point::new(
                                cell.point.x + if cell.point.x < bay.min.x { -1 } else { 1 },
                                cell.point.y,
                            );
                            if grade_floor
                                .edge_between(cell.point, across)
                                .is_none_or(|e| e.kind != FloorEdgeKind::Wall)
                            {
                                return None;
                            }
                            openable_route(upper, neighbor.stairs?.upper.point, cell.point)?
                        } else {
                            Vec::new()
                        };
                        Some(Kitchen {
                            upstairs_doors,
                            index,
                            point: cell.point,
                            doors: openable_route(grade_floor, bay.door, cell.point)?,
                        })
                    })?,
            );
        }
        lower_doors.push(openable_route(grade_floor, bay.door, stair.lower.point)?);
        let floor = storeys.floor(1)?;
        // Inspect the rear bedroom in a stepped pair so its changed depth is visible.
        let mut fixtures = floor.props.iter().collect::<Vec<_>>();
        if jogged {
            fixtures.sort_by_key(|p| manhattan(p.point, bay.rear_door));
        }
        let (fixture, point, internal) = fixtures
            .into_iter()
            .filter(|p| {
                floor.cell(p.point) == Some(FloorCellKind::Room(RoomKind::Rest))
                    && p.role == PropRole::Cot
            })
            .find_map(|prop| {
                [(-1, 0), (0, -1), (1, 0), (0, 1)]
                    .into_iter()
                    .find_map(|(dx, dy)| {
                        let p = Point::new(prop.point.x + dx, prop.point.y + dy);
                        if floor.cell(p) != Some(FloorCellKind::Room(RoomKind::Rest))
                            || !clear(floor, p, |_| false)
                        {
                            return None;
                        }
                        Some((prop.point, p, openable_route(floor, stair.upper.point, p)?))
                    })
            })?;
        let approach = Point::new(
            bay.door.x,
            bay.door.y + (bay.sidewalk.y - bay.door.y).signum(),
        );
        let flat = Flat {
            entry: Door {
                at: grade(bay.door),
                from: grade(approach),
            },
            internal,
            room: StoreyPosition { point, level: 1 },
            kind: RoomKind::Rest,
            fixture,
            donor: None,
        };
        stacks.push(Stack {
            approach,
            plan,
            stairs: Some(stair),
            flat,
        });
    }
    if kitchen.is_some() != jogged {
        return None;
    }
    let min = homes.bays.first()?.min;
    let max = homes.bays.last()?.max;
    Some(Visit {
        settlement: homes.settlement,
        min,
        max,
        crossing,
        stacks: stacks.try_into().ok()?,
        neighbors: homes
            .bays
            .iter()
            .filter(|bay| bay.door != first.door && bay.door != next.door)
            .map(|bay| grade(bay.door))
            .collect(),
        neighborhood: Neighborhood::Attached(Box::new(Group {
            homes,
            lower_doors: lower_doors.try_into().ok()?,
            kitchen,
        })),
    })
}

pub(super) fn script(visit: &Visit, group: &Group) -> VecDeque<Stage> {
    use Stage::*;
    let mut stages = VecDeque::from([Frame(0), Still(0)]);
    for (index, stack) in visit.stacks.iter().enumerate() {
        let door = stack.flat.entry;
        let stairs = stack.stairs.expect("attached home has a private stair");
        let owned = Area::Owned(index);
        if index == 1 {
            stages.push_back(Crossing(visit.crossing.clone()));
        }
        let photo = if index == 0 { 1 } else { 3 };
        stages.extend([
            Frontage(index, true),
            Frame(photo),
            Still(photo),
            StreetDoor(index),
            Gate(door),
            Walk(door.at, Area::Threshold),
        ]);
        let extension = group.kitchen.as_ref().filter(|k| k.index == index);
        if let Some(k) = extension {
            for gate in &k.doors {
                stages.extend([Walk(gate.from, owned), Gate(*gate)]);
            }
            stages.extend([
                Walk(grade(k.point), owned),
                KitchenExtension(index),
                Frame(4),
                Still(4),
                Walk(door.at, owned),
            ]);
        }
        for gate in group.lower_doors[index]
            .iter()
            .filter(|g| extension.is_none_or(|k| !k.doors.iter().any(|d| d.at == g.at)))
        {
            stages.extend([Walk(gate.from, owned), Gate(*gate)]);
        }
        stages.push_back(Walk(stairs.lower, owned));
        if index == 1 && group.kitchen.is_none() {
            stages.extend([Frame(4), Still(4)]);
        }
        stages.push_back(Stair(index, true));
        for gate in &stack.flat.internal {
            stages.extend([Walk(gate.from, owned), Gate(*gate)]);
        }
        stages.extend([Walk(stack.flat.room, owned), Observe(index)]);
        if index == 1 {
            stages.push_back(Save);
        }
        let photo = if index == 0 { 2 } else { 5 };
        stages.extend([Frame(photo), Still(photo), Walk(stairs.upper, owned)]);
        if index == 0
            && group.homes.bays[0].compact
            && let Some(kitchen) = &group.kitchen
        {
            for gate in &kitchen.upstairs_doors {
                if !stack.flat.internal.iter().any(|g| {
                    (g.at == gate.at && g.from == gate.from)
                        || (g.at == gate.from && g.from == gate.at)
                }) {
                    stages.extend([Walk(gate.from, owned), Gate(*gate)]);
                }
            }
            stages.extend([
                Walk(
                    StoreyPosition {
                        point: kitchen.point,
                        level: 1,
                    },
                    owned,
                ),
                AboveKitchen,
                Frame(7),
                Still(7),
                Walk(stairs.upper, owned),
            ]);
        }
        stages.extend([
            Stair(index, false),
            Walk(door.at, owned),
            Walk(door.from, Area::Threshold),
            Frontage(index, false),
        ]);
    }
    stages.extend([Frame(6), Still(6)]);
    stages
}

pub(super) fn check_front_door(
    world: &Sandbox,
    visit: &Visit,
    index: usize,
) -> Result<(), &'static str> {
    let stack = &visit.stacks[index];
    let entry = stack.flat.entry;
    let stair = stack.stairs.ok_or("missing private stair")?;
    let floor = stack
        .plan
        .resolved_storeys
        .as_ref()
        .and_then(|s| s.floor(0))
        .ok_or("missing occupied grade")?;
    if position(world) != entry.from
        || world.can_step_between(entry.from.point, entry.at.point)
        || world.door_open_at(entry.at)
        || visit.stacks[index..]
            .iter()
            .any(|other| world.door_open_at(other.flat.entry.at))
        || route_crossings(entry.from.point, stair.lower.point, false, |a, p| {
            floor.cell(p).is_some() && world.can_step_between(a, p)
        })
        .is_some()
    {
        return Err("a closed street entrance permitted access to a private stair");
    }
    Ok(())
}

const COMPACT_ROOM_ZOOM: f32 = 0.76;

pub(super) fn frame(visit: &Visit, actor: Vec3, index: usize) -> (Vec3, f32, &'static str) {
    let [a, b] = &visit.stacks;
    match index {
        7 => (
            actor,
            COMPACT_ROOM_ZOOM,
            "This upstairs bedroom stands directly above the next home's kitchen.",
        ),
        0 | 6 => {
            let row_center = ground(visit.min).midpoint(ground(visit.max));
            let span = (visit.max.x - visit.min.x) as f32;
            (
                row_center + Vec3::Y * 1.8,
                (span / 24.0 + 0.6).clamp(1.55, 3.6),
                if index == 0 {
                    "Several homes share a roofline. Each front door leads to its own stair."
                } else {
                    "Back on the sidewalk after visiting the two upstairs bedrooms."
                },
            )
        }
        1 | 3 => {
            let stack = if index == 1 { a } else { b };
            let focus = ground(stack.plan.id).lerp(actor, 0.12) + Vec3::Y * 1.4;
            (
                focus,
                1.05,
                if index == 1 {
                    "The first home has its own street entrance."
                } else {
                    "The next home opens from the same sidewalk."
                },
            )
        }
        2 => (
            actor.lerp(ground(a.flat.fixture), 0.45),
            1.0,
            "Upstairs in the first home. Its neighbor still has a closed front door.",
        ),
        4 if matches!(&visit.neighborhood, Neighborhood::Attached(g) if g.kitchen.is_some() && g.homes.bays[0].compact) => {
            (
                actor,
                COMPACT_ROOM_ZOOM,
                "This kitchen reaches under the bedroom we visited next door.",
            )
        }
        4 if matches!(&visit.neighborhood,Neighborhood::Attached(g) if g.kitchen.is_some()) => (
            actor,
            1.1,
            "This kitchen extends into the neighboring frontage. Its stepped party wall keeps the homes separate.",
        ),
        4 => (
            actor,
            1.0,
            "The second stair is inside this home, behind its street door.",
        ),
        _ => (
            actor.lerp(ground(b.flat.fixture), 0.45),
            1.0,
            "The checkpoint restored the bedroom inside the second home.",
        ),
    }
}

pub(super) fn report(
    report: &mut Value,
    group: &Group,
    world: &Sandbox,
) -> Result<(), &'static str> {
    if group
        .homes
        .bays
        .iter()
        .any(|b| world.door_open_at(grade(b.rear_door)))
    {
        return Err("a rear door opened on the private stair route");
    }
    if group.homes.bays[0].compact {
        let mut inspected = Vec::new();
        for bay in &group.homes.bays {
            let plan = world
                .buildings_in_chunk(bay.door.chunk())
                .into_iter()
                .find(|p| p.id == bay.door)
                .ok_or("missing compact plan in capture")?;
            let stack = plan
                .resolved_storeys
                .as_ref()
                .ok_or("missing compact storeys")?;
            let floors=stack.floors.iter().map(|f| {
                let supported=f.cells.iter().filter(|c|matches!(c.kind,FloorCellKind::Room(_))).count();
                let outside=f.cells.iter().filter(|c|c.point.x<bay.min.x || c.point.x>=bay.max.x).count();
                let mut counts=[0;3];
                for edge in &f.edges {
                    counts[match edge.kind { FloorEdgeKind::Wall=>0, FloorEdgeKind::Window=>1,FloorEdgeKind::Door{..}=>2}]+=1;
                }
                json!({"level":f.level,"supportedRoomCells":supported,"cellsOutsideNominalBay":outside,"wallEdges":counts[0],"windowEdges":counts[1],"doorEdges":counts[2]})
            }).collect::<Vec<_>>();
            inspected.push(json!({"door":bay.door,"floors":floors}));
        }
        report["inspectedPlans"] = json!(inspected);
        report["sharedEdges"] = json!(true);
    }
    report["block"] = json!(group.homes.block);
    report["bayWidth"] = json!(group.homes.bay_width);
    report["depth"] = json!(group.homes.depth);
    let bays=group.homes.bays.iter().map(|bay|json!({
        "door":bay.door, "sidewalk":bay.sidewalk, "min":bay.min, "maxExclusive":bay.max, "rearDoor":bay.rear_door,
        "mirrored":bay.mirrored, "gradeVariant":bay.grade_variant, "upperVariant":bay.upper_variant,
        "rearWallOffsets":bay.rear_wall_offsets,"jogStart":bay.jog_start
    })).collect::<Vec<_>>();
    report["row"] = json!(bays);
    report["joggedPartyWall"] = json!(group.kitchen.is_some());
    report["unopenedRearDoors"] = json!(
        group
            .homes
            .bays
            .iter()
            .map(|b| b.rear_door)
            .collect::<Vec<_>>()
    );
    Ok(())
}

pub(super) fn above_kitchen(visit: &Visit, world: &Sandbox) -> Result<Value, &'static str> {
    let Neighborhood::Attached(group) = &visit.neighborhood else {
        return Err("expected attached home");
    };
    let k = group.kitchen.as_ref().ok_or("missing kitchen")?;
    let here = position(world);
    let owner = visit.stacks[1 - k.index].plan.id;
    if here.point != k.point
        || here.level != 1
        || world.active_building_plan().is_none_or(|b| b.id != owner)
        || world
            .active_storeys()
            .and_then(|s| s.floor(1))
            .and_then(|f| f.cell(here.point))
            != Some(FloorCellKind::Room(RoomKind::Rest))
    {
        return Err("upper square does not belong to the other bedroom");
    }
    Ok(json!({"position":here,"owningDoor":owner,"room":"Rest"}))
}

pub(super) fn verify_kitchen(
    visit: &Visit,
    world: &Sandbox,
    index: usize,
) -> Result<Value, &'static str> {
    let Neighborhood::Attached(group) = &visit.neighborhood else {
        return Err("missing attached row");
    };
    let k = group.kitchen.as_ref().ok_or("missing kitchen extension")?;
    let bay = group
        .homes
        .bays
        .iter()
        .find(|b| b.door == visit.stacks[index].plan.id)
        .ok_or("unknown bay")?;
    let neighbor = &visit.stacks[1 - index];
    let p = k.point;
    let wall = Point::new(p.x + if p.x < bay.min.x { -1 } else { 1 }, p.y);
    if k.index != index
        || position(world) != grade(p)
        || (bay.min.x..bay.max.x).contains(&p.x)
        || world.active_interior().is_none_or(|i| {
            i.id != bay.door
                || i.floor(0).and_then(|f| f.cell(p))
                    != Some(FloorCellKind::Room(RoomKind::Kitchen))
        })
        || !world
            .buildings_in_chunk(p.chunk())
            .iter()
            .filter(|plan| plan.tiles.contains(&p))
            .map(|plan| plan.id)
            .eq([bay.door])
        || neighbor.plan.tiles.contains(&p)
        || world.can_step_between(p, wall)
        || if bay.compact {
            let own = world
                .active_storeys()
                .ok_or("missing occupied compact plan")?;
            let other = neighbor
                .plan
                .resolved_storeys
                .as_ref()
                .ok_or("missing neighbor")?;
            own.floor(1).and_then(|f| f.cell(p)).is_some()
                || other.floor(1).and_then(|f| f.cell(p)).is_none()
                || own
                    .floor(0)
                    .and_then(|f| f.edge_between(p, wall))
                    .is_none_or(|e| e.kind != FloorEdgeKind::Wall)
        } else {
            world.interaction_feature(wall) != Some(Feature::Wall)
        }
    {
        return Err("borrowed kitchen or party wall ownership differs from the plan");
    }
    let mut result = json!({"position":grade(p),"owningDoor":bay.door,"neighboringDoor":neighbor.plan.id,"wall":wall});
    if bay.compact {
        result["upperOwner"] = json!(neighbor.plan.id);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requested_door_selects_a_specific_lending_pair_in_a_six_home_row() {
        let world = RegionalWorld::with_version(
            42,
            worldgen::regional::COMPACT_ATTACHED_REGION_GENERATOR_VERSION,
        )
        .unwrap();
        let door = Point::new(72083, -230640);
        let visit = select(&world, true, Some(door)).expect("six-home irregular street");
        let Neighborhood::Attached(group) = visit.neighborhood else {
            panic!("expected attached homes")
        };
        assert_eq!(group.homes.bays.len(), 6);
        assert_eq!(visit.stacks[1].plan.id, door);
        assert_eq!(visit.stacks[0].plan.id, Point::new(72092, -230640));
        assert!(select(&world, false, Some(door)).is_none());
        assert!(select(&world, true, Some(Point::new(door.x, door.y + 1))).is_none());
    }

    #[test]
    fn compact_walk_visits_the_same_square_in_two_separately_entered_homes() {
        let (_, demo) =
            DenseBlockDemo::build_attached(42, true, true, None).expect("compact row walk");
        let Visit {
            neighborhood: Neighborhood::Attached(group),
            stacks,
            ..
        } = &demo.visit
        else {
            panic!("expected compact homes")
        };
        let kitchen = group.kitchen.as_ref().unwrap();
        assert!(group.homes.bays[0].compact);
        let [upper, grade] = stacks;
        let home = |stack: &Stack, level| {
            stack
                .plan
                .resolved_storeys
                .as_ref()
                .unwrap()
                .floor(level)
                .unwrap()
                .cell(kitchen.point)
        };
        assert_eq!(home(upper, 0), None);
        assert_eq!(home(upper, 1), Some(FloorCellKind::Room(RoomKind::Rest)));
        assert_eq!(home(grade, 0), Some(FloorCellKind::Room(RoomKind::Kitchen)));
        assert_eq!(home(grade, 1), None);
        let waypoints = demo
            .stages
            .iter()
            .filter_map(|stage| match stage {
                Stage::Walk(p, Area::Owned(i)) if p.point == kitchen.point => Some((*i, p.level)),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(waypoints.contains(&(0, 1)) && waypoints.contains(&(1, 0)));
    }

    #[test]
    fn stepped_walk_enters_the_borrowed_kitchen_before_saving_upstairs() {
        let (_, demo) = DenseBlockDemo::build_attached(42, true, false, None).unwrap();
        let Neighborhood::Attached(group) = &demo.visit.neighborhood else {
            panic!("expected a row")
        };
        let kitchen = group.kitchen.as_ref().unwrap();
        let visited = &demo.visit.stacks[kitchen.index];
        assert_eq!(visited.plan.id, Point::new(52004, -213124));
        assert_eq!(kitchen.index, 1);
        assert!(visited.plan.tiles.contains(&kitchen.point));
        assert!(!demo.visit.stacks[0].plan.tiles.contains(&kitchen.point));
        let audit = demo
            .stages
            .iter()
            .position(|stage| matches!(stage, Stage::KitchenExtension(1)))
            .unwrap();
        let save = demo
            .stages
            .iter()
            .position(|stage| matches!(stage, Stage::Save))
            .unwrap();
        assert!(audit < save);
    }
}
