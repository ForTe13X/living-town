#[allow(unused_imports)]
use crate::common::home_carry;
#[allow(unused_imports)]
use crate::common::home_visit;
#[allow(unused_imports)]
use crate::common::indoor_walk;
#[allow(unused_imports)]
use crate::common::pottery_street;
#[allow(unused_imports)]
use crate::common::venue_walk;
use home_visit::{CURRENT, Family};
use sandbox_world::{Sandbox, WORLD_TICK};
use worldgen::regional::RegionalWorld;
#[test]
fn archived_house_keeps_its_v64_save_and_rejects_moveable_greenery() {
    let text = r#"{"schema_version":1,"generator_version":64,"seed":170219,"player":{"x":-115640,"y":289845},"opened_doors":[{"x":-115646,"y":289847},{"x":-115639,"y":289846}],"emptied_caches":[],"relay_active":false,"stock":{"recipe":"clinical_stores","meals":0}}"#;
    let mut w = Sandbox::from_json(text).unwrap();
    let before = w.to_json().unwrap();
    assert!(!before.contains("\"stock\""));
    let hash = before.bytes().fold(0xcbf29ce484222325u64, |h, v| {
        (h ^ u64::from(v)).wrapping_mul(0x100000001b3)
    });
    assert_eq!(hash, 0xc5e834c328e4cc12);
    assert!(w.houseplants_on_floor(0).is_empty());
    assert!(w.carried_plant().is_none());
    assert!(!w.lift_plant(worldgen::storeys::StoreyPosition {
        point: w.player(),
        level: 0
    }));
    assert_eq!(w.to_json().unwrap(), before);
}
#[test]
fn window_home_relocates_a_single_pot_and_preserves_real_stock_and_seat_custody() {
    let region = RegionalWorld::with_version(42, CURRENT).unwrap();
    let addresses = home_visit::find(&region, Family::Window, None);
    let v = home_visit::visit(region, &addresses[0], false).unwrap();
    assert!(v.report["plant_move"]["relocated"].is_object());
    assert_eq!(v.report["plant_move"]["same_stock"], true);
    assert_eq!(v.report["kitchen"]["full_save_restored"], true);
    assert_eq!(v.report["rest"]["cold_replay_ticks"], 24);
    let mut cold = Sandbox::from_json(&v.saves["plant-held"]).unwrap();
    let person = cold.carried_plant().unwrap();
    for _ in 0..24 {
        cold.advance_time(WORLD_TICK);
        assert_eq!(cold.carried_plant().unwrap().origin, person.origin);
        assert!(
            cold.houseplants_on_floor(0)
                .iter()
                .all(|p| p.origin != person.origin)
        );
    }
    let changed = Sandbox::from_json(&v.saves["plant-moved"]).unwrap();
    assert_eq!(
        changed
            .houseplants_on_floor(0)
            .iter()
            .filter(|p| p.origin == person.origin)
            .count(),
        1
    );
    assert!(changed.carried_plant().is_none());
    rejects_invalid_origins_and_placements(&changed, &v.saves["plant-moved"]);

    let world = changed.restore_json(&v.saves["plant-held"]).unwrap();
    let trip = home_carry::carry(world, false).unwrap();
    assert_ne!(
        trip.report["origin"]["building"],
        trip.report["destination"]["building"]
    );
    assert_eq!(trip.report["cold_destination_exact"], true);
    assert_eq!(trip.report["source_restored"], true);
}

fn rejects_invalid_origins_and_placements(world: &Sandbox, save: &str) {
    use serde_json::{Value, json};
    let original: Value = serde_json::from_str(save).unwrap();
    let rejected = |snapshot: &Value| {
        let parsed = world.restore_json(&snapshot.to_string());
        assert!(matches!(
            parsed,
            Err(sandbox_world::SaveError::InvalidPlant(_))
        ));
    };
    let edit = original["plant_moves"][0].clone();
    let mut duplicate = original.clone();
    duplicate["plant_moves"] = json!([edit, edit]);
    rejected(&duplicate);

    let mut same_square = original.clone();
    same_square["plant_moves"][0]["destination"] = edit["origin"].clone();
    rejected(&same_square);
    for role in ["origin", "destination"] {
        let mut impossible_storey = original.clone();
        impossible_storey["plant_moves"][0][role]["at"]["level"] = json!(99);
        rejected(&impossible_storey);
        let mut wrong_owner = original.clone();
        wrong_owner["plant_moves"][0][role]["building"] = json!({"x":0,"y":0});
        rejected(&wrong_owner);
    }
    let mut older_world = original.clone();
    older_world["generator_version"] = json!(CURRENT - 1);
    rejected(&older_world);
    assert_eq!(world.to_json().unwrap(), save);
}

#[test]
fn plant_travels_down_a_real_shared_stair_and_returns_to_the_occupied_upper_suite() {
    let region = RegionalWorld::with_version(170219, CURRENT).unwrap();
    let address = worldgen::Point::new(54665, -224304);
    let sites = home_visit::find(&region, Family::Upper(1), Some(address));
    let visit = home_visit::visit(region, &sites[0], false).unwrap();
    let held = Sandbox::from_json(&visit.saves["plant-held"]).unwrap();
    let trip = home_carry::carry(held, true).unwrap();
    assert_eq!(trip.report["origin"]["at"]["level"], 1);
    assert_eq!(trip.report["destination"]["at"]["level"], 0);
    assert_eq!(trip.report["returned_on_floor"], 1);
    assert_eq!(trip.report["cold_destination_exact"], true);
    assert_eq!(trip.report["source_restored"], true);
}
