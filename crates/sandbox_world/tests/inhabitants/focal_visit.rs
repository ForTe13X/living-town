#[allow(unused_imports)]
use crate::common::focal_visit;
#[allow(unused_imports)]
use crate::common::indoor_walk;
#[allow(unused_imports)]
use crate::common::venue_walk;

fn check_device_edits(world: &sandbox_world::Sandbox) -> Result<(), Box<dyn std::error::Error>> {
    use serde_json::{Value, json};
    let original = world.to_json()?;
    let snapshot: Value = serde_json::from_str(&original)?;
    let device = snapshot["televisions"][0].clone();
    assert!(device.is_object());
    let mut upstairs = device.clone();
    upstairs["at"]["level"] = json!(9);
    let mut excessive = device.clone();
    excessive["state"]["volume"] = json!(1.25);
    for edits in [
        json!([device, device]),
        json!([upstairs]),
        json!([excessive]),
    ] {
        let mut invalid = snapshot.clone();
        invalid["televisions"] = edits;
        assert!(matches!(
            world.restore_json(&invalid.to_string()),
            Err(sandbox_world::SaveError::InvalidTelevision(_))
        ));
    }
    assert_eq!(world.to_json()?, original);
    Ok(())
}

#[test]
fn a_household_can_operate_the_television_and_recover_the_coffee_table_stock() {
    let family = focal_visit::Family::parse("house").unwrap();
    let r = focal_visit::visit(170219, family, &mut |_, stage, world| {
        if stage == "volume" {
            check_device_edits(world)?;
        }
        Ok(())
    })
    .expect("walk from the road into the fitted lounge");
    assert_eq!(r["low_stand"], true);
    assert!(r["coffee"].is_object());
    assert_eq!(r["identical_ticks"], 24);
    assert_eq!(r["watching_station"], r["retuned"]["channel"]);
}
