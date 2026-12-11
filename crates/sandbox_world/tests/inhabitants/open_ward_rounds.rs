#[allow(unused_imports)]
use crate::common::open_ward;
#[allow(unused_imports)]
use crate::common::venue_walk;
use sandbox_world::{ActionResult, Sandbox};
use worldgen::{
    Terrain,
    regional::{OPEN_WARD_REGION_GENERATOR_VERSION, RegionalWorld},
};

#[test]
fn archived_private_room_keeps_its_original_patient_duties() {
    let region = RegionalWorld::with_version(42, 47).unwrap();
    let hospital = region.hospitals().next().unwrap().clone();
    let street = venue_walk::adjacent(hospital.door)
        .into_iter()
        .find(|p| region.tile(*p).terrain == Terrain::Pavement)
        .unwrap();
    let mut world = Sandbox::from_region_at(region, street).unwrap();
    assert_eq!(world.interact(hospital.door), ActionResult::DoorOpened);
    assert!(world.step(hospital.door.x - street.x, hospital.door.y - street.y));
    let storeys = hospital.resolved_storeys.as_ref().unwrap();
    let ward = hospital
        .patient_rooms()
        .into_iter()
        .find(|ward| {
            storeys
                .floor(ward.entrance.level)
                .unwrap()
                .ward_beds(ward.cells[0])
                .len()
                == 1
        })
        .unwrap();
    while world.player_level() < ward.entrance.level {
        let stair = storeys
            .stairs
            .iter()
            .find(|s| s.lower.level == world.player_level())
            .unwrap();
        venue_walk::walk(
            &mut world,
            storeys.floor(stair.lower.level).unwrap(),
            stair.lower.point,
        );
        assert!(world.use_stairs(true));
    }
    venue_walk::walk(
        &mut world,
        storeys.floor(ward.entrance.level).unwrap(),
        ward.entrance.point,
    );
    world.advance_inhabitants();
    let patients = world.inhabitants();
    assert_eq!(patients.len(), 1);
    assert!(patients[0].patient_bed.is_none());
    let save = world.to_json().unwrap();
    let restored = Sandbox::from_json(&save).unwrap();
    assert_eq!(restored.inhabitants(), patients);
    assert_eq!(restored.to_json().unwrap(), save);
}

#[test]
fn a_delivery_from_regional_receiving_reaches_an_occupied_open_ward_and_survives_reload() {
    let region = RegionalWorld::with_version(
        21013,
        worldgen::regional::MEDICAL_CAMPUS_REGION_GENERATOR_VERSION,
    )
    .unwrap();
    let walk = open_ward::rounds(region, |_, _| {});
    let campus = &walk["campus"];
    let ward = &walk["wards"]["8"];
    assert_eq!(ward["occupied_bed_visits"].as_object().unwrap().len(), 8);
    assert_eq!(ward["cold_replay_ticks"], 80);
    assert_eq!(campus["collection"]["source"]["level"], 0);
    assert!(campus["delivery"]["destination"]["level"].as_i64().unwrap() > 0);
    assert_eq!(
        campus["delivery"]["after"].as_u64(),
        campus["delivery"]["before"].as_u64().map(|n| n + 1)
    );
    assert_eq!(
        campus["restored_top"]["level"],
        walk["stairs"].as_array().unwrap().len()
    );
}

#[test]
fn assigned_patients_reach_each_bed_in_single_triple_and_quad_wards_after_reload() {
    let region = RegionalWorld::with_version(13781, OPEN_WARD_REGION_GENERATOR_VERSION).unwrap();
    let report = open_ward::rounds(region, |_, _| {});
    for capacity in [1, 3, 4] {
        let ward = &report["wards"][capacity.to_string()];
        assert_eq!(ward["beds"].as_array().unwrap().len(), capacity);
        assert_eq!(ward["rested_ids"].as_array().unwrap().len(), capacity);
        assert_eq!(
            ward["occupied_bed_visits"].as_object().unwrap().len(),
            capacity
        );
        assert_eq!(ward["cold_replay_ticks"], 80);
    }
}
