use std::collections::{BTreeSet, VecDeque};
use worldgen::{
    BuildingPlan, Point, PropRole, RoomKind,
    regional::{
        COMMERCIAL_BLOCK_REGION_GENERATOR_VERSION, OPEN_WARD_REGION_GENERATOR_VERSION,
        RegionalWorld, SIDE_STREET_REGION_GENERATOR_VERSION, SiteKind, TractParcelKind,
    },
    storeys::{FloorCellKind, FloorPlan, RoomNodeKind},
};

fn adjacent(p: Point) -> [Point; 4] {
    [(0, -1), (1, 0), (0, 1), (-1, 0)].map(|(x, y)| Point::new(p.x + x, p.y + y))
}

fn reachable(
    floor: &FloorPlan,
    start: Point,
    allow: impl Fn(FloorCellKind) -> bool,
) -> BTreeSet<Point> {
    let obstacles: BTreeSet<_> = floor.props.iter().map(|s| s.point).collect();
    let mut reached = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        for next in adjacent(p) {
            if floor.cell(next).is_some_and(&allow)
                && !obstacles.contains(&next)
                && reached.insert(next)
            {
                queue.push_back(next);
            }
        }
    }
    reached
}

fn check_clinical_routes(b: &BuildingPlan, inpatient: bool, max_beds: usize) {
    let storeys = b.resolved_storeys.as_ref().unwrap();
    let ward_rooms = b.patient_rooms();
    assert_eq!(ward_rooms.is_empty(), !inpatient);
    assert!(b.dwellings.is_empty());
    assert_eq!(storeys.floors.len(), b.storeys as usize);
    assert_eq!(storeys.stairs.len(), storeys.floors.len() - 1);
    if inpatient {
        let loads: BTreeSet<_> = ward_rooms
            .iter()
            .map(|bay| {
                storeys
                    .floor(bay.entrance.level)
                    .unwrap()
                    .ward_beds(bay.cells[0])
                    .len()
            })
            .collect();
        assert_eq!(loads, (1..=max_beds).collect());
    }
    let topology = storeys.room_topology();
    assert_eq!(
        topology
            .nodes()
            .iter()
            .filter(|n| n.kind == RoomNodeKind::Room(RoomKind::Ward))
            .count(),
        ward_rooms.len()
    );
    let grade = storeys.floor(0).unwrap();
    let outside_doors: Vec<_> = grade
        .cells
        .iter()
        .filter(|c| {
            c.kind == FloorCellKind::Door
                && adjacent(c.point)
                    .into_iter()
                    .any(|p| grade.cell(p).is_none())
        })
        .collect();
    assert_eq!(outside_doors.len(), 2);
    let delivery = outside_doors
        .iter()
        .find(|c| c.point != b.door)
        .unwrap()
        .point;
    let delivery_zone = reachable(grade, delivery, |c| {
        matches!(
            c,
            FloorCellKind::Door | FloorCellKind::Room(RoomKind::Circulation | RoomKind::Storage)
        )
    });
    assert!(grade.props.iter().any(|slot| {
        slot.role == PropRole::Shelf
            && grade.cell(slot.point) == Some(FloorCellKind::Room(RoomKind::Storage))
            && adjacent(slot.point)
                .into_iter()
                .any(|p| delivery_zone.contains(&p))
    }));
    for floor in &storeys.floors {
        let start = if floor.level == 0 {
            b.door
        } else {
            let incoming = storeys
                .stairs
                .iter()
                .find(|s| s.upper.level == floor.level)
                .unwrap();
            assert!(
                incoming
                    .treads
                    .iter()
                    .all(|p| floor.cell(*p) == Some(FloorCellKind::Opening))
            );
            incoming.upper.point
        };
        let reached = reachable(floor, start, FloorCellKind::walkable);
        for stair in &storeys.stairs {
            for landing in [stair.lower, stair.upper]
                .into_iter()
                .filter(|s| s.level == floor.level)
            {
                assert!(
                    reached.contains(&landing.point),
                    "disconnected landing {landing:?}"
                );
            }
        }
        for slot in &floor.props {
            if slot.role == PropRole::BedFoot {
                assert!(!reached.contains(&slot.point));
                continue;
            }
            let facing = adjacent(slot.point)[slot.facing as usize];
            assert!(
                reached.contains(&facing),
                "unreachable {slot:?} in {:?}, floor {}",
                b.id,
                floor.level
            );
            assert_eq!(floor.cell(facing), floor.cell(slot.point));
            if slot.role == PropRole::Cot {
                let foot = floor
                    .clinical_bed_foot(slot.point)
                    .expect("missing second bed cell");
                assert_eq!(floor.cell(foot), floor.cell(slot.point));
                assert!(!reached.contains(&foot));
            }
        }
        for bay in ward_rooms
            .iter()
            .filter(|bay| bay.entrance.level == floor.level)
        {
            assert!(reached.contains(&bay.entrance.point));
            assert!(
                adjacent(bay.entrance.point)
                    .into_iter()
                    .any(|p| floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Circulation)))
            );
            let beds = floor.ward_beds(bay.cells[0]);
            assert!((1..=max_beds).contains(&beds.len()));
            if beds.len() == 2 {
                assert!(bay.cells.len() >= 35);
                assert_eq!(beds, floor.ward_beds(beds[1].point));
                let ends: Vec<_> = beds
                    .iter()
                    .map(|s| floor.clinical_bed_foot(s.point).unwrap())
                    .collect();
                assert_eq!(
                    (ends[0].x - beds[0].point.x, ends[0].y - beds[0].point.y),
                    (ends[1].x - beds[1].point.x, ends[1].y - beds[1].point.y)
                );
            }
        }
    }
}

#[test]
fn clinics_and_inpatient_departments_fit_and_connect_on_independent_parcels() {
    let mut plates = BTreeSet::new();
    let mut heights = BTreeSet::new();
    for seed in [42, 97, 1701, 8144] {
        let region =
            RegionalWorld::with_version(seed, COMMERCIAL_BLOCK_REGION_GENERATOR_VERSION).unwrap();
        assert_eq!(region.hospitals().count(), 1);
        assert!(region.clinics().count() >= 1);
        for (site, b) in region
            .hospitals()
            .map(|b| (SiteKind::Hospital, b))
            .chain(region.clinics().map(|b| (SiteKind::Clinic, b)))
        {
            let inpatient = site == SiteKind::Hospital;
            assert!(site.matches(seed, b));
            assert_ne!(
                SiteKind::Clinic.matches(seed, b),
                SiteKind::Hospital.matches(seed, b)
            );
            assert!(if inpatient {
                (4..=5).contains(&b.storeys)
            } else {
                (1..=2).contains(&b.storeys)
            });
            // These are the preexisting street-facing plots. No levels may leak into a neighbour.
            let parcel = region
                .settlement_tracts()
                .iter()
                .flat_map(|d| &d.parcels)
                .chain(region.urban_districts().iter().flat_map(|d| &d.parcels))
                .find(|p| p.id == b.id)
                .unwrap();
            assert_eq!(parcel.kind, TractParcelKind::Service);
            assert!(b.tiles.iter().all(|p| p.x >= parcel.min.x
                && p.x < parcel.max.x
                && p.y >= parcel.min.y
                && p.y < parcel.max.y));
            assert_eq!(region.building_id_at(b.door), Some(b.id));
            check_clinical_routes(b, inpatient, 2);
            plates.insert(b.tiles.len());
            heights.insert(b.storeys);
        }
    }
    assert!(plates.len() >= 3);
    assert!(heights.contains(&1) && heights.contains(&2));
}

#[test]
fn open_wards_have_one_hall_door_and_independent_access_to_opposing_beds() {
    let mut orientations = BTreeSet::new();
    for seed in [42, 97, 731, 13781, 21013, 41849] {
        let r = RegionalWorld::with_version(seed, OPEN_WARD_REGION_GENERATOR_VERSION).unwrap();
        let hospital = r.hospitals().next().unwrap();
        check_clinical_routes(hospital, true, 4);
        let storeys = hospital.resolved_storeys.as_ref().unwrap();
        for room in hospital.patient_rooms() {
            let floor = storeys.floor(room.entrance.level).unwrap();
            let beds = floor.ward_beds(room.cells[0]);
            if let [bed] = beds.as_slice() {
                let foot = floor.clinical_bed_foot(bed.point).unwrap();
                let patient = adjacent(bed.point)[bed.facing as usize];
                let visitor = Point::new(
                    foot.x + patient.x - bed.point.x,
                    foot.y + patient.y - bed.point.y,
                );
                let reach = reachable(floor, room.entrance.point, |cell| {
                    cell == FloorCellKind::Room(RoomKind::Ward)
                });
                assert!(
                    reach.contains(&patient) && reach.contains(&visitor),
                    "{seed} {bed:?}"
                );
            }
            if beds.len() < 3 {
                continue;
            }
            let doors: BTreeSet<_> = room
                .cells
                .iter()
                .flat_map(|&p| adjacent(p))
                .filter(|&p| floor.cell(p) == Some(FloorCellKind::Door))
                .collect();
            assert_eq!(doors, BTreeSet::from([room.entrance.point]));
            let circulation = reachable(floor, room.entrance.point, |cell| {
                cell == FloorCellKind::Room(RoomKind::Ward)
            });
            let mut work = BTreeSet::new();
            let mut occupied = BTreeSet::new();
            let mut heads = std::collections::BTreeMap::<_, Vec<Point>>::new();
            for bed in &beds {
                let head = bed.point;
                let foot = floor.clinical_bed_foot(head).unwrap();
                let axis = (foot.x - head.x, foot.y - head.y);
                heads.entry(axis).or_default().push(head);
                orientations.insert(axis);
                assert!(occupied.insert(head) && occupied.insert(foot));
                assert!(room.cells.contains(&head) && room.cells.contains(&foot));
                let stand = adjacent(head)[bed.facing as usize];
                let beside_foot = Point::new(stand.x + axis.0, stand.y + axis.1);
                assert!(work.insert(stand) && work.insert(beside_foot));
                assert!(circulation.contains(&stand) && circulation.contains(&beside_foot));
            }
            assert_eq!(heads.len(), 2);
            let &(dx, dy) = heads.keys().next().unwrap();
            assert!(heads.contains_key(&(-dx, -dy)));
            for (&axis, row) in &heads {
                if let [a, b] = row.as_slice() {
                    let difference = (b.x - a.x, b.y - a.y);
                    assert_eq!(axis.0 * difference.0 + axis.1 * difference.1, 0);
                    let pitch = difference.0.abs() + difference.1.abs();
                    assert_eq!(pitch, if beds.len() == 3 { 3 } else { 4 });
                } else {
                    assert_eq!(row.len(), 1);
                }
            }
        }
    }
    assert_eq!(orientations.len(), 4);
}

#[test]
fn version_46_keeps_the_two_storey_hospital_addresses() {
    let region = RegionalWorld::with_version(42, SIDE_STREET_REGION_GENERATOR_VERSION).unwrap();
    let addresses: BTreeSet<_> = region.hospitals().map(|b| (b.id, b.tiles.len())).collect();
    assert_eq!(
        addresses,
        BTreeSet::from([
            (Point::new(-73307, -295502), 378),
            (Point::new(116556, 287777), 378),
            (Point::new(-112995, -19297), 378),
            (Point::new(76509, -232337), 187),
            (Point::new(-108652, 296178), 187),
        ])
    );
    assert_eq!(region.clinics().count(), 0);
    assert!(
        region
            .hospitals()
            .all(|b| b.storeys == 2 && b.patient_rooms().len() == 2)
    );
}
