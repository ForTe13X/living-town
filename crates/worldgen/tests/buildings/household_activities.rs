use std::collections::BTreeSet;
use worldgen::{
    BuildingPlan, Point,
    furnishing::{
        activity::{ActivityKind, ActivityRole, activity_groups, kitchen_cupboards},
        dressing::room_dressings,
        houseplants::houseplants,
    },
    regional::{HOUSEHOLD_ACTIVITY_REGION_GENERATOR_VERSION as VERSION, RegionalWorld},
    storeys::StoreyPosition,
};

fn plan(seed: u64, id: Point, version: u32) -> BuildingPlan {
    RegionalWorld::with_version(seed, version)
        .unwrap()
        .buildings_in_chunk(id.chunk())
        .into_iter()
        .find(|b| b.id == id)
        .unwrap()
}

fn forward(p: Point, side: u8) -> Point {
    let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(side)];
    Point::new(p.x + dx, p.y + dy)
}

#[test]
fn a_stack_can_combine_private_activities_without_losing_routes_or_previous_supports() {
    for (seed, id) in [
        (42, Point::new(63027, -212303)),
        (99173, Point::new(63473, -209052)),
    ] {
        let archive = plan(seed, id, VERSION - 1);
        let fitted = plan(seed, id, VERSION);
        let old = archive.resolved_storeys.as_ref().unwrap();
        let new = fitted.resolved_storeys.as_ref().unwrap();
        let mut all: BTreeSet<_> = new
            .floors
            .iter()
            .flat_map(|f| {
                activity_groups(&fitted, f.level).flat_map(move |g| {
                    g.fixtures.iter().map(move |s| StoreyPosition {
                        level: f.level,
                        point: s.point,
                    })
                })
            })
            .collect();
        assert!(!all.is_empty());
        for f in &new.floors {
            for s in kitchen_cupboards(&fitted, f.level) {
                let at = |point| StoreyPosition {
                    point,
                    level: f.level,
                };
                if s.added {
                    assert!(all.insert(at(s.point)));
                }
                let owner = fitted
                    .dwellings
                    .iter()
                    .find(|u| u.entrance == s.entrance)
                    .unwrap();
                assert!(owner.cells.contains(&s.point) && owner.cells.contains(&s.approach));
                assert_eq!(
                    f.cell(s.point),
                    Some(worldgen::storeys::FloorCellKind::Room(
                        worldgen::RoomKind::Kitchen
                    ))
                );
                assert_eq!(forward(s.point, s.facing), s.approach);
                assert!(f.edge_between(s.point, s.approach).is_none());
                assert!(
                    new.reachable_cells(s.entrance, |_| true)
                        .contains(&at(s.approach))
                );
                assert_eq!(
                    f.props
                        .iter()
                        .filter(|p| p.point == s.point && p.role == worldgen::PropRole::Shelf)
                        .count(),
                    1
                );
            }
        }
        let mut primary = new.seating.clone();
        for (z, groups) in &mut primary {
            for (g, previous) in groups.iter_mut().zip(&old.seating[z]) {
                if previous.rug.is_none()
                    && let Some(rug) = g.rug.take()
                {
                    let room = new.upper_home[z]
                        .iter()
                        .find(|r| r.cells.contains(&g.seats[0]))
                        .unwrap();
                    assert!(room.activities.iter().any(|a| !a.rug.is_empty()));
                    assert!(matches!(rug.cells.len(), 4 | 6));
                    assert_eq!(rug.facing, g.facing);
                    assert!(rug.cells.iter().all(|p| room.cells.contains(p)
                        && room.activities.iter().all(|a| !a.rug.contains(p)
                            && a.fixtures.iter().all(|s| s.point != *p && s.approach != *p))));
                }
            }
        }
        assert_eq!(primary, old.seating);
        assert_eq!(new.stairs, old.stairs);
        for f in &new.floors {
            let prior = old.floor(f.level).unwrap();
            let at = |point| StoreyPosition {
                point,
                level: f.level,
            };
            assert_eq!(
                room_dressings(seed, VERSION, &fitted, f),
                room_dressings(seed, VERSION - 1, &archive, prior)
            );
            assert_eq!(
                houseplants(seed, VERSION, &fitted, f),
                houseplants(seed, VERSION - 1, &archive, prior)
            );
            assert_eq!(
                f.props
                    .iter()
                    .filter(|s| !all.contains(&at(s.point)))
                    .copied()
                    .collect::<Vec<_>>(),
                prior.props
            );
            assert_eq!(activity_groups(&archive, f.level).count(), 0);
            for g in activity_groups(&fitted, f.level) {
                let room = new.upper_home[&f.level]
                    .iter()
                    .find(|r| r.entrance == g.entrance)
                    .unwrap();
                let before = old.reachable_cells(g.entrance, |_| true);
                let after = new.reachable_cells(g.entrance, |_| true);
                assert_eq!(after, before.difference(&all).copied().collect());
                assert!(g.rug.iter().all(|p| room.cells.contains(p)));
                let fixture = |role| g.fixtures.iter().find(|s| s.role == role).unwrap();
                for s in &g.fixtures {
                    assert!(room.cells.contains(&s.point));
                    assert!(room.cells.contains(&s.approach));
                    assert!(after.contains(&at(s.approach)));
                    assert_eq!(f.props.iter().filter(|p| p.point == s.point).count(), 1);
                    let actual = f.props.iter().find(|p| p.point == s.point).unwrap();
                    assert_eq!((actual.role, actual.facing), (s.role.prop_role(), s.facing));
                    let contact = if let Some(chair) = g.operating_seat(s) {
                        assert_eq!(forward(chair.point, chair.facing), s.point);
                        assert_eq!(s.approach, chair.approach);
                        chair.point
                    } else {
                        s.point
                    };
                    assert_eq!(
                        contact.x.abs_diff(s.approach.x) + contact.y.abs_diff(s.approach.y),
                        1
                    );
                    assert!(f.edge_between(contact, s.approach).is_none());
                    if s.role == ActivityRole::DiningChair {
                        assert!(
                            g.fixtures
                                .iter()
                                .any(|t| t.role == ActivityRole::DiningTable
                                    && t.point == forward(s.point, s.facing))
                        );
                    }
                    if matches!(
                        s.role,
                        ActivityRole::FileCabinet
                            | ActivityRole::Bookcase
                            | ActivityRole::PianoLeft
                            | ActivityRole::PianoRight
                    ) {
                        assert_eq!(forward(s.point, s.facing), s.approach);
                    }
                    assert!(room.frontage.iter().flatten().all(|b| b.inside != s.point));
                }
                if g.kind == ActivityKind::Music {
                    let left = fixture(ActivityRole::PianoLeft);
                    let right = fixture(ActivityRole::PianoRight);
                    assert_eq!(left.point, g.anchor);
                    assert_eq!(left.facing, right.facing);
                    assert_eq!(forward(left.point, (left.facing + 3) % 4), right.point);
                }
            }
        }
        if seed == 42 {
            assert!(kitchen_cupboards(&fitted, 2).any(|s| s.added));
            for z in [1, 2] {
                assert!(
                    new.seating[&z]
                        .iter()
                        .any(|g| g.television.is_some() && g.rug.is_some())
                );
            }
            let study = activity_groups(&fitted, 1)
                .find(|g| g.kind == ActivityKind::Study)
                .unwrap();
            assert_eq!(study.rug.len(), 12);
            assert_eq!(study.fixtures.len(), 4);
            let dining = activity_groups(&fitted, 2)
                .find(|g| g.kind == ActivityKind::Dining)
                .unwrap();
            assert_eq!(
                dining
                    .fixtures
                    .iter()
                    .filter(|s| s.role == ActivityRole::DiningChair)
                    .count(),
                3
            );
            let music = activity_groups(&fitted, 2)
                .find(|g| g.kind == ActivityKind::Music)
                .unwrap();
            assert_eq!(
                music
                    .fixtures
                    .iter()
                    .filter(|s| s.role == ActivityRole::Bookcase)
                    .count(),
                2
            );
        }
    }
}

#[test]
fn long_dining_tables_share_two_surfaces_between_four_reachable_seats() {
    for (seed, id) in [
        (42, Point::new(62890, -212368)),
        (81347, Point::new(51439, -213173)),
    ] {
        let b = plan(seed, id, VERSION);
        let levels = b.resolved_storeys.as_ref().unwrap();
        let floor = levels.floor(1).unwrap();
        let group = activity_groups(&b, 1)
            .find(|g| g.kind == ActivityKind::Dining)
            .unwrap();
        let reachable = levels.reachable_cells(group.entrance, |_| true);
        let tables: Vec<_> = group
            .fixtures
            .iter()
            .filter(|s| s.role == ActivityRole::DiningTable)
            .collect();
        let chairs: Vec<_> = group
            .fixtures
            .iter()
            .filter(|s| s.role == ActivityRole::DiningChair)
            .collect();
        assert_eq!((tables.len(), chairs.len()), (2, 4));
        assert_eq!(
            tables[0].point.x.abs_diff(tables[1].point.x)
                + tables[0].point.y.abs_diff(tables[1].point.y),
            1
        );
        assert!(
            floor
                .edge_between(tables[0].point, tables[1].point)
                .is_none()
        );
        for t in tables {
            let served: Vec<_> = chairs
                .iter()
                .filter(|c| forward(c.point, c.facing) == t.point)
                .collect();
            assert_eq!(served.len(), 2);
            for c in served {
                assert!(reachable.contains(&StoreyPosition {
                    point: c.approach,
                    level: 1
                }));
                assert!(floor.edge_between(c.point, c.approach).is_none());
                assert!(floor.edge_between(c.point, t.point).is_none());
            }
            assert_eq!(t.approach, group.operating_seat(t).unwrap().approach);
        }
    }
}

#[test]
fn a_surrounded_round_table_is_served_through_a_reachable_chair() {
    let b = plan(42, Point::new(63095, -212457), VERSION);
    let levels = b.resolved_storeys.as_ref().unwrap();
    let floor = levels.floor(2).unwrap();
    let meal = activity_groups(&b, 2)
        .find(|g| g.kind == ActivityKind::Dining)
        .unwrap();
    let seats: Vec<_> = meal
        .fixtures
        .iter()
        .filter(|s| s.role == ActivityRole::DiningChair)
        .collect();
    let tables: Vec<_> = meal
        .fixtures
        .iter()
        .filter(|s| s.role == ActivityRole::DiningTable)
        .collect();
    assert_eq!((tables.len(), seats.len()), (1, 4));
    let seated = meal.operating_seat(tables[0]).unwrap();
    assert_eq!(tables[0].approach, seated.approach);
    let reached = levels.reachable_cells(meal.entrance, |_| true);
    for s in seats {
        assert_eq!(forward(s.point, s.facing), meal.anchor);
        assert!(floor.edge_between(s.point, meal.anchor).is_none());
        assert!(floor.edge_between(s.point, s.approach).is_none());
        assert!(reached.contains(&StoreyPosition {
            point: s.approach,
            level: 2
        }));
    }
}

#[test]
fn suitable_original_kitchen_shelving_serves_as_the_pantry() {
    let id = Point::new(63407, -209146);
    let b = plan(99173, id, VERSION);
    let shelf = kitchen_cupboards(&b, 1).next().unwrap();
    assert!(!shelf.added);
    assert_eq!(
        (shelf.point, shelf.approach),
        (Point::new(63408, -209145), Point::new(63408, -209144))
    );
    let archive = plan(99173, id, VERSION - 1);
    let old = archive.resolved_storeys.as_ref().unwrap().floor(1).unwrap();
    assert!(old.props.iter().any(|p| p.point == shelf.point
        && p.role == worldgen::PropRole::Shelf
        && p.facing == shelf.facing));
}
