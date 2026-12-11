use sandbox_world::{ActionResult, Sandbox, SaveError};
use worldgen::{
    Feature, Point,
    regional::{RegionalWorld, STUDIO_REGION_GENERATOR_VERSION},
    storeys::{FloorEdgeKind, StoreyPosition},
};

#[test]
fn a_saved_v27_apartment_door_survives_a_v28_ward_transfer() {
    use worldgen::regional::STUDIO_TRANSFER_REGION_GENERATOR_VERSION;

    let receiver = Point::new(43571, -205167);
    let current =
        RegionalWorld::with_version(101, STUDIO_TRANSFER_REGION_GENERATOR_VERSION).unwrap();
    let funded = current
        .studio_transfers_near(receiver)
        .iter()
        .find(|project| project.receiver.site.entrance == receiver)
        .unwrap();
    let donor = funded
        .donors
        .iter()
        .find(|d| d.door == Point::new(43605, -205044))
        .unwrap();
    let door = donor.door;
    let approach = donor.route[1];
    let outside = Point::new(
        door.x + (approach.x - door.x).signum(),
        door.y + (approach.y - door.y).signum(),
    );
    assert_eq!(current.building_id_at(door), None);
    assert_ne!(current.tile(door).feature, Some(Feature::Door));

    let old = RegionalWorld::with_version(101, STUDIO_REGION_GENERATOR_VERSION).unwrap();
    assert_eq!(old.building_id_at(door), Some(door));
    let mut visit = Sandbox::from_region_at(old, outside).unwrap();
    assert_eq!(visit.interact(door), ActionResult::DoorOpened);
    assert!(visit.step(door.x - outside.x, door.y - outside.y));
    let saved = visit.to_json().unwrap();
    let mut restored = Sandbox::from_json(&saved).unwrap();
    assert_eq!(restored.to_json().unwrap(), saved);
    assert!(restored.door_open_at(StoreyPosition {
        point: door,
        level: 0
    }));
    assert!(restored.step(outside.x - door.x, outside.y - door.y));
    assert_eq!(restored.interact(door), ActionResult::DoorClosed);

    let mut mismatched: serde_json::Value = serde_json::from_str(&saved).unwrap();
    mismatched["generator_version"] = STUDIO_TRANSFER_REGION_GENERATOR_VERSION.into();
    assert!(matches!(Sandbox::from_json(&mismatched.to_string()),
        Err(SaveError::WrongFeature { point, expected: Feature::Door }) if point == door));
}

#[test]
fn repeated_studio_thresholds_keep_independent_edits_and_both_furnished_sides() {
    let region = RegionalWorld::with_version(42, STUDIO_REGION_GENERATOR_VERSION).unwrap();
    let street_door = Point::new(51921, -212423);
    let site = region.studio_building_at(street_door).unwrap().site;
    let outside = Point::new(street_door.x - site.inward.x, street_door.y - site.inward.y);
    let plan = region
        .buildings_in_chunk(street_door.chunk())
        .into_iter()
        .find(|b| b.door == street_door)
        .unwrap();
    let stack = plan.resolved_storeys.as_ref().unwrap();
    let grade = stack.floor(0).unwrap();
    let upper = stack.floor(1).unwrap();
    let mut world = Sandbox::from_region_at(region, outside).unwrap();
    let ground_bed = grade
        .props
        .iter()
        .find(|p| p.role == worldgen::PropRole::Cot)
        .unwrap()
        .point;
    assert!(!world.is_walkable(ground_bed));
    assert!(world.is_walkable(street_door));
    assert!(!world.can_step_between(outside, street_door));
    assert_eq!(world.interact(street_door), ActionResult::DoorOpened);
    assert!(world.step(site.inward.x, site.inward.y));
    assert_eq!(world.active_building_plan().unwrap().id, street_door);
    assert!(!world.is_walkable(ground_bed));
    assert_eq!(world.interact(outside), ActionResult::DoorClosed);
    assert!(world.is_walkable(street_door));

    let unit = plan
        .dwellings
        .iter()
        .find(|u| u.entrance.level == 1)
        .unwrap()
        .entrance;
    let edge = upper
        .edges
        .iter()
        .find(|e| e.kind == FloorEdgeKind::Door { anchor: unit.point })
        .unwrap();
    let hall = if edge.a == unit.point { edge.b } else { edge.a };
    // Load the player on the landing side of a closed upper edge with no cached building.
    let mut start: serde_json::Value = serde_json::from_str(&world.to_json().unwrap()).unwrap();
    start["player"] = serde_json::json!(hall);
    start["player_level"] = serde_json::json!(1);
    let mut visit = Sandbox::from_json(&start.to_string()).unwrap();
    assert_eq!(visit.active_building_plan().unwrap().id, street_door);
    assert!(visit.is_walkable(hall) && visit.is_walkable(unit.point));
    assert_eq!(
        visit.interaction_feature_between(hall, unit.point),
        Some(Feature::Door)
    );
    assert!(!visit.can_step_between(hall, unit.point));
    assert_eq!(visit.interact(unit.point), ActionResult::DoorOpened);
    assert!(visit.step(unit.point.x - hall.x, unit.point.y - hall.y));
    let saved = visit.to_json().unwrap();
    let mut restored = Sandbox::from_json(&saved).unwrap();
    assert_eq!(restored.to_json().unwrap(), saved);
    assert!(restored.can_step_between(unit.point, hall));
    assert!(restored.door_open_at(unit));
    assert!(!restored.door_open_at(StoreyPosition {
        point: unit.point,
        level: 2
    }));
    assert_eq!(restored.interact(hall), ActionResult::DoorClosed);
    assert!(restored.is_walkable(hall));
    assert!(!restored.can_step_between(unit.point, hall));
    let mut bad: serde_json::Value = serde_json::from_str(&saved).unwrap();
    bad["opened_storey_doors"][0]["level"] = serde_json::json!(110);
    assert!(matches!(
        Sandbox::from_json(&bad.to_string()),
        Err(SaveError::InvalidStoreyDoor(_))
    ));
}
