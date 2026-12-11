use super::*;
use std::collections::{BTreeSet, VecDeque};

// Walk the actual cardinal floor graph after opening doors. Ordinary routes
// stop before solid fixtures; the public seat transaction handles its own row.
fn standing_distances(
    stack: &BuildingStoreys,
    start: StoreyPosition,
) -> BTreeMap<StoreyPosition, usize> {
    let mut reached = BTreeMap::from([(start, 0)]);
    let mut queue = VecDeque::from([start]);
    while let Some(at) = queue.pop_front() {
        let floor = stack.floor(at.level).unwrap();
        let distance = reached[&at] + 1;
        let adjacent = DIRS
            .into_iter()
            .map(|[dx, dy]| Point::new(at.point.x + dx, at.point.y + dy))
            .filter(|p| floor.edge_between(at.point, *p).is_none())
            .map(|point| StoreyPosition { point, ..at });
        for next in adjacent.chain(
            [true, false]
                .into_iter()
                .filter_map(|up| stack.stair_at(at, up)),
        ) {
            let floor = stack.floor(next.level).unwrap();
            if reached.contains_key(&next)
                || !floor.cell(next.point).is_some_and(FloorCellKind::walkable)
                || floor.props.iter().any(|p| p.point == next.point)
            {
                continue;
            }
            reached.insert(next, distance);
            queue.push_back(next);
        }
    }
    reached
}

#[test]
fn both_halls_have_the_measured_seat_banks_and_two_unbroken_aisles() {
    for (index, dir) in DIRS.into_iter().enumerate() {
        for seed in [42, 97, 731, 13781] {
            let site = Site {
                entrance: Point::new(-871 + index as i32 * 99, 1043),
                inward: dir,
            };
            let p = build(seed, site.entrance, dir);
            let stack = p.resolved_storeys.as_ref().unwrap();
            let grade = stack.floor(0).unwrap();
            assert_eq!(grade.cells.len(), 25 * 27);
            assert_eq!(p.props, grade.props);
            let reached = standing_distances(stack, site.pos(0, 0, 0));
            let halls = screens(&p).unwrap();
            assert_ne!(halls[0].door, halls[1].door);
            assert_ne!(halls[0].projector, halls[1].projector);
            for (hall, center) in halls.iter().zip([-6, 6]) {
                assert_eq!(hall.number, if center < 0 { 1 } else { 2 });
                assert_eq!(hall.facing, dir);
                let room = grade.room_region(hall.screen.point, |_| true);
                assert_eq!(room.len(), 165);
                assert_eq!(grade.cell(hall.door), Some(FloorCellKind::Door));
                assert!(reached.contains_key(&StoreyPosition {
                    point: hall.door,
                    level: 0
                }));
                assert_eq!(hall.seats.len(), 70);
                let expected: BTreeSet<_> = (13..=22)
                    .flat_map(|row| BANK.map(|x| site.at(center + x, row)))
                    .collect();
                assert_eq!(
                    hall.seats.iter().copied().collect::<BTreeSet<_>>(),
                    expected
                );
                for row in 11..=25 {
                    for col in [-4, -3, 3, 4] {
                        assert!(reached.contains_key(&site.pos(center + col, row, 0)));
                    }
                }
                let mut accessible_without_row_movement = 0;
                for &seat in &hall.seats {
                    assert!(room.contains(&seat));
                    let mut access = hall.row_access(seat).unwrap().into_iter();
                    let mut prev = access.next().unwrap();
                    assert!(reached.contains_key(&StoreyPosition {
                        point: prev,
                        level: 0
                    }));
                    for chair in access {
                        assert_eq!(prev.x.abs_diff(chair.x) + prev.y.abs_diff(chair.y), 1);
                        assert!(hall.seats.contains(&chair));
                        assert!(grade.edge_between(prev, chair).is_none());
                        prev = chair;
                    }
                    assert_eq!(prev, seat);
                    if DIRS.iter().any(|[dx, dy]| {
                        reached.contains_key(&StoreyPosition {
                            point: Point::new(seat.x + dx, seat.y + dy),
                            level: 0,
                        })
                    }) {
                        accessible_without_row_movement += 1;
                    }
                }
                assert_eq!(accessible_without_row_movement, 46);
                assert!(hall.row_access(hall.screen.point).is_none());
                assert!(hall.row_access(hall.door).is_none());
            }
        }
    }
}

#[test]
fn staff_can_reach_separate_projectors_behind_real_window_edges() {
    for dir in DIRS {
        let site = Site {
            entrance: Point::new(456, -658),
            inward: dir,
        };
        let mut variants = BTreeSet::new();
        for seed in [42, 97, 731, 13781, 21013, 41849] {
            let p = build(seed, site.entrance, dir);
            let stack = p.resolved_storeys.as_ref().unwrap();
            let grade = stack.floor(0).unwrap();
            let upper = stack.floor(1).unwrap();
            let distances = standing_distances(stack, site.pos(0, 0, 0));
            let [left, right] = screens(&p).unwrap();
            variants.insert((
                left.door,
                grade
                    .props
                    .iter()
                    .find(|p| p.role == PropRole::Counter)
                    .unwrap()
                    .point,
            ));
            let mut doors = BTreeSet::new();
            for (h, center) in [left, right].iter().zip([-6, 6]) {
                let booth = upper.room_region(h.projector.point, |_| true);
                assert_eq!(booth.len(), 44);
                let entries: Vec<_> = upper
                    .cells
                    .iter()
                    .filter(|c| {
                        c.kind == FloorCellKind::Door
                            && DIRS.iter().any(|[x, y]| {
                                booth.contains(&Point::new(c.point.x + x, c.point.y + y))
                            })
                    })
                    .collect();
                assert_eq!(entries.len(), 1);
                doors.insert(entries[0].point);
                assert!(distances[&h.projection_work] > distances[&stack.stairs[0].lower]);
                assert!(booth.contains(&h.projection_work.point));
                assert!(
                    upper
                        .props
                        .iter()
                        .any(|p| p.point == h.projector.point && p.role == PropRole::FilmProjector)
                );
                assert_eq!(
                    h.porthole,
                    *upper
                        .edge_between(site.at(center, 11), site.at(center, 12))
                        .unwrap()
                );
                for off in -5..=5 {
                    assert_eq!(
                        upper.cell(site.at(center + off, 12)),
                        Some(FloorCellKind::Opening)
                    );
                    assert_eq!(
                        upper
                            .edge_between(site.at(center + off, 11), site.at(center + off, 12))
                            .unwrap()
                            .kind,
                        if off == 0 {
                            FloorEdgeKind::Window
                        } else {
                            FloorEdgeKind::Wall
                        }
                    );
                }
            }
            assert_eq!(doors.len(), 2);
            for role in [RoomKind::Kitchen, RoomKind::Reading, RoomKind::Bath] {
                assert!(
                    grade
                        .cells
                        .iter()
                        .any(|c| c.kind == FloorCellKind::Room(role)
                            && distances.contains_key(&StoreyPosition {
                                point: c.point,
                                level: 0
                            }))
                );
            }
        }
        assert!(variants.len() > 1);
    }
}
