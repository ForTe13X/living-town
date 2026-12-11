use std::collections::BTreeSet;
use worldgen::{
    Point,
    regional::RegionalWorld,
    storeys::{self, FloorCellKind},
};

#[test]
fn district_house_supplies_one_plan_to_collision_furniture_and_upper_floors() {
    let door = Point::new(56799, -205526);
    let at = |w: &RegionalWorld| {
        w.buildings_in_chunk(door.chunk())
            .into_iter()
            .find(|p| p.door == door)
            .unwrap()
    };
    let before = at(&RegionalWorld::with_version(191, 42).unwrap());
    let world = RegionalWorld::with_version(191, 43).unwrap();
    let after = at(&world);
    let old = storeys::plan_building(&before);
    let now = after.resolved_storeys.as_ref().unwrap();
    let mut gains = 0;
    for f in &now.floors {
        let prior = old.floor(f.level).unwrap();
        assert_eq!(
            f.props
                .iter()
                .map(|p| p.point)
                .collect::<BTreeSet<_>>()
                .len(),
            f.props.len()
        );
        for p in &f.props {
            if !prior.props.iter().any(|q| q.point == p.point) {
                gains += 1;
                let (x, y) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(p.facing)];
                let stand = Point::new(p.point.x + x, p.point.y + y);
                assert!(f.cell(stand).is_some_and(FloorCellKind::walkable));
                assert!(!f.props.iter().any(|q| q.point == stand));
                if f.level == 0 {
                    assert!(world.ground_detail_blocks_at(p.point));
                }
            }
        }
        println!(
            "storey {} prior fixtures {}, current fixtures {}",
            f.level,
            prior.props.len(),
            f.props.len()
        );
    }
    assert!(gains >= 8);
    assert_eq!(at(&world), after);
}
