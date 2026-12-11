use std::collections::{BTreeSet, VecDeque};

use worldgen::{
    ChunkCoord, Point, Terrain,
    regional::{
        FRONTAGE_OPERATIONS_REGION_GENERATOR_VERSION as VERSION, FrontageOperationKind,
        FrontageYard, ParkingBay, RegionalWorld,
    },
};

const SIDES: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

fn in_bay(bay: ParkingBay, point: Point) -> bool {
    let [fx, fy] = bay.forward;
    let dx = point.x - bay.center.x;
    let dy = point.y - bay.center.y;
    (dx * fx + dy * fy).abs() <= 2 && (dx * fy - dy * fx).abs() <= 1
}

fn drivable_paving(world: &RegionalWorld, yard: FrontageYard) -> BTreeSet<Point> {
    let bays = world.yard_parking(yard);
    let mut seen = BTreeSet::from([yard.curb]);
    let mut pending = VecDeque::from([yard.curb]);
    while let Some(point) = pending.pop_front() {
        let grade = world.atlas().sample(point).unwrap().elevation_m;
        for [dx, dy] in SIDES {
            let next = Point::new(point.x + dx, point.y + dy);
            if seen.contains(&next)
                || !(yard.surface(next) == Some(Terrain::Pavement)
                    || yard.parking_pavement_at(next))
                || bays.iter().any(|&bay| in_bay(bay, next))
            {
                continue;
            }
            let height = world.atlas().sample(next).unwrap().elevation_m;
            let tile = world.tile(next);
            if grade.abs_diff(height) <= 1
                && tile.terrain == Terrain::Pavement
                && tile.walkable()
                && !world.ground_detail_blocks_at(next)
            {
                seen.insert(next);
                pending.push_back(next);
            }
        }
    }
    seen
}

fn check_site(
    old: &RegionalWorld,
    world: &RegionalWorld,
    entrance: Point,
    expected: Option<(FrontageOperationKind, usize, u8)>,
) {
    let yard = world.frontage_yard_at(entrance).unwrap();
    assert_eq!(yard.entrance, entrance);
    assert_eq!(old.frontage_yard_at(entrance), Some(yard));
    let bays = world.yard_parking(yard);
    assert_eq!(old.yard_parking(yard), bays);
    assert!(old.frontage_operation(yard).is_none());
    assert!(
        old.frontage_operations_in_chunk(entrance.chunk())
            .is_empty()
    );
    let plan = expected.map(|(kind, blocked, facing)| {
        let plan = world.frontage_operation(yard).unwrap();
        assert_eq!(
            (plan.kind, plan.blocked.len(), plan.facing),
            (kind, blocked, facing)
        );
        assert_eq!(plan.yard, yard);
        plan
    });
    assert_eq!(world.frontage_operation(yard), plan);
    if plan.is_some() {
        let operator = |world: &RegionalWorld| {
            world
                .buildings_in_chunk(yard.operator.chunk())
                .into_iter()
                .find(|b| b.id == yard.operator)
                .expect("surviving signed operator")
        };
        assert!(operator(old) == operator(world));
    }

    let mut before = drivable_paving(old, yard);
    for x in yard.min.x..yard.max.x {
        for y in yard.min.y.min(yard.curb.y)..yard.max.y.max(yard.curb.y + 1) {
            let point = Point::new(x, y);
            assert_eq!(
                world.tile(point),
                old.tile(point),
                "terrain changed at {point:?}"
            );
            if plan
                .as_ref()
                .is_some_and(|operation| operation.blocks(point))
            {
                assert!(world.frontage_operation_blocks_at(point));
                assert!(world.ground_detail_blocks_at(point));
                assert!(before.remove(&point));
                assert!(!old.frontage_operation_blocks_at(point));
                assert!(!old.ground_detail_blocks_at(point));
            } else {
                assert!(!world.frontage_operation_blocks_at(point));
                assert_eq!(
                    world.ground_detail_blocks_at(point),
                    old.ground_detail_blocks_at(point)
                );
            }
        }
    }
    assert_eq!(before, drivable_paving(world, yard));

    let Some(plan) = plan else { return };
    let [dx, dy] = SIDES[usize::from(plan.facing)];
    assert_eq!(
        plan.approach,
        Point::new(plan.fixture.x + dx, plan.fixture.y + dy)
    );
    assert_eq!(
        plan.blocked,
        std::iter::once(plan.fixture)
            .chain(plan.auxiliary)
            .collect::<Vec<_>>()
    );
    assert_eq!(plan.apron.len(), plan.blocked.len() * 3);
    assert_eq!(plan.route.first(), Some(&plan.join));
    assert_eq!(plan.route.last(), Some(&plan.approach));
    assert_eq!(plan.join.x, yard.entrance.x);
    assert!(
        plan.route
            .windows(2)
            .all(|pair| pair[0].x.abs_diff(pair[1].x) + pair[0].y.abs_diff(pair[1].y) == 1)
    );
    for &point in &plan.route {
        assert!(before.contains(&point));
        assert!(!world.frontage_operation_blocks_at(point));
        assert!(bays.iter().all(|&bay| !in_bay(bay, point)));
    }
    for &point in &plan.apron {
        assert!(point.x.abs_diff(yard.entrance.x) >= 2);
        assert_eq!(yard.surface(point), Some(Terrain::Pavement));
        assert!(!yard.parking_pavement_at(point));
        assert!(bays.iter().all(|&bay| !in_bay(bay, point)));
        assert_eq!(
            world.frontage_operation_at(point).as_deref(),
            Some(plan.as_ref())
        );
        assert!(
            world
                .frontage_operations_in_chunk(point.chunk())
                .contains(&plan)
        );
    }
    let min_chunk = Point::new(yard.min.x, yard.min.y.min(yard.curb.y)).chunk();
    let max_chunk = Point::new(yard.max.x - 1, (yard.max.y - 1).max(yard.curb.y)).chunk();
    if entrance == Point::new(5936, -297866) {
        assert!(plan.apron.iter().any(|p| p.chunk() != plan.fixture.chunk()));
    }
    for y in (min_chunk.y..=max_chunk.y).rev() {
        for x in (min_chunk.x..=max_chunk.x).rev() {
            let coord = ChunkCoord::new(x, y);
            let fits = world.frontage_operations_in_chunk(coord);
            assert_eq!(
                fits.iter().filter(|op| op.yard == yard).count(),
                usize::from(plan.apron.iter().any(|p| p.chunk() == coord))
            );
        }
    }
}

#[test]
fn service_and_shop_aprons_preserve_every_parking_bay_and_operating_approach() {
    use FrontageOperationKind::{ServiceBench, ShopCounter};
    for (seed, sites) in [
        (
            21911,
            &[
                ((7084, -296545), Some((ServiceBench, 2, 0))),
                ((5936, -297866), Some((ShopCounter, 2, 1))),
                ((7084, -296529), None),
                ((7136, -296546), None),
                ((5870, -297771), None),
            ][..],
        ),
        (42, &[((116878, 292923), Some((ShopCounter, 1, 3)))][..]),
    ] {
        let old = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
        let world = RegionalWorld::with_version(seed, VERSION).unwrap();
        for &((x, y), expected) in sites {
            check_site(&old, &world, Point::new(x, y), expected);
        }
        if seed == 42 {
            let head = Point::new(76537, -232412);
            let previous = old
                .neighborhood_park_at(head)
                .expect("ordinary pocket park");
            let current = world.neighborhood_park_at(head).expect("same pocket park");
            assert!(previous == current);
            for (point, _) in current.tiles() {
                assert_eq!(old.tile(point), world.tile(point));
                assert_eq!(
                    old.ground_detail_blocks_at(point),
                    world.ground_detail_blocks_at(point)
                );
                assert!(world.frontage_operation_at(point).is_none());
            }
        }
    }
}
