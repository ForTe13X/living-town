use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};
use worldgen::{
    Point, PropRole, RoomKind,
    furnishing::stock_surface,
    regional::{
        PARK_PAUSE_COURT_REGION_GENERATOR_VERSION, RegionalWorld,
        WARD_OBSERVATION_REGION_GENERATOR_VERSION, WardObservationLayout, WardObservationZone,
    },
    storeys::{FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan},
    windows::window_cadence,
};

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn at(p: Point, (dx, dy): (i32, i32)) -> Point {
    Point::new(p.x + dx, p.y + dy)
}

fn neighbors(p: Point) -> [Point; 4] {
    SIDES.map(|side| at(p, side))
}

fn paths(floor: &FloorPlan, area: &BTreeSet<Point>, from: Point) -> BTreeMap<Point, usize> {
    let occupied: BTreeSet<_> = floor.props.iter().map(|s| s.point).collect();
    let mut d = BTreeMap::from([(from, 0)]);
    let mut queue = VecDeque::from([from]);
    while let Some(p) = queue.pop_front() {
        let steps = d[&p] + 1;
        for q in neighbors(p) {
            if area.contains(&q)
                && !occupied.contains(&q)
                && floor.edge_between(p, q).is_none()
                && let Entry::Vacant(entry) = d.entry(q)
            {
                entry.insert(steps);
                queue.push_back(q);
            }
        }
    }
    d
}

#[test]
fn ward_observation_preserves_patients_and_care_routes_across_capacities() {
    let mut new_stations = [0; 3];
    let mut combined_rooms = 0;
    let mut fallback_stations = 0;
    let mut headwalls = 0;
    for seed in [42, 13781] {
        let before =
            RegionalWorld::with_version(seed, PARK_PAUSE_COURT_REGION_GENERATOR_VERSION).unwrap();
        let after =
            RegionalWorld::with_version(seed, WARD_OBSERVATION_REGION_GENERATOR_VERSION).unwrap();

        for plan in after.hospitals() {
            let archived = before.hospitals().find(|s| s.id == plan.id).unwrap();
            let old = archived.resolved_storeys.as_ref().unwrap();
            let current = plan.resolved_storeys.as_ref().unwrap();
            assert_eq!(old.stairs, current.stairs);
            assert_eq!(old.floor(0), current.floor(0));
            assert_eq!(archived.props, plan.props);
            assert_eq!(archived.room_tiles, plan.room_tiles);
            assert_eq!(archived.patient_rooms(), plan.patient_rooms());
            assert!(before.ward_observations(archived.id).is_empty());
            assert_eq!(
                after.clinical_alcoves(plan.id),
                before.clinical_alcoves(archived.id)
            );
            let rooms = archived.patient_rooms();
            let fit = after.ward_observations(plan.id);
            assert_eq!(
                fit.len(),
                rooms.iter().filter(|r| r.entrance.level > 0).count()
            );

            for floor in &current.floors {
                let old_floor = old.floor(floor.level).unwrap();
                let new: BTreeSet<_> = fit
                    .iter()
                    .filter(|room| room.doorway.level == floor.level)
                    .filter_map(|room| room.station.as_ref().filter(|station| !station.reused))
                    .map(|s| s.slot.point)
                    .collect();
                assert_eq!(old_floor.cells, floor.cells);
                assert_eq!(old_floor.edges, floor.edges);
                assert_eq!(
                    floor
                        .props
                        .iter()
                        .copied()
                        .filter(|s| !new.contains(&s.point))
                        .collect::<Vec<_>>(),
                    old_floor.props
                );
                assert_eq!(floor.props.len(), old_floor.props.len() + new.len());
            }

            for fit in fit {
                let room = rooms.iter().find(|w| w.entrance == fit.doorway).unwrap();
                let floor = current.floor(fit.doorway.level).unwrap();
                let old_floor = old.floor(fit.doorway.level).unwrap();
                let door = fit.doorway.point;
                let size = fit.beds.len();
                combined_rooms += usize::from(size >= 6);
                let expected = match size {
                    1 => WardObservationLayout::Private,
                    2 => WardObservationLayout::Shared,
                    _ => WardObservationLayout::Open,
                };
                assert_eq!(fit.layout, expected);
                assert!(neighbors(door).contains(&fit.inside));
                assert_eq!(fit.zone_at(fit.inside), Some(WardObservationZone::Entry));
                let area: BTreeSet<_> = room.cells.iter().copied().collect();
                assert_eq!(area, fit.zones().map(|(p, _)| p).collect::<BTreeSet<_>>());
                let old_walk = paths(old_floor, &area, door);
                let new_walk = paths(floor, &area, door);
                let added = fit
                    .station
                    .as_ref()
                    .filter(|s| !s.reused)
                    .map(|s| s.slot.point);
                assert!(
                    old_walk
                        .iter()
                        .all(|(&p, d)| added == Some(p) || new_walk.get(&p) == Some(d))
                );

                let occupies: BTreeSet<_> = floor.props.iter().map(|s| s.point).collect();
                let old_slots = old_floor.props.iter().filter(|s| area.contains(&s.point));
                let contact_before: BTreeSet<_> = old_slots
                    .flat_map(|slot| {
                        neighbors(slot.point).into_iter().filter(|&p| {
                            old_walk.contains_key(&p)
                                && p != door
                                && old_floor.edge_between(slot.point, p).is_none()
                        })
                    })
                    .collect();
                assert!(contact_before.iter().all(|p| !occupies.contains(p)));
                let mut fronts = BTreeSet::new();
                for bed in &fit.beds {
                    assert!(old_floor.props.contains(&bed.head));
                    assert_eq!(bed.head.role, PropRole::Cot);
                    assert_eq!(Some(bed.foot), old_floor.clinical_bed_foot(bed.head.point));
                    assert!(
                        bed.contacts
                            .iter()
                            .all(|p| new_walk.contains_key(p) && contact_before.contains(p))
                    );
                    let preferred = at(bed.head.point, SIDES[usize::from(bed.head.facing)]);
                    fronts.insert(
                        *bed.contacts
                            .iter()
                            .min_by_key(|&&p| (p != preferred, p))
                            .unwrap(),
                    );
                    if let Some(panel) = bed.headwall {
                        headwalls += 1;
                        assert_eq!(panel.bay, bed.head.point);
                        let forward = SIDES[usize::from(panel.facing)];
                        let outward = (-forward.0, -forward.1);
                        assert_eq!(panel.wall, at(panel.bay, outward));
                        assert_eq!(at(panel.bay, forward), bed.foot);
                        if let Some(edge) = floor.edge_between(panel.bay, panel.wall) {
                            assert_eq!(edge.kind, Edge::Wall);
                        } else {
                            assert_eq!(floor.cell(panel.wall), Some(Cell::Wall));
                            let along = if outward.0 == 0 {
                                panel.wall.x - plan.door.x
                            } else {
                                panel.wall.y - plan.door.y
                            };
                            assert!(
                                floor.cell(at(panel.wall, outward)).is_some()
                                    || along.rem_euclid(window_cadence(seed, plan.id)) != 0
                            );
                        }
                    }
                }
                for supply in &fit.supplies {
                    assert!(old_floor.props.contains(&supply.slot));
                    assert_eq!(supply.slot.role, PropRole::Shelf);
                    assert_eq!(
                        supply.stand,
                        at(supply.slot.point, SIDES[usize::from(supply.slot.facing)])
                    );
                    assert_eq!(supply.route.first(), Some(&door));
                    assert_eq!(supply.route.last(), Some(&supply.stand));
                    assert!(supply.route.iter().all(|p| new_walk.contains_key(p)));
                    fronts.insert(supply.stand);
                }
                for from in fronts {
                    let earlier = paths(old_floor, &area, from);
                    let current = paths(floor, &area, from);
                    assert!(
                        contact_before
                            .iter()
                            .all(|p| earlier.get(p) == current.get(p))
                    );
                }
                if let Some(station) = &fit.station {
                    assert!(floor.props.contains(&station.slot));
                    assert_eq!(
                        station.stand,
                        at(station.slot.point, SIDES[usize::from(station.slot.facing)])
                    );
                    assert!(stock_surface(RoomKind::Ward, station.slot.role).is_none());
                    assert_eq!(station.route.first(), Some(&door));
                    assert_eq!(station.route.last(), Some(&station.stand));
                    assert!(
                        station
                            .route
                            .windows(2)
                            .all(|pts| neighbors(pts[0]).contains(&pts[1])
                                && floor.edge_between(pts[0], pts[1]).is_none())
                    );
                    assert!(station.route.iter().all(|p| new_walk.contains_key(p)));
                    if station.reused {
                        fallback_stations += 1;
                        assert_eq!(station.slot.role, PropRole::Table);
                        assert!(old_floor.props.contains(&station.slot));
                    } else {
                        new_stations[expected as usize] += 1;
                        assert_eq!(station.slot.role, PropRole::MachineFrame);
                        assert!(
                            !old_floor
                                .props
                                .iter()
                                .any(|s| s.point == station.slot.point)
                        );
                        assert!(!contact_before.contains(&station.slot.point));
                        assert!(!contact_before.contains(&station.stand));
                    }
                }
            }
        }
        assert!(
            after
                .clinics()
                .all(|p| after.ward_observations(p.id).is_empty())
        );
    }
    assert!(combined_rooms > 0 && fallback_stations > 0 && headwalls > 0);
    assert!(new_stations.into_iter().all(|count| count > 0));
}
