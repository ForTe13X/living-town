use sandbox_world::{ActionResult, Sandbox, stock::ItemKind};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Instant,
};
use worldgen::{
    BuildingKind, Feature, PropRole, RoomKind, Terrain,
    regional::{
        FACILITY_REGION_GENERATOR_VERSION, NEIGHBORHOOD_PARK_REGION_GENERATOR_VERSION,
        RegionalWorld, SiteKind,
    },
    storeys::FloorCellKind,
};

#[allow(unused_imports)]
use crate::common::venue_walk;
use venue_walk::{adjacent, walk};

#[test]
fn hospital_sites_share_the_parcel_street_and_stream_all_fitted_floors() {
    let mut shapes = BTreeSet::new();
    for seed in [42, 97, 731] {
        let loading = Instant::now();
        let r = RegionalWorld::with_version(seed, FACILITY_REGION_GENERATOR_VERSION).unwrap();
        let loading = loading.elapsed();
        assert_eq!(r.version(), FACILITY_REGION_GENERATOR_VERSION);
        let begin = Instant::now();
        let entries: Vec<_> = r.hospitals().collect();
        eprintln!(
            "seed={seed} hospitals={} full_region_ms={:.2} indexed_query_us={:.2}",
            entries.len(),
            loading.as_secs_f64() * 1000.,
            begin.elapsed().as_secs_f64() * 1e6
        );
        assert!(entries.len() >= 2);
        for b in &entries {
            assert!(b.dwellings.is_empty());
            let rooms = b.patient_rooms();
            assert_eq!(rooms.len(), 2);
            assert!(
                rooms
                    .iter()
                    .all(|q| q.entrance.level == 1 && !q.cells.is_empty())
            );
            assert!(
                rooms[0]
                    .cells
                    .iter()
                    .all(|p| rooms[1].cells.binary_search(p).is_err())
            );
            let floors = b.resolved_storeys.as_ref().unwrap();
            shapes.insert((
                floors.floor(0).unwrap().canonical_cells(true),
                b.room_tiles
                    .iter()
                    .filter(|(_, r)| *r == RoomKind::Reception)
                    .count(),
            ));
            assert_eq!(floors.stairs.len(), 1);
            let mut furnished = Vec::new();
            for f in &floors.floors {
                assert!(f.cells.windows(2).all(|q| q[0].point < q[1].point));
                assert!(f.props.windows(2).all(|q| q[0].point < q[1].point));
                for prop in &f.props {
                    let Some(FloorCellKind::Room(room)) = f.cell(prop.point) else {
                        panic!("fixture outside room")
                    };
                    assert!(
                        adjacent(prop.point)
                            .into_iter()
                            .any(|q| f.cell(q) == Some(FloorCellKind::Room(room))
                                && !f.props.iter().any(|s| s.point == q))
                    );
                    furnished.push((room, prop.role));
                }
            }
            for (room, role) in [
                (RoomKind::Reception, PropRole::Counter),
                (RoomKind::Examination, PropRole::Cot),
                (RoomKind::Nursing, PropRole::Counter),
                (RoomKind::Ward, PropRole::Cot),
                (RoomKind::Storage, PropRole::Shelf),
            ] {
                assert!(furnished.contains(&(room, role)));
            }
        }
        let b = entries[0];
        let grade = b.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
        assert_eq!(r.building_id_at(b.door), Some(b.id));
        let chunks: BTreeMap<_, _> = b
            .tiles
            .iter()
            .map(|p| p.chunk())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|coord| {
                assert!(r.buildings_in_chunk(coord).iter().any(|p| p == b));
                (coord, r.chunk(coord))
            })
            .collect();
        for c in &grade.cells {
            let t = r.tile(c.point);
            assert_eq!(t, chunks[&c.point.chunk()].tile(c.point).unwrap());
            assert_eq!(t.terrain, Terrain::Floor);
            assert_eq!(
                t.feature,
                match c.kind {
                    FloorCellKind::Door => Some(Feature::Door),
                    FloorCellKind::Wall => Some(Feature::Wall),
                    _ => None,
                }
            );
        }
        assert!(
            adjacent(b.door)
                .into_iter()
                .any(|p| r.tile(p).terrain == Terrain::Pavement)
        );
    }
    assert!(shapes.len() > 1);
    let old = RegionalWorld::with_version(42, NEIGHBORHOOD_PARK_REGION_GENERATOR_VERSION).unwrap();
    assert_eq!(old.hospitals().count(), 0);
    // V42 converted existing civic lots in place. V49 also reserves new campus land.
    let now = RegionalWorld::with_version(42, FACILITY_REGION_GENERATOR_VERSION).unwrap();
    for hospital in now.hospitals() {
        let preserved = old
            .buildings_in_chunk(hospital.id.chunk())
            .into_iter()
            .find(|b| b.id == hospital.id)
            .unwrap();
        assert_eq!(preserved.kind, BuildingKind::Civic);
    }
}

#[test]
fn ordinary_walk_reaches_the_clinical_team_and_private_patient_with_a_cold_saved_medical_supply() {
    let r = RegionalWorld::new(97).unwrap();
    let b = r.hospitals().next().unwrap().clone();
    let street = adjacent(b.door)
        .into_iter()
        .find(|&p| r.tile(p).terrain == Terrain::Pavement)
        .unwrap();
    let mut world = Sandbox::from_region_at(r, street).unwrap();
    assert_eq!(world.clinical_step_surface(), None);
    assert_eq!(world.clinical_inside_fraction(), None);
    let visit = world.fresh_site_visit(SiteKind::Hospital).unwrap();
    assert_eq!(visit.active_building_kind(), Some(BuildingKind::Hospital));
    assert_eq!(visit.nearby_stock().unwrap().room, RoomKind::Reception);
    assert_eq!(world.interact(b.door), ActionResult::DoorOpened);
    assert!(world.step(b.door.x - street.x, b.door.y - street.y));
    let floors = b.resolved_storeys.as_ref().unwrap();
    let grade = floors.floor(0).unwrap();
    let bin = world
        .active_stock()
        .into_iter()
        .find(|c| {
            matches!(c.room, RoomKind::Nursing | RoomKind::Examination)
                && c.stacks
                    .iter()
                    .any(|s| matches!(s.item, ItemKind::Bandage | ItemKind::Antiseptic))
        })
        .unwrap();
    let stand = adjacent(bin.at.point)
        .into_iter()
        .find(|&p| grade.cell(p) == Some(FloorCellKind::Room(bin.room)) && world.is_walkable(p))
        .unwrap();
    walk(&mut world, grade, stand);
    let item = bin
        .stacks
        .iter()
        .find(|s| matches!(s.item, ItemKind::Bandage | ItemKind::Antiseptic))
        .unwrap()
        .item;
    assert!(world.take_item(bin.at, item));
    for _ in 0..80 {
        world.advance_inhabitants();
    }
    let staff = world.inhabitants();
    eprintln!(
        "grade staff jobs/deliveries: {:?}",
        staff
            .iter()
            .map(|p| (p.occupation, p.jobs, p.deliveries))
            .collect::<Vec<_>>()
    );
    assert!(
        staff
            .iter()
            .any(|p| p.occupation == "Medical supply aide" && p.deliveries > 0)
    );
    for title in [
        "Clinician",
        "Ward nurse",
        "Receptionist",
        "Medical supply aide",
    ] {
        assert!(
            staff.iter().any(|a| a.occupation == title && a.jobs > 0),
            "{staff:?}"
        );
    }
    let stair = floors.stairs[0];
    walk(&mut world, grade, stair.lower.point);
    assert!(world.use_stairs(true));
    let floor = floors.floor(1).unwrap();
    let rooms = b.patient_rooms();
    world.advance_inhabitants();
    let nurses = world.inhabitants();
    assert!(nurses.iter().any(|p| p.occupation == "Ward nurse"));
    // Patient rooms on different storeys can project onto the same floor tile.
    // Follow the public shift from the landing, including the first medical delivery.
    let aide = nurses
        .iter()
        .find(|p| p.clinical_counter.is_some())
        .unwrap()
        .id;
    let mut shift = world.restore_json(&world.to_json().unwrap()).unwrap();
    let mut delivered = false;
    for _ in 0..64 {
        for worker in shift.inhabitants() {
            assert!(
                rooms
                    .iter()
                    .filter(|r| r.entrance.level == worker.at.level)
                    .all(|r| r.cells.binary_search(&worker.at.point).is_err()),
                "{} entered a private ward at {:?} on tick {}",
                worker.name,
                worker.at,
                shift.inhabitant_tick()
            );
            delivered |= worker.id == aide && worker.deliveries > 0;
        }
        shift.advance_inhabitants();
    }
    assert!(delivered, "upper-floor medical supply trip never completed");
    let bay = rooms
        .iter()
        .find(|r| r.entrance.level == 1 && floor.ward_beds(r.cells[0]).len() == 1)
        .unwrap();
    walk(&mut world, floor, bay.entrance.point);
    let inside = adjacent(world.player())
        .into_iter()
        .find(|p| bay.cells.binary_search(p).is_ok() && world.is_walkable(*p))
        .unwrap();
    walk(&mut world, floor, inside);
    assert_eq!(world.occupied_patient_room(), Some(bay));
    assert!(world.occupied_dwelling().is_none());
    for _ in 0..22 {
        world.advance_inhabitants();
    }
    let patient = world.inhabitants();
    assert_eq!(patient.len(), 1);
    assert_eq!(patient[0].occupation, "Patient");
    assert_eq!(patient[0].at.level, bay.entrance.level);
    assert!(bay.cells.contains(&patient[0].at.point));
    let mut replay = Sandbox::from_json(&world.to_json().unwrap()).unwrap();
    assert_eq!(replay.inventory(), world.inventory());
    assert_eq!(replay.inhabitants(), patient);
    assert_eq!(replay.occupied_patient_room(), Some(bay));
    for _ in 0..12 {
        world.advance_inhabitants();
        replay.advance_inhabitants();
    }
    assert_eq!(world.inhabitants(), replay.inhabitants());
    assert_eq!(world.active_stock(), replay.active_stock());
    assert_eq!(world.player_level(), 1);
}

#[test]
fn an_outpatient_visit_starts_at_reception_and_keeps_its_class_on_reload() {
    let mut world = Sandbox::new_site_visit(42, SiteKind::Clinic).unwrap();
    let clinic = world.active_building_plan().unwrap().clone();
    assert!(clinic.is_outpatient_clinic());
    assert!(clinic.patient_rooms().is_empty());
    assert_eq!(world.clinical_step_surface(), None);
    assert_eq!(world.nearby_stock().unwrap().room, RoomKind::Reception);
    let cabinet = world
        .active_stock()
        .into_iter()
        .find(|c| c.room == RoomKind::Examination && !c.stacks.is_empty())
        .unwrap();
    let item = cabinet.stacks[0].item;
    assert!(matches!(
        item,
        ItemKind::Bandage | ItemKind::Antiseptic | ItemKind::Soap | ItemKind::Cloth
    ));
    let grade = clinic.resolved_storeys.as_ref().unwrap().floor(0).unwrap();
    for cot in grade.props.iter().filter(|s| s.role == PropRole::Cot) {
        let foot = grade.clinical_bed_foot(cot.point).unwrap();
        assert!(!world.is_walkable(cot.point));
        assert!(!world.is_walkable(foot));
    }
    let stand = adjacent(cabinet.at.point)
        .into_iter()
        .find(|&p| {
            grade.cell(p) == Some(FloorCellKind::Room(RoomKind::Examination))
                && world.is_walkable(p)
        })
        .unwrap();
    walk(&mut world, grade, stand);
    assert_eq!(world.clinical_step_surface(), Some("Ceramic"));
    assert!(world.take_item(cabinet.at, item));
    let replay = Sandbox::from_json(&world.to_json().unwrap()).unwrap();
    assert_eq!(replay.player(), world.player());
    assert_eq!(replay.player_level(), world.player_level());
    assert_eq!(replay.active_building_plan().unwrap().id, clinic.id);
    assert_eq!(replay.inventory(), world.inventory());
    assert_eq!(replay.active_stock(), world.active_stock());
}

#[test]
fn two_patients_share_one_ward_and_keep_their_beds_after_a_cold_load() {
    let mut world = Sandbox::new_site_visit(42, SiteKind::Hospital).unwrap();
    let hospital = world.active_building_plan().unwrap().clone();
    let storeys = hospital.resolved_storeys.as_ref().unwrap();
    let wards = hospital.patient_rooms();
    let bay = wards
        .iter()
        .find(|room| {
            storeys
                .floor(room.entrance.level)
                .unwrap()
                .ward_beds(room.cells[0])
                .len()
                == 2
        })
        .unwrap();
    let floor = storeys.floor(bay.entrance.level).unwrap();
    let beds = floor.ward_beds(bay.cells[0]);
    let anchors: BTreeSet<_> = beds.iter().map(|s| s.point).collect();
    let feet: BTreeSet<_> = anchors
        .iter()
        .map(|&p| floor.clinical_bed_foot(p).unwrap())
        .collect();
    for stair in storeys.stairs.iter().take(bay.entrance.level as usize) {
        walk(
            &mut world,
            storeys.floor(stair.lower.level).unwrap(),
            stair.lower.point,
        );
        assert!(world.use_stairs(true));
    }
    walk(&mut world, floor, bay.entrance.point);
    let inside = adjacent(bay.entrance.point)
        .into_iter()
        .find(|p| bay.cells.binary_search(p).is_ok() && world.is_walkable(*p))
        .unwrap();
    walk(&mut world, floor, inside);
    assert_eq!(world.occupied_patient_room(), Some(bay));
    assert_eq!(world.clinical_step_surface(), Some("Ceramic"));
    assert_eq!(world.clinical_inside_fraction(), Some(1.0));
    for &p in anchors.union(&feet) {
        assert!(!world.is_walkable(p));
    }
    let mut rested = BTreeSet::new();
    for _ in 0..96 {
        world.advance_inhabitants();
        let patients = world.inhabitants();
        assert_eq!(patients.len(), 2);
        let assigned: BTreeSet<_> = patients
            .iter()
            .map(|p| p.patient_bed.unwrap().point)
            .collect();
        assert_eq!(assigned, anchors);
        for patient in patients {
            assert_eq!(patient.occupation, "Patient");
            assert!(bay.cells.binary_search(&patient.at.point).is_ok());
            assert!(!anchors.contains(&patient.at.point) && !feet.contains(&patient.at.point));
            if patient.activity == sandbox_world::inhabitants::Activity::Resting {
                assert!(adjacent(patient.patient_bed.unwrap().point).contains(&patient.at.point));
                rested.insert(patient.id);
            }
        }
    }
    assert_eq!(rested.len(), 2);
    let mut replay = Sandbox::from_json(&world.to_json().unwrap()).unwrap();
    assert_eq!(
        replay.clinical_step_surface(),
        world.clinical_step_surface()
    );
    assert_eq!(
        replay.clinical_inside_fraction(),
        world.clinical_inside_fraction()
    );
    for _ in 0..20 {
        assert_eq!(world.inhabitants(), replay.inhabitants());
        world.advance_inhabitants();
        replay.advance_inhabitants();
    }
    walk(&mut world, floor, bay.entrance.point);
    let hall = adjacent(bay.entrance.point)
        .into_iter()
        .find(|&p| floor.cell(p) == Some(FloorCellKind::Room(RoomKind::Circulation)))
        .unwrap();
    assert_eq!(world.clinical_step_surface(), Some("Ceramic"));
    walk(&mut world, floor, hall);
    assert_eq!(world.clinical_step_surface(), Some("Ceramic"));
    assert!(world.occupied_patient_room().is_none());
    assert!(
        world
            .inhabitants()
            .iter()
            .all(|p| p.occupation != "Patient")
    );
}
