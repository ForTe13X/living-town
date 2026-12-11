//! Common-area fixtures follow the public circulation of a resolved apartment.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use worldgen::{
    BuildingKind, BuildingPlan, Point, RoomKind,
    storeys::{BuildingStoreys, FloorCellKind, FloorEdgeKind, FloorPlan},
    windows::facade_sample,
};

use super::super::SIDES;

const FIXTURE_SALT: u64 = 0x788a_edce_54a1_8275;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Fixture {
    Mailbank,
    Bench,
    Noticeboard,
    Planter,
    LevelPlaque,
    Sconce,
}

impl Fixture {
    fn stands_on_floor(self) -> bool {
        matches!(self, Self::Bench | Self::Planter)
    }

    fn limits(self) -> (u32, u32) {
        match self {
            Self::Mailbank => (3, 9),
            Self::Noticeboard => (4, 10),
            Self::Bench => (5, 10),
            Self::Planter => (3, 8),
            Self::LevelPlaque => (2, 6),
            Self::Sconce => (4, 7),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Placement {
    /// The room-side support cell. `side` points toward its backing wall.
    pub(super) anchor: Point,
    pub(super) side: usize,
    pub(super) fixture: Fixture,
}

pub(super) fn common_cells(plan: &BuildingPlan, level: i8) -> Vec<Point> {
    let Some((stack, floor)) = common_floor(plan, level) else {
        return Vec::new();
    };
    let cells = common_candidates(plan, floor);
    let Some(entry) = common_entry(plan, stack, floor, &cells) else {
        return Vec::new();
    };
    walk(floor, &cells, entry).into_keys().collect()
}

pub(super) fn layout(plan: &BuildingPlan, level: i8, seed: u64) -> Vec<Placement> {
    let Some((stack, floor)) = common_floor(plan, level) else {
        return Vec::new();
    };

    let mut occupied: BTreeSet<_> = floor.props.iter().map(|prop| prop.point).collect();
    if level == 0 {
        occupied.extend(plan.props.iter().map(|prop| prop.point));
    }
    let passable: BTreeSet<_> = common_candidates(plan, floor)
        .into_iter()
        .filter(|&point| !occupied.contains(&point) && !stack.domestic_blocks_at(level, point))
        .collect();
    let Some(entry) = common_entry(plan, stack, floor, &passable) else {
        return Vec::new();
    };

    let mut stairs = BTreeSet::new();
    for flight in &stack.stairs {
        stairs.extend(
            [flight.lower, flight.upper]
                .into_iter()
                .filter(|at| at.level == level)
                .map(|at| at.point),
        );
        if flight.lower.level == level || flight.upper.level == level {
            stairs.extend(flight.treads);
        }
    }

    let mut thresholds: BTreeSet<_> = floor
        .cells
        .iter()
        .filter(|cell| cell.kind == FloorCellKind::Door)
        .map(|cell| cell.point)
        .collect();
    for edge in &floor.edges {
        if let FloorEdgeKind::Door { anchor } = edge.kind {
            thresholds.extend([edge.a, edge.b, anchor]);
        }
    }
    thresholds.extend(
        plan.dwellings
            .iter()
            .map(|dwelling| dwelling.entrance)
            .filter(|at| at.level == level)
            .map(|at| at.point),
    );
    if level == 0 {
        thresholds.insert(plan.door);
        if let Some(shop) = &plan.storefront {
            thresholds.extend([shop.entrance, shop.stockroom_door]);
        }
    }
    let openings = floor
        .cells
        .iter()
        .filter(|cell| cell.kind == FloorCellKind::Opening)
        .map(|cell| cell.point);
    let protected: BTreeSet<_> = thresholds
        .iter()
        .copied()
        .chain(stairs.iter().copied())
        .chain(openings)
        .flat_map(|point| std::iter::once(point).chain(neighbors(point)))
        .collect();

    let routes = walk(floor, &passable, entry);
    let mut spine = BTreeSet::from([entry]);
    for arrival in thresholds
        .iter()
        .flat_map(|&point| neighbors(point))
        .chain(stairs)
    {
        let mut step = arrival;
        while let Some(route) = routes.get(&step) {
            if !spine.insert(step) {
                break;
            }
            let Some(previous) = route.previous else {
                break;
            };
            step = previous;
        }
    }

    let site = CommonArea {
        floor,
        entry,
        protected,
        routes,
        spine,
    };
    let key = facade_sample(seed ^ FIXTURE_SALT ^ u64::from(level as u8), plan.id);
    let mut fixtures = Vec::new();
    if level == 0 {
        site.place(Fixture::Mailbank, key, &mut fixtures);
        site.place(Fixture::Noticeboard, key, &mut fixtures);
        site.place(Fixture::Bench, key, &mut fixtures);
        if site.routes.len() >= 24 && key & 3 != 0 {
            site.place(Fixture::Planter, key, &mut fixtures);
        }
        site.place(Fixture::Sconce, key, &mut fixtures);
    } else {
        site.place(Fixture::LevelPlaque, key, &mut fixtures);
        site.place(Fixture::Sconce, key, &mut fixtures);
    }
    fixtures
}

fn common_floor(plan: &BuildingPlan, level: i8) -> Option<(&BuildingStoreys, &FloorPlan)> {
    if plan.kind != BuildingKind::Apartment || level < 0 {
        return None;
    }
    let stack = plan.resolved_storeys.as_deref()?;
    Some((stack, stack.floor(level)?))
}

fn common_candidates(plan: &BuildingPlan, floor: &FloorPlan) -> BTreeSet<Point> {
    let private: BTreeSet<_> = plan
        .dwellings
        .iter()
        .filter(|dwelling| dwelling.entrance.level == floor.level)
        .flat_map(|dwelling| dwelling.cells.iter().copied())
        .collect();
    floor
        .cells
        .iter()
        .filter_map(|cell| {
            let shared = cell.kind == FloorCellKind::Room(RoomKind::Circulation)
                || (floor.level == 0 && cell.kind == FloorCellKind::Room(RoomKind::Reception));
            (shared && !private.contains(&cell.point)).then_some(cell.point)
        })
        .collect()
}

fn common_entry(
    plan: &BuildingPlan,
    stack: &BuildingStoreys,
    floor: &FloorPlan,
    passable: &BTreeSet<Point>,
) -> Option<Point> {
    if floor.level == 0 {
        return public_entry(plan, floor, passable);
    }
    stack
        .stairs
        .iter()
        .map(|flight| flight.upper)
        .chain(stack.stairs.iter().map(|flight| flight.lower))
        .find(|at| at.level == floor.level && passable.contains(&at.point))
        .map(|at| at.point)
}

struct Route {
    previous: Option<Point>,
    steps: u32,
}

struct CommonArea<'a> {
    floor: &'a FloorPlan,
    entry: Point,
    protected: BTreeSet<Point>,
    routes: BTreeMap<Point, Route>,
    spine: BTreeSet<Point>,
}

impl CommonArea<'_> {
    fn place(&self, fixture: Fixture, seed: u64, fixtures: &mut Vec<Placement>) {
        let (preferred, maximum) = fixture.limits();
        let loose = fixture.stands_on_floor();
        let used: BTreeSet<_> = fixtures.iter().map(|placement| placement.anchor).collect();
        let occupied: BTreeSet<_> = fixtures
            .iter()
            .filter(|placement| placement.fixture.stands_on_floor())
            .map(|placement| placement.anchor)
            .collect();
        let mut candidates = Vec::new();
        for (&anchor, route) in &self.routes {
            if route.steps > maximum || self.protected.contains(&anchor) || used.contains(&anchor) {
                continue;
            }
            for (side, direction) in SIDES.into_iter().enumerate() {
                let Some(exterior) = backing_wall(self.floor, anchor, direction) else {
                    continue;
                };
                let run = [(-direction.1, direction.0), (direction.1, -direction.0)]
                    .into_iter()
                    .filter(|&tangent| {
                        let next = move_point(anchor, tangent, 1);
                        self.routes.contains_key(&next)
                            && self.floor.edge_between(anchor, next).is_none()
                            && backing_wall(self.floor, next, direction) == Some(exterior)
                    })
                    .count();
                if matches!(fixture, Fixture::Bench | Fixture::Mailbank) && run == 0 {
                    continue;
                }
                let width_rank = if loose {
                    let Some(width_rank) = self.spare_lane(anchor, direction, &occupied) else {
                        continue;
                    };
                    width_rank
                } else {
                    0
                };
                candidates.push((
                    (
                        exterior,
                        width_rank,
                        route.steps.abs_diff(preferred),
                        2 - run,
                        facade_sample(seed ^ (fixture as u64) ^ side as u64, anchor),
                        anchor,
                        side,
                    ),
                    Placement {
                        anchor,
                        side,
                        fixture,
                    },
                ));
            }
        }
        candidates.sort_unstable_by_key(|candidate| candidate.0);
        if let Some((_, placement)) = candidates
            .into_iter()
            .find(|(_, placement)| !loose || self.preserves_routes(placement.anchor, &occupied))
        {
            fixtures.push(placement);
        }
    }

    fn spare_lane(
        &self,
        anchor: Point,
        direction: (i32, i32),
        occupied: &BTreeSet<Point>,
    ) -> Option<u8> {
        if self.spine.contains(&anchor) {
            return None;
        }
        let open = |from, to| {
            self.routes.contains_key(&to)
                && !occupied.contains(&to)
                && self.floor.edge_between(from, to).is_none()
        };
        let near = move_point(anchor, direction, -1);
        let far = move_point(anchor, direction, -2);
        if !open(anchor, near) {
            return None;
        }
        if open(near, far) {
            return Some(0);
        }
        // A shallow fixture on the outer side of a two-cell room still leaves
        // a full parallel walking lane. Both ends of that lane must be open.
        let tangent = (-direction.1, direction.0);
        [-1, 1]
            .into_iter()
            .all(|step| open(near, move_point(near, tangent, step)))
            .then_some(1)
    }

    fn preserves_routes(&self, anchor: Point, occupied: &BTreeSet<Point>) -> bool {
        let remaining: BTreeSet<_> = self
            .routes
            .keys()
            .copied()
            .filter(|&point| point != anchor && !occupied.contains(&point))
            .collect();
        walk(self.floor, &remaining, self.entry).len() == remaining.len()
    }
}

fn move_point(point: Point, (dx, dy): (i32, i32), distance: i32) -> Point {
    Point::new(point.x + dx * distance, point.y + dy * distance)
}

fn neighbors(point: Point) -> impl Iterator<Item = Point> {
    SIDES
        .into_iter()
        .map(move |direction| move_point(point, direction, 1))
}

/// The value indicates an exterior wall, considered after usable interior partitions.
fn backing_wall(floor: &FloorPlan, anchor: Point, direction: (i32, i32)) -> Option<bool> {
    let next = move_point(anchor, direction, 1);
    match floor.edge_between(anchor, next).map(|edge| edge.kind) {
        Some(FloorEdgeKind::Wall) => Some(floor.cell(next).is_none()),
        Some(FloorEdgeKind::Window | FloorEdgeKind::Door { .. }) => None,
        None if floor.cell(next) == Some(FloorCellKind::Wall) => {
            match floor.cell(move_point(anchor, direction, 2)) {
                Some(FloorCellKind::Room(_) | FloorCellKind::Wall) => Some(false),
                None => Some(true),
                Some(FloorCellKind::Opening | FloorCellKind::Door) => None,
            }
        }
        None => None,
    }
}

fn public_entry(
    plan: &BuildingPlan,
    floor: &FloorPlan,
    passable: &BTreeSet<Point>,
) -> Option<Point> {
    let shop_door = plan.storefront.as_ref().map(|shop| shop.entrance);
    let explicit = floor.edges.iter().filter_map(|edge| {
        let FloorEdgeKind::Door { anchor } = edge.kind else {
            return None;
        };
        (Some(anchor) != shop_door)
            .then(|| {
                [(edge.a, edge.b), (edge.b, edge.a)]
                    .into_iter()
                    .find_map(|(inside, outside)| {
                        (passable.contains(&inside) && floor.cell(outside).is_none())
                            .then_some((anchor, inside))
                    })
            })
            .flatten()
    });
    let cells = floor.cells.iter().filter_map(|cell| {
        if cell.kind != FloorCellKind::Door || Some(cell.point) == shop_door {
            return None;
        }
        SIDES.into_iter().find_map(|direction| {
            let inside = move_point(cell.point, direction, -1);
            let outside = move_point(cell.point, direction, 1);
            (passable.contains(&inside)
                && floor.cell(outside).is_none()
                && floor.edge_between(cell.point, inside).is_none())
            .then_some((cell.point, inside))
        })
    });
    cells
        .chain(explicit)
        .min_by_key(|&(door, _)| {
            (
                door.x.abs_diff(plan.door.x) + door.y.abs_diff(plan.door.y),
                door,
            )
        })
        .map(|(_, inside)| inside)
}

fn walk(floor: &FloorPlan, passable: &BTreeSet<Point>, entry: Point) -> BTreeMap<Point, Route> {
    let mut routes = BTreeMap::new();
    if !passable.contains(&entry) {
        return routes;
    }
    routes.insert(
        entry,
        Route {
            previous: None,
            steps: 0,
        },
    );
    let mut queue = VecDeque::from([entry]);
    while let Some(point) = queue.pop_front() {
        let steps = routes[&point].steps + 1;
        for next in neighbors(point) {
            if passable.contains(&next)
                && floor.edge_between(point, next).is_none()
                && let std::collections::btree_map::Entry::Vacant(destination) = routes.entry(next)
            {
                destination.insert(Route {
                    previous: Some(point),
                    steps,
                });
                queue.push_back(next);
            }
        }
    }
    routes
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::{
        PropRole, PropSlot,
        storeys::{DwellingPlan, FloorCell, StairFlight, StoreyPosition},
    };

    fn apartment() -> BuildingPlan {
        let door = Point::new(4, 0);
        let tiles = (0..=10)
            .flat_map(|x| (0..=8).map(move |y| Point::new(x, y)))
            .collect::<Vec<_>>();
        let floors = (0..=1)
            .map(|level| FloorPlan {
                level,
                edges: Vec::new(),
                props: vec![PropSlot {
                    point: Point::new(5, 3),
                    role: PropRole::Lamp,
                    facing: 0,
                }],
                cells: tiles
                    .iter()
                    .copied()
                    .map(|point| FloorCell {
                        point,
                        kind: if level == 0 && point == door {
                            FloorCellKind::Door
                        } else if point.x == 6 && (2..=4).contains(&point.y)
                            || [0, 10].contains(&point.x)
                            || [0, 8].contains(&point.y)
                        {
                            FloorCellKind::Wall
                        } else if level == 0 && point == Point::new(2, 1) {
                            FloorCellKind::Room(RoomKind::Reception)
                        } else {
                            FloorCellKind::Room(RoomKind::Circulation)
                        },
                    })
                    .collect(),
            })
            .collect();
        let stairs = vec![StairFlight {
            lower: StoreyPosition {
                point: Point::new(4, 6),
                level: 0,
            },
            upper: StoreyPosition {
                point: Point::new(4, 6),
                level: 1,
            },
            treads: [Point::new(4, 4), Point::new(4, 5), Point::new(4, 6)],
        }];
        let dwellings = (0..=1)
            .map(|level| DwellingPlan {
                entrance: StoreyPosition {
                    point: Point::new(8, 5),
                    level,
                },
                cells: vec![Point::new(8, 3), Point::new(8, 4)],
            })
            .collect();
        BuildingPlan {
            id: door,
            kind: BuildingKind::Apartment,
            storeys: 2,
            door,
            supply: Point::new(1, 1),
            tiles,
            room_tiles: Vec::new(),
            props: Vec::new(),
            resolved_storeys: Some(Box::new(BuildingStoreys {
                id: door,
                floors,
                stairs,
                upper_home: Default::default(),
                lodging: Default::default(),
                kitchen_runs: Default::default(),
                domestic_rooms: Default::default(),
                seating: Default::default(),
            })),
            dwellings,
            detached_family: None,
            storefront: None,
        }
    }

    #[test]
    fn furnishing_and_floor_finish_follow_the_same_shared_area() {
        let plan = apartment();
        for level in [0, 1] {
            let cells = common_cells(&plan, level);
            let places = layout(&plan, level, 42);
            assert_eq!(places, layout(&plan, level, 42));
            assert!(!places.is_empty());
            assert_eq!(places.last().unwrap().fixture, Fixture::Sconce);
            assert!(cells.windows(2).all(|pair| pair[0] < pair[1]));
            assert!(cells.contains(&Point::new(2, 1)));
            for &private in &plan.dwellings[usize::from(level as u8)].cells {
                assert!(!cells.contains(&private));
            }
            for placement in places {
                let point = placement.anchor;
                assert!(cells.contains(&point));
                assert_ne!(point, Point::new(5, 3));
                assert!(
                    ![
                        Point::new(4, 0),
                        Point::new(8, 5),
                        Point::new(4, 4),
                        Point::new(4, 5),
                        Point::new(4, 6)
                    ]
                    .into_iter()
                    .any(
                        |protected| point.x.abs_diff(protected.x) + point.y.abs_diff(protected.y)
                            <= 1
                    )
                );
                let floor = plan
                    .resolved_storeys
                    .as_deref()
                    .unwrap()
                    .floor(level)
                    .unwrap();
                assert!(backing_wall(floor, point, SIDES[placement.side]).is_some());
                if level > 0 {
                    assert!(matches!(
                        placement.fixture,
                        Fixture::LevelPlaque | Fixture::Sconce
                    ));
                }
            }
        }
    }

    #[test]
    fn two_cell_rooms_need_a_clear_parallel_lane_for_floor_fixtures() {
        let points: BTreeSet<_> = (1..=5)
            .flat_map(|x| (1..=2).map(move |y| Point::new(x, y)))
            .collect();
        let floor = FloorPlan {
            edges: Vec::new(),
            level: 0,
            cells: points
                .iter()
                .copied()
                .map(|point| FloorCell {
                    point,
                    kind: FloorCellKind::Room(RoomKind::Circulation),
                })
                .collect(),
            props: Vec::new(),
        };
        let entry = Point::new(1, 2);
        let anchor = Point::new(3, 1);
        let site = CommonArea {
            floor: &floor,
            entry,
            protected: BTreeSet::new(),
            routes: walk(&floor, &points, entry),
            spine: BTreeSet::from([entry]),
        };
        assert_eq!(site.spare_lane(anchor, (0, -1), &BTreeSet::new()), Some(1));
        assert!(site.preserves_routes(anchor, &BTreeSet::new()));
        assert_eq!(
            site.spare_lane(anchor, (0, -1), &BTreeSet::from([Point::new(2, 2)])),
            None
        );
        assert_eq!(site.spare_lane(entry, (-1, 0), &BTreeSet::new()), None);
    }
}
