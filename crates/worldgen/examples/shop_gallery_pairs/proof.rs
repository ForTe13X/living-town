//! Traverse the furnished grade, flight, public gallery and each private dwelling.
use std::collections::{BTreeSet, VecDeque};
use worldgen::{
    BuildingPlan, Point, PropRole, RoomKind,
    regional::ShopAccess,
    storeys::{FloorCellKind, StoreyPosition},
};

#[derive(Default)]
pub struct Evidence {
    pub bedrooms: [usize; 3],
    pub bedroom_cells: [usize; 3],
    pub private_cells: [usize; 3],
    pub gallery: usize,
    pub hall: usize,
    pub windows: usize,
    pub enters_living: usize,
    pub working_sides: usize,
    pub seated_living_entries: usize,
    /// Empty kitchen squares touching the kitchen counter, accessible with the neighbors shut.
    pub clear_counter_sides: usize,
    pub door_walks: [usize; 3],
}

fn neighbors(p: Point) -> [Point; 4] {
    [
        Point::new(p.x, p.y - 1),
        Point::new(p.x + 1, p.y),
        Point::new(p.x, p.y + 1),
        Point::new(p.x - 1, p.y),
    ]
}

pub fn verify(plan: &BuildingPlan, access: &ShopAccess) -> Evidence {
    let floors = plan.resolved_storeys.as_deref().unwrap();
    let [flight] = floors.stairs.as_slice() else {
        panic!("expected one shared stair")
    };
    let upper = floors.floor(1).unwrap();
    let grade = floors.floor(0).unwrap();
    let units = &plan.dwellings;
    assert!((2..=3).contains(&units.len()));
    assert_eq!(units[0].entrance, access.dwelling_door);
    assert_eq!(Some(units[1].entrance), access.second_dwelling_door);
    assert_eq!(units.get(2).map(|u| u.entrance), access.third_dwelling_door);
    assert!(access.has_shared_gallery());
    assert_eq!(flight.lower.point, access.resident_entrance);
    let mut private_points = BTreeSet::new();
    for unit in units {
        assert!(unit.cells.iter().all(|p| private_points.insert(*p)));
    }
    let mut evidence = Evidence::default();
    for e in &upper.edges {
        assert_eq!(e.kind, worldgen::storeys::FloorEdgeKind::Window);
        assert!(
            [e.a, e.b]
                .into_iter()
                .any(|p| access.is_gallery_hall_cell(p, 1)
                    && upper.cell(p).is_some_and(|c| c.walkable()))
        );
        assert!([e.a, e.b].into_iter().any(|p| upper.cell(p).is_none()));
        evidence.windows += 1;
    }
    let upper_props: BTreeSet<_> = upper.props.iter().map(|s| s.point).collect();
    assert_eq!(upper_props.len(), upper.props.len());
    let mut walkable = BTreeSet::new();
    for floor in &floors.floors {
        let occupied: BTreeSet<_> = floor.props.iter().map(|s| s.point).collect();
        for c in &floor.cells {
            let at = StoreyPosition {
                point: c.point,
                level: floor.level,
            };
            if c.kind.walkable()
                && !occupied.contains(&c.point)
                && !(at.level == 0 && (c.point == plan.door || c.point == access.stockroom_door))
            {
                walkable.insert(at);
            }
        }
    }
    for tread in flight.treads {
        assert_eq!(
            grade.cell(tread),
            Some(FloorCellKind::Room(RoomKind::Circulation))
        );
        assert_eq!(upper.cell(tread), Some(FloorCellKind::Opening));
    }
    let cases = std::iter::once((None, false))
        .chain((0..units.len()).map(|i| (Some(i), false)))
        .chain(access.gallery_hall_door.map(|_| (None, true)));
    for (selected, close_hall) in cases {
        let mut seen = BTreeSet::from([flight.lower]);
        let mut queue = VecDeque::from([(flight.lower, 0usize)]);
        while let Some((at, distance)) = queue.pop_front() {
            let horizontal = neighbors(at.point).map(|point| StoreyPosition { point, ..at });
            let climb = (at == flight.lower).then_some(flight.upper);
            for to in horizontal.into_iter().chain(climb) {
                if !walkable.contains(&to) || seen.contains(&to) {
                    continue;
                }
                if at.level == to.level
                    && floors
                        .floor(at.level)
                        .unwrap()
                        .edge_between(at.point, to.point)
                        .is_some()
                {
                    continue;
                }
                if close_hall && access.gallery_hall_door == Some(to) {
                    continue;
                }
                if let Some(index) = units.iter().position(|unit| unit.entrance == to) {
                    if selected != Some(index) {
                        continue;
                    }
                    // The floor survey reports steps from the upper landing, not grade ascent.
                    evidence.door_walks[index] = distance;
                }
                seen.insert(to);
                queue.push_back((to, distance + 1));
            }
        }
        if selected.is_none() {
            let gallery: BTreeSet<_> = upper
                .cells
                .iter()
                .filter(|c| c.kind.walkable() && access.is_exterior_stair_cell(c.point, 1))
                .map(|c| c.point)
                .collect();
            // Upper cells reachable with all private doors closed are public.
            // Closing the only entrance to the common hall leaves just the outdoor deck.
            let hall: BTreeSet<_> = upper
                .cells
                .iter()
                .filter(|c| c.kind.walkable() && access.is_gallery_hall_cell(c.point, 1))
                .map(|c| c.point)
                .chain(access.gallery_hall_door.map(|d| d.point))
                .collect();
            assert!(gallery.is_disjoint(&hall));
            let public: BTreeSet<_> = if close_hall {
                gallery.clone()
            } else {
                gallery.union(&hall).copied().collect()
            };
            assert_eq!(
                public,
                seen.iter()
                    .filter(|q| q.level == 1)
                    .map(|q| q.point)
                    .collect(),
                "public cells at {:?}",
                plan.id
            );
            evidence.gallery = gallery.len();
            evidence.hall = hall.len();
        }
        for (index, unit) in units.iter().enumerate() {
            for &p in &unit.cells {
                let at = StoreyPosition { point: p, level: 1 };
                assert_eq!(
                    seen.contains(&at),
                    selected == Some(index) && !upper_props.contains(&p),
                    "private membership {at:?} at {:?}",
                    plan.id
                );
            }
            if selected != Some(index) {
                continue;
            }
            let inside = access.gallery_latch_side(unit.entrance).unwrap();
            if upper.cell(inside) == Some(FloorCellKind::Room(RoomKind::Living)) {
                evidence.enters_living += 1;
                evidence.seated_living_entries += usize::from(upper.props.iter().any(|slot| {
                    slot.role == PropRole::Chair
                        && unit.cells.binary_search(&slot.point).is_ok()
                        && upper.cell(slot.point) == Some(FloorCellKind::Room(RoomKind::Living))
                }));
            }
            assert!(seen.contains(&StoreyPosition {
                point: inside,
                level: 1
            }));
            evidence.private_cells[index] = unit.cells.len();
            for (room, role) in [
                (RoomKind::Kitchen, PropRole::Counter),
                (RoomKind::Living, PropRole::Table),
                (RoomKind::Bath, PropRole::Counter),
                (RoomKind::Rest, PropRole::Cot),
            ] {
                assert!(
                    upper
                        .props
                        .iter()
                        .any(|s| unit.cells.binary_search(&s.point).is_ok()
                            && s.role == role
                            && upper.cell(s.point) == Some(FloorCellKind::Room(room))),
                    "unfurnished {room:?} at {:?}",
                    plan.id
                );
            }
            let bath: BTreeSet<_> = unit
                .cells
                .iter()
                .copied()
                .filter(|&p| upper.cell(p) == Some(FloorCellKind::Room(RoomKind::Bath)))
                .collect();
            assert_private_room(upper, &bath);
            let mut beds: BTreeSet<_> = unit
                .cells
                .iter()
                .copied()
                .filter(|&p| upper.cell(p) == Some(FloorCellKind::Room(RoomKind::Rest)))
                .collect();
            evidence.bedroom_cells[index] = beds.len();
            while let Some(p) = beds.pop_first() {
                let mut room = BTreeSet::from([p]);
                let mut pending = VecDeque::from([p]);
                while let Some(p) = pending.pop_front() {
                    for to in neighbors(p) {
                        if beds.remove(&to) {
                            room.insert(to);
                            pending.push_back(to);
                        }
                    }
                }
                assert_eq!(
                    upper
                        .props
                        .iter()
                        .filter(|s| s.role == PropRole::Cot && room.contains(&s.point))
                        .count(),
                    1
                );
                assert_private_room(upper, &room);
                evidence.bedrooms[index] += 1;
            }
            for slot in upper
                .props
                .iter()
                .filter(|s| unit.cells.binary_search(&s.point).is_ok())
            {
                let target = neighbors(slot.point)[usize::from(slot.facing)];
                assert!(
                    seen.contains(&StoreyPosition {
                        point: target,
                        level: 1
                    }),
                    "blocked {:?} working side at {:?}",
                    slot,
                    plan.id
                );
                if slot.role == PropRole::Counter
                    && upper.cell(slot.point) == Some(FloorCellKind::Room(RoomKind::Kitchen))
                {
                    evidence.clear_counter_sides += neighbors(slot.point)
                        .into_iter()
                        .filter(|&p| {
                            upper.cell(p) == Some(FloorCellKind::Room(RoomKind::Kitchen))
                                && seen.contains(&StoreyPosition { point: p, level: 1 })
                        })
                        .count();
                }
                evidence.working_sides += 1;
            }
        }
    }
    assert_eq!(evidence.working_sides, upper.props.len());
    assert!(
        evidence.door_walks[..units.len()]
            .iter()
            .all(|&steps| steps > 0)
    );
    if units.len() == 2 {
        assert!(evidence.door_walks[1] > evidence.door_walks[0]);
    }
    evidence
}

// A shut bedroom or bath has one operable exit and no open side to the living space.
fn assert_private_room(floor: &worldgen::storeys::FloorPlan, room: &BTreeSet<Point>) {
    let mut doors = BTreeSet::new();
    for &point in room {
        for to in neighbors(point) {
            match floor.cell(to) {
                Some(FloorCellKind::Door) => {
                    doors.insert(to);
                }
                Some(FloorCellKind::Room(_)) => assert!(room.contains(&to)),
                Some(FloorCellKind::Wall) => {}
                _ => panic!("unenclosed bedroom or bath at {point:?}"),
            }
        }
    }
    assert_eq!(
        doors.len(),
        1,
        "private room must have one individual swing"
    );
}
