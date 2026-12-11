#[allow(unused_imports)]
use crate::common::gallery_visit;
#[allow(unused_imports)]
use crate::common::indoor_walk;
#[allow(unused_imports)]
use crate::common::venue_walk;
#[test]
fn player_and_linen_attendant_cross_registered_gallery_flights() {
    let mut v = gallery_visit::visit(42, None).unwrap();
    gallery_visit::service(&mut v).unwrap();
    gallery_visit::empty_grade_shelf(&v).unwrap();
}

/// The outer gallery chair and a visitor at the bedside together narrow this entrance.
#[test]
fn a_waiting_guest_keeps_the_gallery_passable_for_the_linen_shift() {
    let mut visit = gallery_visit::visit(170219, None).unwrap();
    gallery_visit::service(&mut visit).unwrap();

    // Let both guests settle before asking the visitor in the bathroom to cross
    // the sole guest-side threshold. A stationary guest used to occupy this tile.
    let mut w = sandbox_world::Sandbox::from_json(&visit.saves["private-bath"]).unwrap();
    let bedroom = sandbox_world::Sandbox::from_json(&visit.saves["guest-room"])
        .unwrap()
        .player();
    w.advance_time(sandbox_world::WORLD_TICK * 58);
    let floor = w.active_interior().unwrap().floor(1).unwrap();
    let route = indoor_walk::paths(&w, floor);
    assert!(route.contains_key(&bedroom));
    venue_walk::follow(&mut w, &indoor_walk::path_to(&route, bedroom));
    assert_eq!(w.player(), bedroom);
}
