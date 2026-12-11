use std::collections::BTreeSet;
use worldgen::{
    Point, PropRole, RoomKind,
    regional::{
        CORRUGATED_REGION_GENERATOR_VERSION as ARCHIVE,
        HOSPITAL_ADMISSIONS_REGION_GENERATOR_VERSION, HospitalAdmissionTier, RegionalWorld,
    },
    storeys::{FloorCellKind as Cell, StoreyPosition},
};

const DIRECTIONS: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

fn offset(point: Point, [x, y]: [i32; 2]) -> Point {
    Point::new(point.x + x, point.y + y)
}

#[test]
fn ordinary_campuses_fit_signed_admissions_and_keep_the_care_routes() {
    for (seed, campus, door, exam, tier) in [
        (
            42,
            Point::new(55635, -192124),
            Point::new(55638, -192127),
            Point::new(55632, -192127),
            HospitalAdmissionTier::Standard,
        ),
        (
            13781,
            Point::new(38188, -220443),
            Point::new(38191, -220440),
            Point::new(38191, -220446),
            HospitalAdmissionTier::Compact,
        ),
    ] {
        let old = RegionalWorld::with_version(seed, ARCHIVE).unwrap();
        let fitted =
            RegionalWorld::with_version(seed, HOSPITAL_ADMISSIONS_REGION_GENERATOR_VERSION)
                .unwrap();
        assert!(old.hospital_admissions(campus).is_empty());
        let [admission] = fitted.hospital_admissions(campus) else {
            panic!("one main admissions room at {campus:?}");
        };
        assert_eq!(admission.door, door);
        assert_eq!(admission.exam, Some(exam));
        assert_eq!(admission.tier, tier);
        let old_campus = old
            .medical_campuses()
            .iter()
            .find(|c| c.entrance == campus)
            .unwrap();
        let current = fitted
            .medical_campuses()
            .iter()
            .find(|c| c.entrance == campus)
            .unwrap();
        assert_eq!(current.approaches, old_campus.approaches);
        assert_eq!(current.lift(), old_campus.lift());
        assert_eq!(
            fitted.medical_stretcher_transfer_at(campus),
            old.medical_stretcher_transfer_at(campus)
        );
        assert_eq!(
            fitted.medical_exam_workgroups(campus),
            old.medical_exam_workgroups(campus)
        );
        let old_storeys = old_campus.building().resolved_storeys.as_ref().unwrap();
        let storeys = current.building().resolved_storeys.as_ref().unwrap();
        assert_eq!(storeys.stairs, old_storeys.stairs);
        assert_eq!(&storeys.floors[1..], &old_storeys.floors[1..]);
        let before = old_storeys.floor(0).unwrap();
        let grade = storeys.floor(0).unwrap();
        let room: BTreeSet<_> = admission.room_cells.iter().copied().collect();
        assert_eq!(room.len(), 63);
        assert_eq!(grade.room_region(admission.room, |_| true), room);
        assert_eq!(grade.cells, before.cells);
        assert_eq!(grade.edges, before.edges);
        assert_eq!(current.building().props, grade.props);
        assert!(
            grade
                .props
                .iter()
                .filter(|slot| !room.contains(&slot.point))
                .eq(before
                    .props
                    .iter()
                    .filter(|slot| !room.contains(&slot.point)))
        );
        let [lower, standing] = admission.desk;
        let front = DIRECTIONS[usize::from(lower.facing)];
        assert_eq!(standing.point, offset(lower.point, [front[1], -front[0]]));
        for (index, desk) in admission.desk.iter().enumerate() {
            assert_eq!(desk.role, PropRole::Counter);
            assert_eq!(desk.facing, lower.facing);
            assert!(grade.props.contains(desk));
            assert_eq!(admission.visitor[index], offset(desk.point, front));
            assert_eq!(
                admission.clerk[index],
                offset(desk.point, [-front[0], -front[1]])
            );
        }
        assert!(grade.props.contains(&admission.clerk_seat));
        assert_eq!(
            offset(admission.clerk_seat.point, front),
            admission.clerk[0]
        );
        let seat_count = match tier {
            HospitalAdmissionTier::Compact => 3,
            HospitalAdmissionTier::Standard => 4,
        };
        assert_eq!(admission.seats.len(), seat_count);
        assert_eq!(admission.queue.len(), seat_count - 1);
        for seat in &admission.seats {
            assert_eq!(seat.role, PropRole::Chair);
            assert!(grade.props.contains(seat));
            let front = DIRECTIONS[usize::from(seat.facing)];
            assert_eq!(
                grade.cell(offset(seat.point, [-front[0], -front[1]])),
                Some(Cell::Wall)
            );
        }
        let directory = admission.directory.unwrap();
        assert_eq!(grade.cell(directory.wall), Some(Cell::Wall));
        assert_eq!(offset(directory.wall, directory.facing), directory.read);
        assert_eq!(grade.cell(door), Some(Cell::Door));
        assert_eq!(grade.cell(exam), Some(Cell::Door));
        let position = |point| StoreyPosition { point, level: 0 };
        let old_paths = old_storeys.reachable_cells(position(campus), |_| true);
        let paths = storeys.reachable_cells(position(campus), |_| true);
        assert_eq!(
            paths
                .iter()
                .filter(|at| at.level != 0 || !room.contains(&at.point))
                .collect::<Vec<_>>(),
            old_paths
                .iter()
                .filter(|at| at.level != 0 || !room.contains(&at.point))
                .collect::<Vec<_>>()
        );
        for point in admission
            .visitor
            .into_iter()
            .chain(admission.clerk)
            .chain(admission.queue.iter().copied())
            .chain([
                admission.room,
                admission.companion,
                directory.read,
                door,
                exam,
            ])
        {
            assert!(paths.contains(&position(point)));
            assert!(!grade.props.iter().any(|slot| slot.point == point));
        }
        for point in admission
            .visitor
            .into_iter()
            .chain(admission.queue.iter().copied())
        {
            assert!(
                old_paths.contains(&position(point)),
                "matched capture at {point:?}"
            );
        }
        assert_eq!(
            grade.cell(admission.companion),
            Some(Cell::Room(RoomKind::Reception))
        );
        assert!(!admission.queue.contains(&admission.companion));
    }
}
