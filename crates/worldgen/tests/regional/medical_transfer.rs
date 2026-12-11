use std::collections::BTreeSet;
use worldgen::{
    Feature, Point, PropRole, RoomKind, Terrain,
    regional::{
        MEDICAL_EMERGENCY_COURT_REGION_GENERATOR_VERSION,
        MEDICAL_STRETCHER_REGION_GENERATOR_VERSION, MedicalStretcherAction, RegionalWorld,
    },
    storeys::FloorCellKind,
};

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}

#[test]
fn fitted_transfer_rolls_and_repositions_to_original_exam_cot_in_two_orientations() {
    let mut approaches = BTreeSet::new();
    for (seed, bay, cot, dock) in [
        (
            42,
            2,
            Point::new(55661, -192166),
            Point::new(55662, -192166),
        ),
        (
            13781,
            3,
            Point::new(38230, -220417),
            Point::new(38230, -220416),
        ),
    ] {
        let archive =
            RegionalWorld::with_version(seed, MEDICAL_EMERGENCY_COURT_REGION_GENERATOR_VERSION)
                .unwrap();
        let world =
            RegionalWorld::with_version(seed, MEDICAL_STRETCHER_REGION_GENERATOR_VERSION).unwrap();
        let archived = &archive.medical_campuses()[0];
        let campus = &world.medical_campuses()[0];
        assert_eq!(campus.building(), archived.building());
        assert_eq!(campus.approaches, archived.approaches);
        let public = campus.parking.as_ref().unwrap();
        let archived_public = archived.parking.as_ref().unwrap();
        assert_eq!(public.bays, archived_public.bays);
        assert_eq!(public.islands, archived_public.islands);
        assert!(public.pavement().eq(archived_public.pavement()));
        assert_eq!(public.walk_to_entrance, archived_public.walk_to_entrance);
        let prior = archived.emergency.as_ref().unwrap();
        let court = campus.emergency.as_ref().unwrap();
        assert!(prior.transfer.is_none());
        assert!(
            archive
                .medical_stretcher_transfer_at(archived.entrance)
                .is_none()
        );
        assert_eq!(court.walk_to_door, prior.walk_to_door);
        assert_eq!(court.road_mouth, prior.road_mouth);
        assert_eq!(court.bays, prior.bays);
        for (p, surface) in prior.surfaces() {
            assert_eq!(court.surface_at(p), Some(surface));
            assert_eq!(world.tile(p), archive.tile(p));
        }
        for p in public.pavement().chain(
            campus
                .approaches
                .iter()
                .flat_map(|a| a.points.iter().copied()),
        ) {
            assert_eq!(world.tile(p), archive.tile(p));
        }
        let transfer = world
            .medical_stretcher_transfer_at(campus.entrance)
            .unwrap();
        assert_eq!(court.transfer.as_ref(), Some(transfer));
        approaches.insert(court.aisle.along);
        assert_eq!(transfer.bay, bay);
        assert_eq!(transfer.cot, cot);
        assert_eq!(transfer.bedside, dock);
        assert_eq!(transfer.entry, court.door);
        assert!(court.bays[usize::from(bay)].parked);
        assert_eq!(transfer.staging, court.bays[usize::from(bay)].staging);
        assert_eq!(transfer.steps[0].at, transfer.staging);
        assert_eq!(transfer.steps[0].action, MedicalStretcherAction::Start);
        assert_eq!(transfer.steps[0].operator_path, [transfer.start_control]);
        assert!(transfer.contacts_at(0).contains(&transfer.start_control));
        assert_eq!(transfer.steps.last().unwrap().at, dock);
        assert!(
            transfer
                .steps
                .iter()
                .any(|step| step.at == transfer.room_door)
        );
        assert!(transfer.steps.iter().any(|step| step.at == transfer.entry));
        let floor = campus
            .building()
            .resolved_storeys
            .as_ref()
            .unwrap()
            .floor(0)
            .unwrap();
        assert_eq!(
            floor.cell(cot),
            Some(FloorCellKind::Room(RoomKind::Examination))
        );
        assert_eq!(floor.clinical_bed_foot(cot), Some(transfer.foot));
        assert!(
            floor
                .props
                .iter()
                .any(|p| p.point == cot && p.role == PropRole::Cot)
        );
        let valid = |p| {
            if world.tile(p).feature == Some(Feature::Door) {
                return [(0, -1), (1, 0), (0, 1), (-1, 0)]
                    .into_iter()
                    .map(|(x, y)| Point::new(p.x + x, p.y + y))
                    .all(|q| match floor.cell(q) {
                        Some(FloorCellKind::Room(kind)) => matches!(
                            kind,
                            RoomKind::Circulation | RoomKind::Examination | RoomKind::Nursing
                        ),
                        _ => true,
                    });
            }
            world.tile(p).walkable() && !world.ground_detail_blocks_at(p)
        };
        let mut prior_contact = transfer.start_control;
        let mut pivots = 0;
        for (i, pair) in transfer.steps.windows(2).enumerate() {
            let [before, next] = pair else { unreachable!() };
            let [[from, to]] = &next.controls[..] else {
                panic!("missing verified paired contact")
            };
            assert_eq!(next.operator_path.first(), Some(&prior_contact));
            assert_eq!(next.operator_path.last(), Some(from));
            assert!(
                next.operator_path
                    .iter()
                    .all(|&p| valid(p) && !before.footprint_cells().contains(&p))
            );
            assert!(
                next.operator_path
                    .windows(2)
                    .all(|p| distance(p[0], p[1]) == 1)
            );
            assert!(transfer.contacts_at(i).contains(from));
            assert!(transfer.contacts_at(i + 1).contains(to));
            assert!(valid(*to) && !next.footprint_cells().contains(to));
            assert!(next.swept_cells().iter().copied().all(valid));
            for &p in next.swept_cells() {
                if floor.cell(p) == Some(FloorCellKind::Door) {
                    assert!(next.doors.contains(&p));
                }
            }
            match next.action {
                MedicalStretcherAction::PivotLeft | MedicalStretcherAction::PivotRight => {
                    pivots += 1;
                    assert_eq!(distance(before.at, next.at), 0);
                    assert_eq!(from, to);
                    assert!(!next.swept_cells().contains(from));
                    assert_eq!(next.swept_cells().len(), 7);
                }
                MedicalStretcherAction::Advance | MedicalStretcherAction::Reverse => {
                    assert_eq!(distance(before.at, next.at), 1);
                    assert_eq!(before.heading, next.heading);
                    assert_eq!(distance(*from, *to), 1);
                    assert_eq!(next.swept_cells().len(), 4);
                }
                MedicalStretcherAction::Start => panic!("only first step starts a transfer"),
            }
            prior_contact = *to;
        }
        assert!(pivots >= 3);
        for p in transfer.new_pavement() {
            assert!(matches!(
                archive.tile(*p).terrain,
                Terrain::Grass | Terrain::Field
            ));
            assert_eq!(world.tile(*p).terrain, Terrain::Pavement);
            assert_eq!(world.tile(*p).elevation, archive.tile(*p).elevation);
        }
        println!(
            "seed {seed}: bay {bay}, cot {cot:?}, {} moves, {pivots} pivots, {} new paved cells",
            transfer.steps.len() - 1,
            transfer.new_pavement().len()
        );
    }
    assert_eq!(approaches.len(), 2);
}
