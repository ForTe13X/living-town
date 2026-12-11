use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};
use worldgen::{
    Point, PropRole, RoomKind,
    regional::{
        CLINICAL_PRIVACY_REGION_GENERATOR_VERSION, GUEST_SUITE_REGION_GENERATOR_VERSION,
        MEDICAL_EXAM_WORKGROUP_REGION_GENERATOR_VERSION,
        MEDICAL_STRETCHER_REGION_GENERATOR_VERSION, MedicalExamFixtureKind, RegionalWorld,
    },
    storeys::{FloorCellKind, FloorEdgeKind, FloorPlan, StoreyPosition},
};

const EXAM: FloorCellKind = FloorCellKind::Room(RoomKind::Examination);

fn step(p: Point, facing: u8, n: i32) -> Point {
    let (x, y) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(facing)];
    Point::new(p.x + x * n, p.y + y * n)
}

fn exam_steps(floor: &FloorPlan, cells: &BTreeSet<Point>, from: Point) -> BTreeMap<Point, usize> {
    let occupied: BTreeSet<_> = floor.props.iter().map(|slot| slot.point).collect();
    let mut reached = BTreeMap::from([(from, 0)]);
    let mut queue = VecDeque::from([from]);
    while let Some(p) = queue.pop_front() {
        let depth = reached[&p];
        for q in (0..4).map(|d| step(p, d, 1)) {
            if cells.contains(&q)
                && !occupied.contains(&q)
                && floor.edge_between(p, q).is_none()
                && let Entry::Vacant(next) = reached.entry(q)
            {
                next.insert(depth + 1);
                queue.push_back(q);
            }
        }
    }
    reached
}

#[test]
fn exam_privacy_signs_crossings_without_displacing_the_original_care_program() {
    let mut axes = BTreeSet::new();
    let mut surveyed = 0;
    let mut screened = 0;
    let mut seated = 0;
    for seed in [42, 13781] {
        let before =
            RegionalWorld::with_version(seed, GUEST_SUITE_REGION_GENERATOR_VERSION).unwrap();
        let after =
            RegionalWorld::with_version(seed, CLINICAL_PRIVACY_REGION_GENERATOR_VERSION).unwrap();
        let campus = &after.medical_campuses()[0];
        let entry = campus.entrance;
        let old = &before.medical_campuses()[0];
        assert_eq!(entry, old.entrance);
        assert_eq!(campus.emergency, old.emergency);
        let transfer = after.medical_stretcher_transfer_at(entry).unwrap();
        let protected: BTreeSet<_> = transfer
            .steps
            .iter()
            .flat_map(|s| {
                s.swept_cells()
                    .iter()
                    .chain(s.footprint_cells())
                    .chain(&s.operator_path)
                    .chain(s.controls.iter().flatten())
                    .copied()
            })
            .chain([transfer.room_door, transfer.bedside])
            .collect();
        let levels = campus.building().resolved_storeys.as_ref().unwrap();
        let past = old.building().resolved_storeys.as_ref().unwrap();
        assert_eq!(levels.stairs, past.stairs);
        let groups = after.medical_exam_workgroups(entry);
        let earlier = before.medical_exam_workgroups(entry);
        assert_eq!(groups.len(), earlier.len());
        for (group, old_group) in groups.iter().zip(earlier) {
            let mut normalized = group.clone();
            normalized.consultation = None;
            normalized.privacy = None;
            assert_eq!(&normalized, old_group);
            let floor = levels.floor(group.room.level).unwrap();
            let old_floor = past.floor(floor.level).unwrap();
            assert_eq!(floor.cells, old_floor.cells);
            assert_eq!(floor.props, old_floor.props);
            surveyed += 1;
            let cells = old_floor.room_region(group.room.point, |_| true);
            if let Some(chair) = group.consultation.unwrap().chair {
                assert_eq!(chair.level, floor.level);
                let slot = floor
                    .props
                    .iter()
                    .find(|s| s.point == chair.point && s.role == PropRole::Chair)
                    .unwrap();
                let working = step(slot.point, slot.facing, 1);
                assert!(exam_steps(floor, &cells, group.records.working.point)[&working] <= 4);
                seated += 1;
            }
            let Some(screen) = &group.privacy else {
                continue;
            };
            assert!((1..=2).contains(&screen.edges.len()));
            screened += 1;
            assert_eq!(cells, floor.room_region(group.room.point, |_| true));
            for &[a, b] in &screen.edges {
                axes.insert(a.point.x == b.point.x);
                assert_eq!(a.level, floor.level);
                assert_eq!(b.level, floor.level);
                assert!(cells.contains(&a.point) && cells.contains(&b.point));
                assert!(old_floor.edge_between(a.point, b.point).is_none());
                assert_eq!(
                    floor.edge_between(a.point, b.point).unwrap().kind,
                    FloorEdgeKind::Wall
                );
                if floor.level == 0 {
                    assert!(!protected.contains(&a.point) && !protected.contains(&b.point));
                }
                for side in [a.point, b.point] {
                    assert!(!floor.props.iter().any(|s| s.point == side));
                    assert!(!group.fixtures().any(|s| s.working.point == side));
                }
            }
            for start in cells
                .iter()
                .copied()
                .filter(|&p| (0..4).any(|d| floor.cell(step(p, d, 1)) == Some(FloorCellKind::Door)))
            {
                assert_eq!(
                    exam_steps(floor, &cells, start),
                    exam_steps(old_floor, &cells, start)
                );
            }
        }
        for floor in &levels.floors {
            let prior = past.floor(floor.level).unwrap();
            let admitted: BTreeSet<_> = after
                .medical_exam_privacy_edges(entry, floor.level)
                .collect();
            for edge in &floor.edges {
                assert!(prior.edges.contains(edge) || admitted.contains(&[edge.a, edge.b]));
            }
        }
        let witness_door = if seed == 42 {
            Point::new(55632, -192127)
        } else {
            Point::new(38196, -220448)
        };
        assert!(
            groups
                .iter()
                .any(|group| group.room_door.point == witness_door && group.privacy.is_some())
        );
    }
    assert_eq!(axes.len(), 2);
    assert!(seated > 0);
    println!("screened {screened} of {surveyed} fitted rooms, {seated} seated consultations");
}

#[test]
fn exam_workgroups_keep_original_counter_stock_addresses_and_shared_transfer_routes() {
    let mut wall_headings = BTreeSet::new();
    let mut upper_groups = 0;
    for seed in [42, 13781] {
        let old =
            RegionalWorld::with_version(seed, MEDICAL_STRETCHER_REGION_GENERATOR_VERSION).unwrap();
        let world =
            RegionalWorld::with_version(seed, MEDICAL_EXAM_WORKGROUP_REGION_GENERATOR_VERSION)
                .unwrap();
        let prior = &old.medical_campuses()[0];
        let campus = &world.medical_campuses()[0];
        assert_eq!(campus.entrance, prior.entrance);
        assert_eq!(campus.approaches, prior.approaches);
        assert_eq!(campus.emergency, prior.emergency);
        let parking = campus.parking.as_ref().unwrap();
        let earlier_parking = prior.parking.as_ref().unwrap();
        assert_eq!(parking.bays, earlier_parking.bays);
        assert_eq!(parking.islands, earlier_parking.islands);
        assert!(parking.pavement().eq(earlier_parking.pavement()));
        assert_eq!(parking.walk_to_entrance, earlier_parking.walk_to_entrance);
        assert!(old.medical_exam_workgroups(campus.entrance).is_empty());

        let old_plan = prior.building();
        let plan = campus.building();
        let earlier_levels = old_plan.resolved_storeys.as_ref().unwrap();
        let levels = plan.resolved_storeys.as_ref().unwrap();
        assert_eq!(plan.room_tiles, old_plan.room_tiles);
        assert_eq!(plan.tiles, old_plan.tiles);
        assert_eq!(levels.stairs, earlier_levels.stairs);
        assert_eq!(plan.props, levels.floor(0).unwrap().props);
        for floor in &levels.floors {
            let earlier = earlier_levels.floor(floor.level).unwrap();
            assert_eq!(floor.cells, earlier.cells);
            assert_eq!(floor.edges, earlier.edges);
            for slot in &earlier.props {
                if slot.role != PropRole::Lamp || earlier.cell(slot.point) != Some(EXAM) {
                    assert!(floor.props.contains(slot), "seed {seed} moved {slot:?}");
                }
            }
        }

        let groups = world.medical_exam_workgroups(campus.entrance);
        assert!(groups.len() > 8);
        let transfer = world
            .medical_stretcher_transfer_at(campus.entrance)
            .unwrap();
        assert_eq!(
            Some(transfer),
            old.medical_stretcher_transfer_at(campus.entrance)
        );
        let kept: BTreeSet<_> = transfer
            .steps
            .iter()
            .flat_map(|s| {
                s.swept_cells()
                    .iter()
                    .chain(s.footprint_cells())
                    .chain(&s.operator_path)
                    .chain(s.controls.iter().flatten())
            })
            .copied()
            .collect();
        for &p in &kept {
            assert_eq!(old.tile(p), world.tile(p));
            assert_eq!(
                old.ground_detail_blocks_at(p),
                world.ground_detail_blocks_at(p)
            );
        }
        let arrival = groups
            .iter()
            .find(|g| g.room_door.level == 0 && g.room_door.point == transfer.room_door)
            .expect("the original transfer destination receives a clinical workgroup");
        assert_eq!(arrival.cot.unwrap().point, transfer.cot);
        let from = StoreyPosition {
            point: campus.entrance,
            level: 0,
        };
        let reached = levels.reachable_cells(from, |_| true);
        let prior_reached = earlier_levels.reachable_cells(from, |_| true);
        let mut fitted_at = BTreeSet::new();
        let mut rooms = BTreeSet::new();
        for group in groups {
            let floor = levels.floor(group.room.level).unwrap();
            assert!(rooms.insert(group.room));
            upper_groups += usize::from(group.room.level > 0);
            assert_eq!(floor.cell(group.room.point), Some(EXAM));
            assert_eq!(floor.cell(group.room_door.point), Some(FloorCellKind::Door));
            assert!(reached.contains(&group.room_door));
            assert_eq!(group.records.kind, MedicalExamFixtureKind::Records);
            let contacts: BTreeSet<_> = group.fixtures().map(|p| p.working).collect();
            assert_eq!(contacts.len(), group.fixtures().count());
            for fixture in group.fixtures() {
                assert!(fitted_at.insert(fixture.at));
                assert_eq!(floor.cell(fixture.at.point), Some(EXAM));
                assert_eq!(fixture.at.level, group.room.level);
                assert_eq!(
                    fixture.working.point,
                    step(fixture.at.point, fixture.facing, 1)
                );
                assert!(reached.contains(&fixture.working));
                assert_eq!(world.medical_exam_fixture_at(fixture.at), Some(fixture));
                assert!(floor.props.iter().any(|p| p.point == fixture.at.point
                    && p.role == fixture.role
                    && p.facing == fixture.facing));
                if group.room.level == 0 {
                    assert!(!kept.contains(&fixture.at.point));
                    assert!(!kept.contains(&fixture.working.point));
                    assert!(world.ground_detail_blocks_at(fixture.at.point));
                }
            }
            if let Some(prep) = group.prep {
                assert_eq!(prep.kind, MedicalExamFixtureKind::SterilePrep);
                assert_eq!(group.wash.kind, MedicalExamFixtureKind::Wash);
                assert_eq!(prep.facing, group.wash.facing);
                assert!(
                    [-1, 1]
                        .iter()
                        .any(|&n| prep.at.point
                            == step(group.wash.at.point, (prep.facing + 1) % 4, n))
                );
            } else {
                assert_eq!(group.wash.kind, MedicalExamFixtureKind::WashPrep);
            }
            for mount in group.wall_fixtures() {
                wall_headings.insert(mount.facing);
                assert_eq!(floor.cell(mount.wall.point), Some(FloorCellKind::Wall));
                assert_eq!(mount.inside.point, step(mount.wall.point, mount.facing, 1));
                assert!(matches!(
                    floor.cell(step(mount.wall.point, mount.facing, -1)),
                    Some(FloorCellKind::Room(_))
                ));
                if group.room.level == 0 {
                    assert!(!kept.contains(&mount.inside.point));
                }
            }
        }
        assert!(
            prior_reached
                .difference(&fitted_at)
                .all(|p| reached.contains(p))
        );
        let full = groups.iter().filter(|g| g.prep.is_some()).count();
        assert!(full > 0);
        println!(
            "seed {seed}, hospital {:?}, {} groups ({full} full), transfer room {arrival:?}",
            campus.entrance,
            groups.len()
        );
    }
    assert!(wall_headings.len() >= 2);
    assert!(upper_groups > 0);
}
