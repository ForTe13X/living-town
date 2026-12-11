use std::collections::{BTreeMap, BTreeSet};
use worldgen::{
    BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    regional::{
        DOMESTIC_BATH_PROGRAM_REGION_GENERATOR_VERSION, RETAIL_RESERVE_REGION_GENERATOR_VERSION,
        RegionalWorld, RetailReserveKind, RetailReserveLayout, RetailReserveZone,
    },
    storeys::{FloorCellKind as Cell, FloorEdgeKind as Edge},
};

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn building(world: &RegionalWorld, id: Point) -> BuildingPlan {
    world
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|b| b.id == id)
        .expect("signed shop")
}

fn step(p: Point, (dx, dy): (i32, i32)) -> Point {
    Point::new(p.x + dx, p.y + dy)
}

#[test]
fn original_shop_rooms_fit_three_reserve_programs_with_their_existing_stock() {
    use RetailReserveKind::{Dry, Hardware, Produce};
    use RetailReserveLayout::{Compact, CrossAisle, WallRun};
    for (seed, cases) in [
        (
            42,
            &[
                (
                    Point::new(6016, 243476),
                    Produce,
                    WallRun,
                    17,
                    1,
                    Point::new(6016, 243466),
                    Some(Point::new(6016, 243462)),
                ),
                (
                    Point::new(31220, 293553),
                    Produce,
                    WallRun,
                    14,
                    1,
                    Point::new(31220, 293546),
                    Some(Point::new(31220, 293542)),
                ),
                (
                    Point::new(31209, 293551),
                    Dry,
                    Compact,
                    8,
                    1,
                    Point::new(31209, 293545),
                    Some(Point::new(31209, 293542)),
                ),
                (
                    Point::new(-20169, 292127),
                    Produce,
                    CrossAisle,
                    56,
                    17,
                    Point::new(-20168, 292138),
                    None,
                ),
            ][..],
        ),
        (
            731,
            &[(
                Point::new(117906, 295597),
                Hardware,
                Compact,
                8,
                1,
                Point::new(117906, 295592),
                Some(Point::new(117906, 295589)),
            )][..],
        ),
        (
            99173,
            &[(
                Point::new(118224, 92364),
                Hardware,
                Compact,
                8,
                1,
                Point::new(118224, 92369),
                Some(Point::new(118224, 92372)),
            )][..],
        ),
    ] {
        let before =
            RegionalWorld::with_version(seed, DOMESTIC_BATH_PROGRAM_REGION_GENERATOR_VERSION)
                .unwrap();
        let after =
            RegionalWorld::with_version(seed, RETAIL_RESERVE_REGION_GENERATOR_VERSION).unwrap();
        for &(id, kind, layout, area, racks, sales, receiving) in cases {
            let plan = building(&after, id);
            assert_eq!(plan, building(&before, id));
            let storeys = plan.resolved_storeys.as_ref().unwrap();
            let floor = storeys.floor(0).unwrap();
            let reserve = after
                .retail_reserve(&plan, floor)
                .unwrap_or_else(|| panic!("reserve at {seed} {id:?}"));
            assert_eq!(reserve, after.retail_reserve(&plan, floor).unwrap());
            assert!(before.retail_reserve(&plan, floor).is_none());
            assert_eq!((reserve.kind, reserve.layout), (kind, layout));
            assert_eq!(reserve.racks.len(), racks);
            assert_eq!(reserve.sales.door, sales);
            assert_eq!(reserve.receiving.as_ref().map(|a| a.door), receiving);

            let zones: BTreeMap<_, _> = reserve.zones().collect();
            for &point in zones.keys() {
                assert_eq!(after.tile(point), before.tile(point));
                assert_eq!(
                    after.ground_detail_blocks_at(point),
                    before.ground_detail_blocks_at(point)
                );
            }
            for zone in [
                RetailReserveZone::Landing,
                RetailReserveZone::Handling,
                RetailReserveZone::Stock,
            ] {
                assert!(
                    zones.values().any(|&kind| zone == kind),
                    "{seed} {id:?} missing {zone:?}"
                );
            }
            assert_eq!(zones.len(), area);
            assert_eq!(
                zones.keys().copied().collect::<BTreeSet<_>>(),
                floor.room_region(reserve.racks[0].slot.point, |_| true)
            );

            let all_racks: BTreeMap<_, _> =
                reserve.racks.iter().map(|r| (r.slot.point, r)).collect();
            let occupied: BTreeSet<_> = floor.props.iter().map(|s| s.point).collect();
            for rack in &reserve.racks {
                let p = rack.slot.point;
                let (dx, dy) = SIDES[usize::from(rack.slot.facing)];
                assert_eq!(rack.slot.role, PropRole::Shelf);
                assert!(floor.props.contains(&rack.slot));
                assert_eq!(rack.stand, step(p, (dx, dy)));
                assert!(!occupied.contains(&rack.stand));
                assert!(floor.edge_between(p, rack.stand).is_none());
                assert!(after.tile(rack.stand).walkable());
                assert!(!after.ground_detail_blocks_at(rack.stand));
                assert_eq!(reserve.zone_at(p), Some(RetailReserveZone::Stock));
                assert_eq!(
                    reserve.zone_at(rack.stand),
                    Some(RetailReserveZone::Handling)
                );
                for (side, dir) in [(dy, -dx), (-dy, dx)].into_iter().enumerate() {
                    if rack.joins[side] {
                        let q = step(p, dir);
                        let adjacent = all_racks[&q];
                        assert!(adjacent.joins[1 - side]);
                        assert_eq!(adjacent.slot.facing, rack.slot.facing);
                        assert!(floor.edge_between(p, q).is_none());
                    }
                }
            }
            if layout == CrossAisle {
                assert!(reserve.racks.iter().any(|rack| rack.joins == [true, true]));
            }
            for route in std::iter::once(&reserve.sales).chain(reserve.receiving.as_ref()) {
                assert_eq!(route.route.first(), Some(&route.door));
                assert!(route.route.contains(&route.inside));
                assert_eq!(route.route.last(), Some(&all_racks[&route.rack].stand));
                assert_eq!(floor.cell(route.door), Some(Cell::Door));
                assert!(route.route.iter().skip(1).all(|p| {
                    floor.cell(*p) == Some(Cell::Room(RoomKind::Storage)) && !occupied.contains(p)
                }));
                for pair in route.route.windows(2) {
                    assert_eq!(
                        pair[0].x.abs_diff(pair[1].x) + pair[0].y.abs_diff(pair[1].y),
                        1
                    );
                    assert!(
                        floor
                            .edge_between(pair[0], pair[1])
                            .is_none_or(|e| matches!(e.kind, Edge::Door { .. }))
                    );
                }
            }

            for upper in storeys.floors.iter().filter(|f| f.level > 0) {
                assert!(after.retail_reserve(&plan, upper).is_none());
            }
            if let Some(door) = receiving {
                let mut closed = floor.clone();
                closed
                    .cells
                    .iter_mut()
                    .find(|c| c.point == door)
                    .unwrap()
                    .kind = Cell::Wall;
                assert!(after.retail_reserve(&plan, &closed).is_none());

                let mut blocked = floor.clone();
                let primary = all_racks[&reserve.sales.rack];
                blocked.props.push(PropSlot {
                    point: primary.stand,
                    role: PropRole::Table,
                    facing: 0,
                });
                assert!(after.retail_reserve(&plan, &blocked).is_none());
            }
        }
    }
}
