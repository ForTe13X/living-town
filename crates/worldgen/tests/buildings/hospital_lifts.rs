use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};

use worldgen::{
    Feature, Point, RoomKind, Terrain,
    regional::{HOSPITAL_LIFT_REGION_GENERATOR_VERSION as VERSION, HospitalLift, RegionalWorld},
    storeys::{
        BuildingStoreys, FloorCellKind as Cell, FloorEdgeKind as Edge, FloorPlan, StoreyPosition,
    },
};

fn step(p: Point, facing: u8) -> Point {
    let (dx, dy) = [(0, -1), (1, 0), (0, 1), (-1, 0)][usize::from(facing)];
    Point::new(p.x + dx, p.y + dy)
}

fn paths(floor: &FloorPlan, start: Point) -> BTreeMap<Point, u32> {
    let solids: BTreeSet<_> = floor.props.iter().map(|p| p.point).collect();
    assert!(floor.cell(start).is_some_and(Cell::walkable) && !solids.contains(&start));
    let mut pending = VecDeque::from([start]);
    let mut seen = BTreeMap::from([(start, 0)]);
    while let Some(p) = pending.pop_front() {
        let distance = seen[&p];
        for q in (0..4).map(|side| step(p, side)) {
            if floor.cell(q).is_some_and(Cell::walkable)
                && !solids.contains(&q)
                && floor
                    .edge_between(p, q)
                    .is_none_or(|edge| matches!(edge.kind, Edge::Door { .. }))
                && let Entry::Vacant(next) = seen.entry(q)
            {
                next.insert(distance + 1);
                pending.push_back(q);
            }
        }
    }
    seen
}

fn verify_stack(old: &BuildingStoreys, new: &BuildingStoreys, lift: &HospitalLift) {
    let shaft: BTreeSet<_> = lift.shaft.into_iter().collect();
    assert_eq!(shaft.len(), 6);
    assert_eq!(lift.shaft[..2], lift.mouth);
    for (depth, row) in lift.shaft.chunks_exact(2).enumerate() {
        assert_eq!(
            row,
            &lift
                .mouth
                .map(|p| (0..depth).fold(p, |at, _| step(at, (lift.facing + 2) % 4)))
        );
    }
    assert_eq!(old.stairs, new.stairs);
    assert_eq!(old.floors.len(), new.floors.len());
    assert_eq!(lift.landings.len(), new.floors.len());
    let before = old.reachable_cells(
        StoreyPosition {
            point: lift.hospital,
            level: 0,
        },
        |_| true,
    );
    let after = new.reachable_cells(
        StoreyPosition {
            point: lift.hospital,
            level: 0,
        },
        |_| true,
    );
    assert_eq!(
        after,
        before
            .into_iter()
            .filter(|at| !shaft.contains(&at.point))
            .collect()
    );
    for (before, after) in old.floors.iter().zip(&new.floors) {
        let z = after.level;
        let portal = lift.landing(z).unwrap();
        assert!(lift.mouth.contains(&portal.door));
        assert_eq!(step(portal.door, lift.facing), portal.landing);
        assert_eq!(step(portal.cab, lift.facing), portal.door);
        assert_eq!(before.level, z);
        assert_eq!(before.props, after.props);
        assert_eq!(before.edges, after.edges);
        assert_eq!(before.cells.len(), after.cells.len());
        for (original, current) in before.cells.iter().zip(&after.cells) {
            assert_eq!(original.point, current.point);
            if shaft.contains(&current.point) {
                assert_eq!(original.kind, Cell::Room(RoomKind::Circulation));
                assert_eq!(current.kind, Cell::Opening);
                assert!(!current.kind.walkable());
            } else {
                assert_eq!(original.kind, current.kind);
            }
        }
        let root = if z == 0 {
            lift.hospital
        } else {
            old.stairs
                .iter()
                .find(|s| s.upper.level == z)
                .unwrap()
                .upper
                .point
        };
        let previous_paths = paths(before, root);
        let current_paths = paths(after, root);
        assert_eq!(
            current_paths.keys().copied().collect::<BTreeSet<_>>(),
            previous_paths
                .keys()
                .filter(|p| !shaft.contains(p))
                .copied()
                .collect()
        );
        for point in before.props.iter().map(|p| step(p.point, p.facing)).chain(
            before
                .cells
                .iter()
                .filter(|cell| cell.kind == Cell::Door)
                .map(|cell| cell.point),
        ) {
            assert_eq!(previous_paths.get(&point), current_paths.get(&point));
        }
        for point in lift.mouth.map(|p| step(p, lift.facing)) {
            assert_eq!(after.cell(point), Some(Cell::Room(RoomKind::Circulation)));
            assert!(current_paths.contains_key(&point));
        }
        assert!(current_paths.contains_key(&portal.landing));
        assert!(!current_paths.contains_key(&portal.door));
        assert!(!current_paths.contains_key(&portal.cab));
    }
}

#[test]
fn campus_lifts_reserve_the_complete_stack_without_cutting_stairs_and_patient_routes() {
    let mut directions = BTreeSet::new();
    for (seed, hospital) in [
        (42, Point::new(55635, -192124)),
        (13781, Point::new(38188, -220443)),
    ] {
        let old = RegionalWorld::with_version(seed, VERSION - 1).unwrap();
        let new = RegionalWorld::with_version(seed, VERSION).unwrap();
        assert!(old.hospital_lift(hospital).is_none());
        assert_eq!(old.hospital_lifts().count(), 0);
        let lift = new
            .hospital_lift(hospital)
            .expect("ordinary campus fits a full lift stack");
        directions.insert(lift.facing);
        let old_hospital = old
            .medical_campuses()
            .iter()
            .find(|x| x.entrance == hospital)
            .unwrap();
        let new_hospital = new
            .medical_campuses()
            .iter()
            .find(|x| x.entrance == hospital)
            .unwrap();
        assert!(old_hospital.lift().is_none());
        assert_eq!(new_hospital.lift(), Some(lift));
        let old_building = old_hospital.building();
        let new_building = new_hospital.building();
        assert_eq!(old_building.tiles, new_building.tiles);
        assert_eq!(old_building.props, new_building.props);
        assert_eq!(old_building.patient_rooms(), new_building.patient_rooms());
        assert_eq!(
            old.clinical_alcoves(hospital),
            new.clinical_alcoves(hospital)
        );
        assert_eq!(
            old.ward_observations(hospital),
            new.ward_observations(hospital)
        );
        assert_eq!(
            old.medical_exam_workgroups(hospital),
            new.medical_exam_workgroups(hospital)
        );
        let old_stack = old_building.resolved_storeys.as_deref().unwrap();
        let new_stack = new_building.resolved_storeys.as_deref().unwrap();
        verify_stack(old_stack, new_stack, lift);
        for p in lift.shaft {
            assert_eq!(new.building_id_at(p), Some(hospital));
            assert_eq!(new.hospital_lift_at(p), Some(lift));
            assert_eq!(new.tile(p).terrain, Terrain::Floor);
            assert_eq!(new.tile(p).feature, Some(Feature::Wall));
            assert!(old.tile(p).walkable());
            assert!(!new.tile(p).walkable() && new.ground_detail_blocks_at(p));
        }
        for floor in &new_stack.floors {
            for prop in &floor.props {
                let at = StoreyPosition {
                    point: prop.point,
                    level: floor.level,
                };
                assert_eq!(old.clinical_reserve(at), new.clinical_reserve(at));
            }
        }
    }
    assert_eq!(directions.len(), 2);
}
