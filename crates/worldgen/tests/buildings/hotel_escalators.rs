use std::collections::BTreeSet;

use worldgen::{
    Point,
    hotel::HotelSpace,
    regional::{
        HOTEL_ESCALATOR_REGION_GENERATOR_VERSION,
        RESIDENTIAL_FRONT_GARDEN_REGION_GENERATOR_VERSION, RegionalWorld,
    },
    storeys::{FloorCellKind, StoreyPosition},
};

fn offset(p: Point, v: Point, distance: i32) -> Point {
    Point::new(p.x + v.x * distance, p.y + v.y * distance)
}

#[test]
fn hotel_escalators_open_only_a_clear_concourse_strip_and_keep_the_fixed_stairs() {
    for (seed, entrance, forward, lower, upper) in [
        (
            42,
            Point::new(63728, -214184),
            Point::new(0, 1),
            Point::new(63730, -214181),
            Point::new(63730, -214171),
        ),
        (
            13781,
            Point::new(-114467, -14883),
            Point::new(1, 0),
            Point::new(-114464, -14881),
            Point::new(-114454, -14881),
        ),
    ] {
        let old =
            RegionalWorld::with_version(seed, RESIDENTIAL_FRONT_GARDEN_REGION_GENERATOR_VERSION)
                .unwrap();
        let world =
            RegionalWorld::with_version(seed, HOTEL_ESCALATOR_REGION_GENERATOR_VERSION).unwrap();
        let archived = old.hotel_building_at(entrance).unwrap();
        let hotel = world.hotel_building_at(entrance).unwrap();
        assert_eq!(hotel.site.entrance, entrance);
        assert_eq!(hotel.site.inward, forward);
        assert!(archived.escalator().is_none());
        let machine = hotel.escalator().unwrap();
        assert_eq!(machine.hotel, entrance);
        assert_eq!(
            machine.lower,
            StoreyPosition {
                point: lower,
                level: 0
            }
        );
        assert_eq!(
            machine.upper,
            StoreyPosition {
                point: upper,
                level: 1
            }
        );
        assert_eq!(machine.inward, forward);
        assert_eq!(
            machine.other_lane,
            Point::new(forward.y.abs(), forward.x.abs())
        );
        assert_eq!(
            world.hotel_building_at(lower).unwrap().escalator(),
            Some(machine)
        );

        let before = archived.plan().resolved_storeys.as_deref().unwrap();
        let after = hotel.plan().resolved_storeys.as_deref().unwrap();
        assert_eq!(before.stairs, after.stairs);
        assert_eq!(before.seating, after.seating);
        assert_eq!(before.lodging, after.lodging);
        assert_eq!(archived.service_corridor(), hotel.service_corridor());
        for floor in before.floors.iter().filter(|floor| floor.level != 1) {
            assert_eq!(after.floor(floor.level), Some(floor));
        }
        let old_upper = before.floor(1).unwrap();
        let new_upper = after.floor(1).unwrap();
        assert_eq!(old_upper.edges, new_upper.edges);
        assert_eq!(old_upper.props, new_upper.props);
        let changed: BTreeSet<_> = old_upper
            .cells
            .iter()
            .zip(&new_upper.cells)
            .filter(|(old, new)| old != new)
            .map(|(old, new)| {
                assert_eq!(old.point, new.point);
                assert!(old.kind.walkable());
                assert_eq!(new.kind, FloorCellKind::Opening);
                new.point
            })
            .collect();
        assert_eq!(old_upper.cells.len(), new_upper.cells.len());
        assert_eq!(changed.len(), 18);

        for lane in 0..=1 {
            let start = offset(lower, machine.other_lane, lane);
            for index in -2..=12 {
                let p = offset(start, machine.inward, index);
                let is_run = (1..=9).contains(&index);
                assert_eq!(machine.contains(p), (0..=10).contains(&index));
                assert_eq!(machine.opening_at(p), is_run);
                assert_eq!(changed.contains(&p), is_run);
                if is_run {
                    assert_eq!(machine.run_at(p), Some((index as u8, lane as u8)));
                    assert_eq!(hotel.site.space_at(seed, p, 0), Some(HotelSpace::Lobby));
                    assert_eq!(
                        archived.site.space_at(seed, p, 1),
                        Some(HotelSpace::Transfer)
                    );
                }
                assert_eq!(world.tile(p), old.tile(p));
                assert_eq!(
                    world.ground_detail_blocks_at(p),
                    old.ground_detail_blocks_at(p) || is_run
                );
                if index <= 0 {
                    assert!(before.floor(0).unwrap().cell(p).unwrap().walkable());
                    assert!(!world.ground_detail_blocks_at(p));
                }
                if index >= 10 {
                    assert!(new_upper.cell(p).unwrap().walkable());
                    assert!(new_upper.props.iter().all(|prop| prop.point != p));
                }
            }
        }
        for side in [-1, 2] {
            let bridge = offset(lower, machine.other_lane, side);
            for index in 0..=10 {
                let p = offset(bridge, machine.inward, index);
                assert!(new_upper.cell(p).unwrap().walkable());
                assert!(new_upper.props.iter().all(|prop| prop.point != p));
                if index < 10 {
                    assert!(
                        new_upper
                            .edge_between(p, offset(p, machine.inward, 1))
                            .is_none()
                    );
                }
            }
        }

        let from = StoreyPosition {
            point: entrance,
            level: 0,
        };
        let old_reach = before.reachable_cells(from, |_| true);
        let new_reach = after.reachable_cells(from, |_| true);
        assert!(
            old_reach
                .difference(&new_reach)
                .all(|at| at.level == 1 && changed.contains(&at.point))
        );
        assert!(new_reach.contains(&machine.upper));
        for stair in after.stairs.iter().filter(|s| s.lower.level <= 1) {
            assert!(!machine.contains(stair.lower.point));
            assert!(!machine.contains(stair.upper.point));
            assert!(stair.treads.iter().all(|&point| !machine.contains(point)));
            assert_eq!(
                after.stair_at(stair.lower, true),
                before.stair_at(stair.lower, true)
            );
        }
        eprintln!(
            "seed {seed}: {machine:?}, 18 cut cells and {} original upper cells reachable",
            old_reach.iter().filter(|at| at.level == 1).count() - changed.len(),
        );
    }
}
