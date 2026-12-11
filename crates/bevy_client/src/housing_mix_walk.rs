use super::*;
use worldgen::{Terrain, region::SettlementKind, regional::HousingMixKind};

pub(super) const CAPTURES: [&str; 7] = [
    "01-two-housing-frontages.png",
    "02-duplex-street-door.png",
    "03-duplex-upstairs-home.png",
    "04-apartment-building-from-the-street.png",
    "05-private-apartment-landing.png",
    "06-restored-apartment-bedroom.png",
    "07-return-to-the-sidewalk.png",
];

pub(super) fn street_surface(terrain: Terrain) -> bool {
    matches!(terrain, Terrain::Pavement | Terrain::Road | Terrain::Bridge)
}

pub(super) fn select(world: &RegionalWorld) -> Option<Visit> {
    // Sample actual city blocks on both sides of a metro's suburban belt.
    // The same search order works for a new seed without a saved address.
    let mut tried = BTreeSet::new();
    for city in world
        .atlas()
        .settlements()
        .iter()
        .filter(|city| city.kind == SettlementKind::Metro)
    {
        for direction in [-1, 1] {
            let center = Point::new(city.center.x + direction * city.radius / 2, city.center.y);
            for radius in 0i32..=32 {
                for dy in -radius..=radius {
                    for dx in -radius..=radius {
                        if dx.abs().max(dy.abs()) != radius {
                            continue;
                        }
                        let probe = Point::new(center.x + 70 * dx, center.y + 70 * dy);
                        let Some(pair) = world.housing_mix_at(probe) else {
                            continue;
                        };
                        if pair.buildings[0].kind == HousingMixKind::Duplex
                            && tried.insert((pair.settlement, pair.block))
                            && let Some(visit) = visit_pair(world, pair)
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

fn visit_pair(world: &RegionalWorld, pair: HousingMixPair) -> Option<Visit> {
    let [small, large] = pair.buildings;
    // The native street view looks from the southeast. Choose two neighboring
    // south-facing porches on the same uninterrupted sidewalk.
    if small.units != 2
        || large.units < 10
        || small.sidewalk.y != large.sidewalk.y
        || small.door.y >= small.sidewalk.y
        || large.door.y >= large.sidewalk.y
        || manhattan(small.sidewalk, large.sidewalk) > 28
    {
        return None;
    }
    let crossing = pair.street_route();
    if crossing.first() != Some(&small.sidewalk)
        || crossing.last() != Some(&large.sidewalk)
        || crossing.len() != manhattan(small.sidewalk, large.sidewalk) as usize + 1
        || !crossing
            .iter()
            .all(|&point| world.tile(point).terrain == Terrain::Pavement)
    {
        return None;
    }
    let mut stacks = Vec::new();
    let mut neighbors = Vec::new();
    for address in pair.buildings {
        let plan = world
            .buildings_in_chunk(address.door.chunk())
            .into_iter()
            .find(|p| p.id == address.door)?;
        if plan.dwellings.len() != usize::from(address.units) {
            return None;
        }
        let storeys = plan.resolved_storeys.as_deref()?;
        let stairs = *storeys
            .stairs
            .iter()
            .find(|flight| flight.lower.level == 0)?;
        let grade = storeys.floor(0)?;
        route_between(address.door, stairs.lower.point, false, |p| {
            clear(grade, p, |_| false)
        })?;
        let floor = storeys.floor(stairs.upper.level)?;
        let wanted = if address.kind == HousingMixKind::Duplex {
            [
                (RoomKind::Living, PropRole::Chair),
                (RoomKind::Kitchen, PropRole::Counter),
            ]
        } else {
            [
                (RoomKind::Rest, PropRole::Cot),
                (RoomKind::Bath, PropRole::Counter),
            ]
        };
        let flat = plan
            .dwellings
            .iter()
            .filter(|u| u.entrance.level == floor.level)
            .find_map(|u| choose_flat(floor, stairs.upper.point, u, &wanted, None))?;
        neighbors.extend(
            plan.dwellings
                .iter()
                .map(|u| u.entrance)
                .filter(|&door| door != flat.entry.at),
        );
        stacks.push(Stack {
            approach: address.approach,
            plan,
            stairs: Some(stairs),
            flat,
        });
    }
    let (focus, zoom) = exterior_frame(ground(small.sidewalk), &stacks);
    if resident_zoom(small.sidewalk, focus, zoom) < zoom * 0.96 || zoom > 2.30 {
        return None;
    }
    Some(Visit {
        settlement: pair.settlement,
        neighborhood: Neighborhood::Mixed(pair),
        min: pair.min,
        max: pair.max,
        stacks: stacks.try_into().ok()?,
        crossing,
        neighbors,
    })
}

pub(super) fn script(visit: &Visit, pair: &HousingMixPair) -> VecDeque<Stage> {
    use Stage::*;
    let mut stages = VecDeque::from([Frame(0), Still(0)]);
    for (index, stack) in visit.stacks.iter().enumerate() {
        if index == 1 {
            stages.push_back(Crossing(visit.crossing.clone()));
        }
        let door = Door {
            at: grade(stack.plan.id),
            from: grade(stack.approach),
        };
        let owned = Area::Owned(index);
        let stairs = stack.stairs.expect("selected two-storey route");
        let exterior = if index == 0 { 1 } else { 3 };
        stages.extend([
            Frame(exterior),
            Still(exterior),
            Frontage(index, true),
            Gate(door),
            Walk(door.at, Area::Threshold),
            Siblings(index),
            Walk(stairs.lower, owned),
            Stair(index, true),
            Siblings(index),
            Walk(stack.flat.entry.from, owned),
            Private(index),
        ]);
        if index == 1 {
            stages.extend([Frame(4), Still(4)]);
        }
        stages.push_back(Gate(stack.flat.entry));
        for &door in &stack.flat.internal {
            stages.extend([Walk(door.from, owned), Gate(door)]);
        }
        stages.extend([Walk(stack.flat.room, owned), Observe(index)]);
        if index == 1 {
            stages.push_back(Save);
        }
        let interior = if index == 0 { 2 } else { 5 };
        stages.extend([
            Frame(interior),
            Still(interior),
            Walk(stairs.upper, owned),
            Stair(index, false),
            Walk(door.at, owned),
            Walk(grade(pair.buildings[index].approach), Area::Threshold),
            Frontage(index, false),
        ]);
    }
    stages.extend([Frame(6), Still(6)]);
    stages
}

pub(super) fn frontage(
    world: &Sandbox,
    sidewalk: Point,
    approach: Point,
    entering: bool,
) -> Option<(Point, VecDeque<Point>)> {
    let (start, end) = if entering {
        (sidewalk, approach)
    } else {
        (approach, sidewalk)
    };
    if position(world) != grade(start) || start.x != end.x && start.y != end.y {
        return None;
    }
    let dx = (end.x - start.x).signum();
    let dy = (end.y - start.y).signum();
    let mut path = VecDeque::new();
    let mut p = start;
    while p != end {
        p = Point::new(p.x + dx, p.y + dy);
        if !world.is_walkable(p)
            || !matches!(world.tile(p).terrain, Terrain::Grass | Terrain::Pavement)
        {
            return None;
        }
        path.push_back(p);
    }
    Some((end, path))
}

// Fit the generated roofs, walls and the actor in the orthographic view.
// Project relative to the actor to keep this calculation accurate anywhere in the atlas.
pub(super) fn exterior_frame(actor: Vec3, stacks: &[Stack]) -> (Vec3, f32) {
    let view = super::super::CAMERA_OFFSET.normalize();
    let right = Vec3::Y.cross(view).normalize();
    let up = view.cross(right);
    let mut min = Vec2::ZERO;
    let mut max = Vec2::ZERO;
    for stack in stacks {
        let height = super::super::assembly_view::storey_elevation(
            stack.plan.kind,
            stack.plan.storeys as i8,
        );
        for &tile in &stack.plan.tiles {
            let floor = ground(tile) - actor;
            for point in [floor, floor + Vec3::Y * height] {
                let p = Vec2::new(point.dot(right), point.dot(up));
                min = min.min(p);
                max = max.max(p);
            }
        }
    }
    let mid = min.midpoint(max);
    let focus = actor + right * mid.x + up * mid.y;
    let span = max - min;
    let aspect = super::super::CAPTURE_WIDTH as f32 / super::super::CAPTURE_HEIGHT as f32;
    let zoom = (span.x / aspect).max(span.y) / super::super::VIEW_HEIGHT;
    (focus, (zoom * 1.12).max(1.25))
}

pub(super) fn frame(
    visit: &Visit,
    pair: &HousingMixPair,
    actor: Vec3,
    index: usize,
) -> (Vec3, f32, &'static str) {
    let [duplex, apartments] = pair.buildings;
    let street = ground(duplex.door).midpoint(ground(apartments.door));
    let exterior = |stacks: &[Stack], caption| {
        let (focus, zoom) = exterior_frame(actor, stacks);
        (focus, zoom, caption)
    };
    match index {
        0 => exterior(
            &visit.stacks,
            "A stacked duplex and a larger apartment building share this street.",
        ),
        1 => exterior(
            &visit.stacks[..1],
            "The duplex has one private home on each floor.",
        ),
        2 => (
            actor.lerp(ground(visit.stacks[0].flat.fixture), 0.60),
            1.1,
            "Inside the upper duplex home. The other home still has its door closed.",
        ),
        3 => exterior(
            &visit.stacks[1..],
            "The sidewalk also serves this taller apartment building.",
        ),
        4 => (
            actor.lerp(ground(visit.stacks[1].flat.entry.at.point), 0.48),
            1.10,
            "Each home has its own door off the common landing.",
        ),
        5 => (
            actor.lerp(ground(visit.stacks[1].flat.fixture), 0.60),
            1.10,
            "Back inside the furnished apartment after reloading the checkpoint.",
        ),
        _ => (
            actor.lerp(street, 0.48),
            2.50,
            "Down the stairs and back on the public sidewalk.",
        ),
    }
}

pub(super) fn report(report: &mut Value, pair: &HousingMixPair) {
    report["block"] = json!(pair.block);
    for (stack, address) in report["stacks"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .zip(pair.buildings)
    {
        stack["kind"] = json!(format!("{:?}", address.kind));
        stack["sidewalk"] = json!(address.sidewalk);
        stack["previousDwellings"] = json!(address.before_units);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_duplex_and_larger_building_offer_separate_upstairs_homes() {
        for seed in [42, 101] {
            let (world, demo) =
                DenseBlockDemo::build_mix(seed).expect("walkable furnished housing pair");
            let Neighborhood::Mixed(pair) = demo.visit.neighborhood else {
                panic!("expected mixed street")
            };
            let [small, large] = pair.buildings;
            assert_eq!(world.player(), small.sidewalk);
            assert_eq!(demo.visit.crossing, pair.street_route());
            assert_eq!(demo.visit.crossing.last(), Some(&large.sidewalk));
            println!(
                "seed {seed}, settlement {}: {small:?} / {large:?}",
                pair.settlement
            );
            assert_eq!(small.units, 2);
            assert!(large.units >= 10);
            assert_eq!(
                small.before_units + large.before_units,
                small.units + large.units
            );
            for stack in &demo.visit.stacks {
                assert_eq!(stack.flat.room.level, 1);
                assert!(!demo.visit.neighbors.contains(&stack.flat.entry.at));
            }
            assert_eq!(
                demo.visit.neighbors.len(),
                usize::from(small.units + large.units - 2)
            );
        }
    }
}
