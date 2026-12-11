use super::*;
use std::collections::BTreeMap;

/// Two cross halls connected by a narrower run of shared circulation.
#[derive(Clone, Copy)]
pub(super) struct Gallery {
    pub junctions: [Point; 2],
    pub tips: [Point; 2],
}

fn offset(p: Point, (dx, dy): (i32, i32)) -> Point {
    Point::new(p.x + dx, p.y + dy)
}

fn shared(floor: &FloorPlan, point: Point) -> bool {
    floor.cell(point) == Some(FloorCellKind::Room(RoomKind::Circulation))
        && floor.props.iter().all(|slot| slot.point != point)
}

fn shared_step(floor: &FloorPlan, from: Point, to: Point) -> bool {
    shared(floor, to) && floor.edge_between(from, to).is_none()
}

pub(super) fn distances(floor: &FloorPlan, from: Point) -> BTreeMap<Point, usize> {
    let mut seen = BTreeMap::from([(from, 0)]);
    let mut queue = VecDeque::from([from]);
    while let Some(p) = queue.pop_front() {
        for step in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let q = offset(p, step);
            if !seen.contains_key(&q) && shared_step(floor, p, q) {
                seen.insert(q, seen[&p] + 1);
                queue.push_back(q);
            }
        }
    }
    seen
}

fn end(floor: &FloorPlan, mut p: Point, direction: (i32, i32)) -> Point {
    while shared_step(floor, p, offset(p, direction)) {
        p = offset(p, direction);
    }
    p
}

impl Gallery {
    pub(super) fn find(floor: &FloorPlan, landing: Point, inward: Point) -> Option<Self> {
        let reachable = distances(floor, landing);
        // Cross halls run parallel to the frontage. A corridor passing the
        // enclosed stair can turn, so connectivity comes from the floor graph.
        let lateral = (inward.y.abs(), inward.x.abs());
        let along = |p: Point| p.x * lateral.0 + p.y * lateral.1;
        let depth = |p: Point| p.x * inward.x + p.y * inward.y;
        let extent = floor.cells.iter().map(|c| along(c.point)).max()?
            - floor.cells.iter().map(|c| along(c.point)).min()?;
        let wings: BTreeMap<_, _> = reachable
            .keys()
            .map(|&p| {
                (
                    p,
                    [
                        end(floor, p, lateral),
                        end(floor, p, (-lateral.0, -lateral.1)),
                    ],
                )
            })
            .collect();
        // Locate the transition from each narrow longitudinal corridor to
        // a true cross hall spanning at least half of the occupied frontage.
        let mut junctions = Vec::new();
        for (&p, &tips) in &wings {
            let width = manhattan(tips[0], tips[1]);
            if 2 * width < extent as u32 {
                continue;
            }
            if [(inward.x, inward.y), (-inward.x, -inward.y)]
                .into_iter()
                .any(|d| {
                    let q = offset(p, d);
                    shared_step(floor, p, q)
                        && wings
                            .get(&q)
                            .is_some_and(|[a, b]| manhattan(*a, *b) * 2 < width)
                })
            {
                junctions.push((p, tips));
            }
        }
        let mut best = None;
        for &(a, first) in &junctions {
            for &(b, second) in &junctions {
                if depth(a).abs_diff(depth(b)) < 4 || reachable[&a] > reachable[&b] {
                    continue;
                }
                for i in 0..2 {
                    let tips = [first[i], second[1 - i]];
                    let arms = [manhattan(a, tips[0]), manhattan(b, tips[1])];
                    if arms[0].min(arms[1]) < 3 {
                        continue;
                    }
                    let score = (
                        std::cmp::Reverse(reachable[&a] + reachable[&b]),
                        arms[0].min(arms[1]),
                        arms[0] + arms[1],
                    );
                    if best.as_ref().is_none_or(|(old, _)| score > *old) {
                        best = Some((
                            score,
                            Self {
                                junctions: [a, b],
                                tips,
                            },
                        ));
                    }
                }
            }
        }
        best.map(|(_, tour)| tour)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::studio::StudioSite;

    #[test]
    fn two_cross_halls_are_reachable_in_every_rotation_and_absent_from_the_straight_floor() {
        for inward in [
            Point::new(1, 0),
            Point::new(-1, 0),
            Point::new(0, 1),
            Point::new(0, -1),
        ] {
            for units in [52, 66] {
                let site = StudioSite {
                    entrance: Point::new(-38, 76),
                    inward,
                    units,
                };
                for (plan, branched) in [(site.branched_plan(42), true), (site.plan(42), false)] {
                    let stack = plan.resolved_storeys.unwrap();
                    let landing = stack.stairs[0].upper.point;
                    let floor = stack.floor(1).unwrap();
                    let hall =
                        super::super::stair_door(floor, landing).map_or(landing, |d| d.hall.point);
                    let tour = Gallery::find(floor, hall, inward);
                    assert_eq!(tour.is_some(), branched);
                    if let Some(tour) = tour {
                        assert!(manhattan(tour.junctions[0], tour.junctions[1]) >= 4);
                        let reach = distances(floor, hall);
                        for (&hub, &tip) in tour.junctions.iter().zip(&tour.tips) {
                            assert!(reach.contains_key(&hub) && reach.contains_key(&tip));
                            assert!(manhattan(hub, tip) >= 3);
                            assert_eq!(0, (tip.x - hub.x) * inward.x + (tip.y - hub.y) * inward.y);
                        }
                        let depth = |p: Point| p.x * inward.x + p.y * inward.y;
                        assert!(depth(tour.junctions[0]).abs_diff(depth(tour.junctions[1])) >= 10);
                    }
                }
            }
        }
    }
}
