#[allow(unused_imports)]
use crate::common::indoor_walk;
#[allow(unused_imports)]
use crate::common::lodging_service;
#[allow(unused_imports)]
use crate::common::venue_walk;
#[test]
fn motel_service_continues_while_the_player_observes_from_the_outdoor_court() {
    let check = lodging_service::visit(42, "motel").expect("visit by motel sidewalk");
    lodging_service::check_court(&check).expect("courtyard wall-clock simulation");
}

#[test]
fn a_hotel_linen_parcel_and_occupied_bed_resume_on_the_same_route() {
    let check = lodging_service::visit(42, "hall").expect("physical room service");
    assert!(check.report["identical_replay_ticks"].as_u64().unwrap() >= 24);
    assert_eq!(check.snapshots.len(), 6);
    lodging_service::check_privacy(&check).expect("lock, cold-load, release and deliver");
    lodging_service::check_empty_shelf(&check).expect("empty linen shelf remains exhausted");
    lodging_service::check_storey_change(&check).expect("same shift above the player");
    let parcel = &check.snapshots["carried"];
    let valid = sandbox_world::Sandbox::from_json(parcel).unwrap();
    let building = valid.active_building_plan().unwrap();
    let level = valid.player_level();
    let bins = valid.stock_on_floor(level);
    let mut checked = [0; 2];
    for fitting in worldgen::furnishing::lodging::guest_rooms(building, level)
        .iter()
        .flat_map(|room| &room.bath)
    {
        let bin = bins.iter().find(|b| b.at.point == fitting.slot.point);
        if fitting.kind == worldgen::furnishing::lodging::GuestBathKind::Sink {
            use sandbox_world::stock::ItemKind;
            let items = bin
                .unwrap()
                .stacks
                .iter()
                .map(|s| (s.item, s.quantity))
                .collect::<Vec<_>>();
            assert_eq!(items, [(ItemKind::Soap, 1), (ItemKind::Cloth, 1)]);
            checked[0] += 1;
        } else {
            assert!(bin.is_none());
            checked[1] += 1;
        }
    }
    assert!(checked.iter().all(|&n| n > 0));
    let mut visitor = valid.restore_json(&check.snapshots["arrival"]).unwrap();
    let floor = building
        .resolved_storeys
        .as_ref()
        .unwrap()
        .floor(level)
        .unwrap();
    let routes = indoor_walk::paths(&visitor, floor);
    let (sink, stand) = worldgen::furnishing::lodging::guest_rooms(building, level)
        .iter()
        .flat_map(|r| &r.bath)
        .filter(|f| f.kind == worldgen::furnishing::lodging::GuestBathKind::Sink)
        .find_map(|f| {
            venue_walk::adjacent(f.slot.point)
                .into_iter()
                .find(|s| routes.contains_key(s) && floor.edge_between(*s, f.slot.point).is_none())
                .map(|stand| {
                    (
                        worldgen::storeys::StoreyPosition {
                            point: f.slot.point,
                            level,
                        },
                        stand,
                    )
                })
        })
        .unwrap();
    venue_walk::follow(&mut visitor, &indoor_walk::path_to(&routes, stand));
    let soap = sandbox_world::stock::ItemKind::Soap;
    assert!(visitor.take_item(sink, soap));
    assert!(!visitor.take_item(sink, soap));
    let save = visitor.to_json().unwrap();
    let mut reopened = sandbox_world::Sandbox::from_json(&save).unwrap();
    assert_eq!(save, reopened.to_json().unwrap());
    assert!(reopened.put_item(sink, soap));
    let mut invalid: serde_json::Value = serde_json::from_str(parcel).unwrap();
    let site = invalid["life"]["sites"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|s| {
            s["people"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p.get("linen_for").is_some())
        })
        .unwrap();
    let carrier = site["people"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| p.get("linen_for").is_some())
        .unwrap();
    carrier["linen_for"] = serde_json::json!({"x":0,"y":0});
    assert!(valid.restore_json(&invalid.to_string()).is_err());
    let mut invalid: serde_json::Value = serde_json::from_str(parcel).unwrap();
    let site = invalid["life"]["sites"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|s| s.get("used_beds").is_some())
        .unwrap();
    site["used_beds"] = serde_json::json!([{"x":0,"y":0}]);
    assert!(valid.restore_json(&invalid.to_string()).is_err());
}
