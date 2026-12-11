#[allow(unused_imports)]
use crate::common::gallery_visit;
#[allow(unused_imports)]
use crate::common::indoor_walk;
#[allow(unused_imports)]
use crate::common::twin_room_visit;
#[allow(unused_imports)]
use crate::common::venue_walk;

use worldgen::furnishing::lodging::GuestTwinFit;

#[test]
fn twin_roommates_use_individual_mattresses_and_receive_individual_linen() {
    let mut visit = twin_room_visit::visit(42, GuestTwinFit::SharedDrawers, None).unwrap();
    twin_room_visit::service(&mut visit).unwrap();
    let mut player = sandbox_world::Sandbox::from_json(&visit.saves["first-landing"]).unwrap();
    let plan = player.active_building_plan().unwrap().clone();
    let room: worldgen::storeys::StoreyPosition =
        serde_json::from_value(visit.report["room"].clone()).unwrap();
    let suite = worldgen::furnishing::lodging::guest_rooms(&plan, 1)
        .iter()
        .find(|r| r.entrance == room.point)
        .unwrap();
    let first = worldgen::storeys::StoreyPosition {
        point: suite.beds[0].head,
        level: 1,
    };
    let second = worldgen::storeys::StoreyPosition {
        point: suite.beds[1].head,
        level: 1,
    };
    gallery_visit::reach(
        &mut player,
        plan.resolved_storeys.as_ref().unwrap().floor(1).unwrap(),
        suite.beds[0].approach,
    )
    .unwrap();
    assert!(player.rest_on_bed(first.point));
    let mut cold = sandbox_world::Sandbox::from_json(&player.to_json().unwrap()).unwrap();
    let mut second_slept = false;
    for _ in 0..48 {
        player.advance_time(sandbox_world::WORLD_TICK);
        cold.advance_time(sandbox_world::WORLD_TICK);
        assert_eq!(player.to_json().unwrap(), cold.to_json().unwrap());
        assert!(player.player_resting_on(first));
        assert!(!player.lodging_bed_used(&plan, 1, first.point));
        let occupants = player.inhabitants();
        assert!(
            occupants
                .iter()
                .all(|p| p.resting_at != Some(first) && p.linen_bed != Some(first))
        );
        second_slept |= occupants.iter().any(|p| p.resting_at == Some(second));
    }
    assert!(second_slept && player.leave_bed());
}

#[test]
fn writing_room_has_a_reachable_shared_desk_and_separate_stocked_drawers() {
    let mut visit = twin_room_visit::visit(170219, GuestTwinFit::SharedWritingTable, None).unwrap();
    twin_room_visit::service(&mut visit).unwrap();
}
