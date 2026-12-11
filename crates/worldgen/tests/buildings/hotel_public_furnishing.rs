use std::collections::{BTreeSet, VecDeque};

use worldgen::{
    BuildingPlan, Point, PropRole, PropSlot,
    furnishing::lodging::public_waiting,
    hall_hotel::{HallHotelProgram, HallHotelSpace},
    hotel::HotelSpace,
    regional::{HOTEL_PUBLIC_FIT_REGION_GENERATOR_VERSION as FIT, RegionalWorld},
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};

fn step(p: Point, facing: u8) -> Point {
    let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(facing % 4)];
    Point::new(p.x + dx, p.y + dy)
}

fn reach(
    floor: &FloorPlan,
    entry: Point,
    public: impl Fn(Point) -> bool,
    wide: bool,
) -> BTreeSet<Point> {
    let occupied: BTreeSet<_> = floor.props.iter().map(|f| f.point).collect();
    let clear = |q| {
        public(q) && !occupied.contains(&q) && floor.cell(q).is_some_and(FloorCellKind::walkable)
    };
    let open = |p, q| {
        floor
            .edge_between(p, q)
            .is_none_or(|e| matches!(e.kind, FloorEdgeKind::Door { .. }))
    };
    let mut found = BTreeSet::from([entry]);
    let mut queue = VecDeque::from([entry]);
    while let Some(p) = queue.pop_front() {
        for d in 0..4 {
            let q = step(p, d);
            let second_lane = |side| {
                let a = step(p, side);
                let b = step(q, side);
                clear(a) && clear(b) && open(p, a) && open(a, b) && open(b, q)
            };
            if clear(q)
                && open(p, q)
                && (!wide || second_lane(d + 1) || second_lane(d + 3))
                && found.insert(q)
            {
                queue.push_back(q);
            }
        }
    }
    found
}

fn verify(
    current: &BuildingPlan,
    previous: &BuildingPlan,
    public: impl Fn(Point) -> bool,
    counter: impl Fn(Point) -> bool,
) {
    assert!(public_waiting(previous).is_none());
    let fit = public_waiting(current).expect("existing reception fits public waiting");
    let a = current.resolved_storeys.as_ref().unwrap();
    let b = previous.resolved_storeys.as_ref().unwrap();
    let floor = a.floor(0).unwrap();
    let old = b.floor(0).unwrap();
    assert_eq!(current.door, previous.door);
    assert_eq!(current.props, floor.props);
    assert_eq!(floor.cells, old.cells);
    assert_eq!(floor.edges, old.edges);
    assert_eq!(a.stairs, b.stairs);
    assert_eq!(a.floors[1..], b.floors[1..]);
    assert_eq!(a.lodging, b.lodging);
    assert!(old.props.iter().all(|p| floor.props.contains(p)));
    assert!(
        floor
            .props
            .windows(2)
            .all(|pair| pair[0].point < pair[1].point)
    );
    let found = reach(floor, current.door, &public, false);
    let before = reach(old, previous.door, &public, false);
    let wide = reach(floor, current.door, &public, true);
    let previous_wide = reach(old, previous.door, &public, true);
    let counters: Vec<_> = old
        .props
        .iter()
        .filter(|p| p.role == PropRole::Counter && counter(p.point))
        .filter(|p| {
            [p.facing, p.facing + 2].into_iter().all(|d| {
                let q = step(p.point, d);
                before.contains(&q) && old.edge_between(p.point, q).is_none()
            })
        })
        .collect();
    assert!(counters.len() >= 2);
    let mut contacts = Vec::new();
    for desk in &counters {
        contacts.extend([
            step(desk.point, desk.facing),
            step(desk.point, desk.facing + 2),
        ]);
    }
    for stairs in a.stairs.iter().filter(|s| s.lower.level == 0) {
        contacts.push(stairs.lower.point);
    }
    assert!(contacts.iter().all(|p| found.contains(p)));
    let wide_contacts = contacts
        .iter()
        .filter(|p| previous_wide.contains(p))
        .count();
    assert!(wide_contacts > 0);
    assert!(
        contacts
            .iter()
            .all(|p| !previous_wide.contains(p) || wide.contains(p))
    );
    assert_eq!(fit.seats.len(), 2);
    assert_eq!(step(fit.seats[0], fit.facing + 1), fit.seats[1]);
    let seats = fit.seats.iter().map(|&point| PropSlot {
        point,
        facing: fit.facing,
        role: PropRole::Chair,
    });
    let console = fit.side_table.map(|point| PropSlot {
        point,
        facing: fit.facing,
        role: PropRole::Table,
    });
    let rug = fit.rug.as_ref().unwrap();
    assert_eq!(rug.cells.len(), 4);
    let table = fit.coffee_table.unwrap();
    assert_eq!(table.role, PropRole::Table);
    let added: Vec<_> = seats.chain([table]).chain(console).collect();
    assert_eq!(floor.props.len() - old.props.len(), added.len());
    for prop in added {
        let approach = step(prop.point, prop.facing);
        assert!(floor.props.contains(&prop));
        assert!(old.props.iter().all(|p| p.point != prop.point));
        assert!(found.contains(&approach));
        assert!(floor.edge_between(prop.point, approach).is_none());
        assert!(floor.edges.iter().all(|e| {
            !matches!(e.kind, FloorEdgeKind::Door { .. }) || ![e.a, e.b].contains(&prop.point)
        }));
    }
    println!(
        "hotel {:?}: {} signed reception slots, {wide_contacts} two-lane endpoints, seats {:?}, table {:?}, side table {:?}",
        current.id,
        counters.len(),
        fit.seats,
        table.point,
        fit.side_table
    );
}

#[test]
fn mixed_and_dining_hotels_fit_waiting_beside_operational_reception() {
    for seed in [42, 731] {
        let world = RegionalWorld::with_version(seed, FIT).unwrap();
        let mixed = if seed == 42 {
            world.hotel_building_at(Point::new(63728, -214184))
        } else {
            world.first_hotel()
        }
        .unwrap();
        verify(
            mixed.plan(),
            &mixed.site.plan_with_version(seed, FIT - 1),
            |p| {
                matches!(
                    mixed.site.space_at(seed, p, 0),
                    Some(
                        HotelSpace::Lobby
                            | HotelSpace::Lounge
                            | HotelSpace::Hall
                            | HotelSpace::Transfer
                            | HotelSpace::Stairwell
                    )
                )
            },
            |p| mixed.site.space_at(seed, p, 0) == Some(HotelSpace::Lobby),
        );

        let dining = world.first_hall_hotel(HallHotelProgram::Dining34).unwrap();
        verify(
            dining.plan(),
            &dining.site.plan_with_version(seed, FIT - 1),
            |p| dining.site.space_at(seed, p, 0) == Some(HallHotelSpace::Hall),
            |p| dining.site.space_at(seed, p, 0) == Some(HallHotelSpace::Hall),
        );
        let compact = world.first_hall_hotel(HallHotelProgram::Compact32).unwrap();
        assert_eq!(
            compact.plan(),
            &compact.site.plan_with_version(seed, FIT - 1)
        );
        assert!(public_waiting(compact.plan()).is_none());
    }
}
