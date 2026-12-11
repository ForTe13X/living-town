use std::collections::{BTreeSet, VecDeque};

use worldgen::{
    Feature, Point, PropRole, RoomKind, Terrain,
    regional::{
        CivicVenue, RegionalWorld, TractParcelKind,
        URBAN_CINEMA_REGION_GENERATOR_VERSION as VERSION,
        venue::{neighborhood, twin},
    },
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan},
};

const SIDES: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

fn clear_walk(floor: &FloorPlan, from: Point, destination: Point) -> bool {
    let occupied: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
    let mut seen = BTreeSet::from([from]);
    let mut queue = VecDeque::from([from]);
    while let Some(point) = queue.pop_front() {
        if point == destination {
            return true;
        }
        for (dx, dy) in SIDES {
            let next = Point::new(point.x + dx, point.y + dy);
            if !occupied.contains(&next)
                && floor.cell(next).is_some_and(FloorCellKind::walkable)
                && floor
                    .edge_between(point, next)
                    .is_none_or(|edge| matches!(edge.kind, FloorEdgeKind::Door { .. }))
                && seen.insert(next)
            {
                queue.push_back(next);
            }
        }
    }
    false
}

#[test]
fn neighborhood_cinemas_fit_an_owned_service_address_and_keep_other_programs() {
    let mut headings = BTreeSet::new();
    for seed in [42, 97, 13781] {
        let before = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
        let current = RegionalWorld::with_version(seed, VERSION).unwrap();
        let mut found = 0;
        assert_eq!(
            before.urban_districts().len(),
            current.urban_districts().len()
        );
        assert_eq!(before.twin_cinema_access(), current.twin_cinema_access());
        assert!(before.twin_cinemas().eq(current.twin_cinemas()));
        assert!(before.urban_cinema_accesses().next().is_none());
        for (old, new) in before
            .urban_districts()
            .iter()
            .zip(current.urban_districts())
        {
            assert_eq!(old.id, new.id);
            assert_eq!(old.road, new.road);
            assert_eq!(old.accesses, new.accesses);
            assert_eq!(old.blocks, new.blocks);
            assert_eq!(old.parcels.len(), new.parcels.len());
            for (old_parcel, parcel) in old.parcels.iter().zip(&new.parcels) {
                let Some(access) = current.urban_cinema_access(parcel.id) else {
                    assert_eq!(old_parcel, parcel);
                    continue;
                };
                found += 1;
                assert_eq!(old_parcel.id, parcel.id);
                assert_eq!(old_parcel.approach, parcel.approach);
                assert_eq!((old_parcel.min, old_parcel.max), (parcel.min, parcel.max));
                assert_eq!(parcel.kind, TractParcelKind::Service);
                assert_eq!(
                    old_parcel.plan().unwrap().civic_venue(),
                    Some(CivicVenue::Cinema)
                );
                assert_eq!(access.district, new.id);
                assert_eq!(access.inward, parcel.forward);
                assert_eq!(access.entrance, parcel.id);
                headings.insert(parcel.forward);
                assert!(new.accesses.contains(&access.road_mouth));
                assert!(current.road_link_covers(
                    access.regional_road[0],
                    access.regional_road[1],
                    access.road_mouth
                ));
                assert_eq!(
                    access.regional_curb_to_street.first(),
                    Some(&access.road_mouth)
                );
                assert_eq!(
                    access.regional_curb_to_street.last(),
                    access.street_to_door.first()
                );
                assert_eq!(access.street_to_door.last(), Some(&parcel.id));
                assert_eq!(access.street_to_door.len(), 6);
                assert!(access.regional_curb_to_street.len() > 2);
                assert!(
                    access
                        .regional_curb_to_street
                        .iter()
                        .all(|&p| current.tile(p).terrain == Terrain::Road)
                );
                assert!(
                    access.street_to_door[1..5]
                        .iter()
                        .all(|&p| current.tile(p).terrain == Terrain::Pavement)
                );
                assert_eq!(current.tile(parcel.id).feature, Some(Feature::Door));
                for leg in [&access.regional_curb_to_street, &access.street_to_door] {
                    for steps in leg.windows(2) {
                        assert_eq!(distance(steps[0], steps[1]), 1);
                        assert!(
                            current
                                .tile(steps[0])
                                .elevation
                                .abs_diff(current.tile(steps[1]).elevation)
                                <= 1
                        );
                    }
                }

                let plan = parcel.plan().unwrap();
                assert!(!twin::is_twin(&plan));
                assert_eq!(plan.tiles.len(), 165);
                assert!(plan.tiles.iter().all(|point| {
                    (parcel.min.x..parcel.max.x).contains(&point.x)
                        && (parcel.min.y..parcel.max.y).contains(&point.y)
                }));
                let mut ground = plan
                    .tiles
                    .iter()
                    .map(|&point| current.atlas().sample(point).unwrap().elevation_m);
                let first = ground.next().unwrap();
                let (low, high) = ground.fold((first, first), |(low, high), elevation| {
                    (low.min(elevation), high.max(elevation))
                });
                assert!(high - low <= 1);
                let hall = neighborhood::auditorium(&plan).unwrap();
                assert_eq!(hall.seats.len(), 28);
                assert_eq!(hall.facing, access.inward);
                assert_eq!(hall.projector.level, 1);
                let storeys = plan.resolved_storeys.as_ref().unwrap();
                let grade = storeys.floor(0).unwrap();
                let upper = storeys.floor(1).unwrap();
                let [stair] = storeys.stairs.as_slice() else {
                    panic!("one projection stair")
                };
                assert_eq!(grade.room_region(hall.screen.point, |_| true).len(), 78);
                assert_eq!(grade.cell(hall.door), Some(FloorCellKind::Door));
                assert!(
                    grade
                        .props
                        .iter()
                        .any(|slot| slot.role == PropRole::Counter)
                );
                assert!(
                    grade
                        .cells
                        .iter()
                        .any(|cell| cell.kind == FloorCellKind::Room(RoomKind::Bath))
                );
                assert!(clear_walk(grade, parcel.id, stair.lower.point));
                assert!(clear_walk(grade, parcel.id, hall.door));
                assert!(clear_walk(
                    upper,
                    stair.upper.point,
                    hall.projection_work.point
                ));
                for tread in stair.treads {
                    assert!(grade.cell(tread).is_some_and(FloorCellKind::walkable));
                    assert_eq!(upper.cell(tread), Some(FloorCellKind::Opening));
                }
                assert_eq!(
                    upper
                        .cells
                        .iter()
                        .filter(|cell| cell.kind == FloorCellKind::Opening)
                        .count(),
                    81
                );
                assert!(
                    upper
                        .cells
                        .iter()
                        .filter(|cell| cell.kind.walkable())
                        .all(|cell| grade.cell(cell.point).is_some())
                );
                let blockers: BTreeSet<_> = grade.props.iter().map(|p| p.point).collect();
                for &seat in &hall.seats {
                    let slip = hall.row_access(seat).unwrap();
                    assert_eq!(slip.last(), Some(&seat));
                    assert!(!blockers.contains(&slip[0]));
                    assert!(clear_walk(grade, hall.door, slip[0]));
                    assert!(slip.windows(2).all(|step| distance(step[0], step[1]) == 1));
                }
            }
        }
        assert!(found > 0, "seed {seed}");
        assert_eq!(current.urban_cinema_accesses().count(), found);
    }
    assert!(headings.contains(&[0, 1]) && headings.contains(&[0, -1]));
}
