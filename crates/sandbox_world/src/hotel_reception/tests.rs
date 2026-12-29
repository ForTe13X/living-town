use super::*;

use crate::{
    PlayerFixtureActionKind as Action, agents::AgentKinematic, economy::AccountId, stock::ItemKind,
};
use std::sync::Arc;
use worldgen::{
    NonGridBuildingRole as Role,
    regional::{NonGridInteriorFixtures, town_interior::TownSuite},
};

fn walk(w: &mut Sandbox, to: Point) {
    let path = w
        .local_actor_path(w.active_protagonist_id(), to)
        .expect("open route");
    for p in path {
        let here = w.player();
        assert!(w.step(p.x - here.x, p.y - here.y), "{here:?} -> {p:?}");
    }
    assert_eq!(w.player(), to);
}

fn find_hotel(w: &mut Sandbox, twin: bool) -> (Arc<NonGridInteriorFixtures>, Point, TownSuite) {
    let source = w.shared_worldgen();
    let WorldSource::Region(r) = source.as_ref() else {
        unreachable!()
    };
    for b in r.non_grid_towns().iter().flat_map(|t| &t.buildings) {
        if b.role() != Role::HotelLodging {
            continue;
        }
        let fx = r.shared_town_interior(b.id).expect("fitted hotel");
        let Some(desk) = fx.hotel_desks().next() else {
            continue;
        };
        let Some(suite) = fx.guest_suites(1).next() else {
            continue;
        };
        if (suite.beds > 1) != twin || !w.move_near_outdoor(fx.approach, 0) {
            continue;
        }
        for p in [fx.door, fx.entry] {
            let here = w.player();
            assert!(w.step(p.x - here.x, p.y - here.y));
        }
        walk(w, desk);
        return (fx, desk, suite);
    }
    panic!("missing reception with a rentable room, twin={twin}")
}

fn go_to_room(w: &mut Sandbox, fx: &NonGridInteriorFixtures, suite: TownSuite) {
    for _ in 0..suite.level {
        walk(w, fx.stair_tile);
        assert!(w.use_stairs(true));
    }
    walk(w, suite.opening.outside);
    let p = w.player();
    assert!(w.step(suite.opening.inside.x - p.x, suite.opening.inside.y - p.y));
    walk(w, suite.bedside);
}

fn go_to_desk(w: &mut Sandbox, fx: &NonGridInteriorFixtures, desk: Point) {
    for _ in 0..w.player_level() {
        walk(w, fx.stair_tile);
        assert!(w.use_stairs(false));
    }
    walk(w, desk);
}

#[test]
fn reception_charges_one_stay_and_only_the_keyed_bed_allows_rest_even_after_reload() {
    for seed in [42, 573114, 99173] {
        let mut w = Sandbox::new_region_version(seed, 400).expect("v400");
        let player = w.ensure_player_agent();
        w.economy_mut().ensure_player_account(50_000);
        for twin in [true, false] {
            let (fx, desk, room) = find_hotel(&mut w, twin);
            let hotel = fx.door;
            let offer = w.player_usable_fixture_at(desk).expect("terminal");
            assert_eq!(offer.kind, Action::HotelReception);
            assert!(offer.cost_cents > 0, "{offer:?}");
            let buyer = w.player_cents();
            let till = AccountId::Business(hotel);
            let register = w.economy().accounts.balance(till);
            let linen = w.economy().spoilage.site_qty(hotel, ItemKind::BedLinens);
            w.set_district_power(None, false);
            assert!(!w.start_player_fixture_action(offer).accepted);
            w.set_district_power(None, true);
            // An unoccupied room may be viewed. No use of a bed or
            // completion of check-in is possible from the wrong side.
            go_to_room(&mut w, &fx, room);
            let at = w.agent_position(player);
            let bed = w.player_usable_fixture_at(at.point).expect("bedside");
            assert_eq!((bed.kind, bed.at), (Action::Bed, at));
            assert!(!w.start_player_fixture_action(offer).accepted);
            assert!(!w.start_player_fixture_action(bed).accepted);
            assert!(!w.rest_on_bed(room.bedside));
            go_to_desk(&mut w, &fx, desk);
            assert_eq!(w.player_cents(), buyer);
            let result = w.start_player_fixture_action(offer);
            assert!(result.accepted, "{}", result.summary);
            assert_eq!(result.cost_cents, offer.cost_cents);
            assert_eq!(w.booked_town_suite(hotel), Some(room));
            assert!(!w.start_player_fixture_action(offer).accepted);
            assert_eq!(w.player_cents(), buyer - offer.cost_cents);
            assert_eq!(
                w.economy().accounts.balance(till),
                register + offer.cost_cents
            );
            assert_eq!(
                w.economy().spoilage.site_qty(hotel, ItemKind::BedLinens),
                linen - room.beds as u16
            );
            assert!(w.hotel_key_opens(room.entrance(), room.opening.outside));
            assert!(!w.hotel_key_opens(room.entrance(), room.opening.inside));
            if let Some(next) = fx.guest_suites(room.level + 1).next() {
                assert!(!w.hotel_key_opens(next.entrance(), next.opening.outside));
            }
            go_to_room(&mut w, &fx, room);
            assert!(!w.start_player_fixture_action(bed).accepted, "stale denial");
            let permitted = w.player_usable_fixture_at(room.bedside).expect("bed");
            let mut needs = w.agents.needs_of(player);
            needs.fatigue = 88;
            w.agents.set_needs(player, needs);
            let rest = w.start_player_fixture_action(permitted);
            assert!(rest.accepted, "{}", rest.summary);
            assert_eq!(w.agents.needs_of(player).fatigue, 88);
            assert!(w.player_resting_on(at));
            assert!(!w.start_player_fixture_action(permitted).accepted);
            assert_eq!(w.agents.needs_of(player).fatigue, 88);
            w.advance_time(crate::WORLD_TICK * 4);
            let rested = w.agents.needs_of(player).fatigue;
            assert!((70..88).contains(&rested));
            let json = w.to_json().expect("JSON");
            let packed = w.to_binary().expect("binary");
            for mut loaded in [
                w.restore_matching_json(&json).expect("read JSON"),
                w.restore_matching_binary(&packed).expect("read binary"),
            ] {
                assert_eq!(loaded.booked_town_suite(hotel), Some(room));
                assert!(loaded.player_resting_on(at));
                assert_eq!(loaded.agents.needs_of(player).fatigue, rested);
                assert!(loaded.leave_bed());
                assert!(loaded.agent_fixture_use(player).is_none());
                assert_eq!(loaded.player(), room.bedside);
                assert!(loaded.player_bed_rest().is_none());
            }
            let mut bad: serde_json::Value = serde_json::from_str(&json).expect("snapshot");
            bad["hotel_stays"][0]["guest"] = serde_json::json!(u64::MAX);
            assert!(matches!(
                w.restore_matching_json(&bad.to_string()),
                Err(crate::SaveError::InvalidHotelStay(_))
            ));
            bad["hotel_stays"][0]["guest"] = serde_json::json!(w.protagonist_economy_id());
            bad["hotel_stays"][0]["suite"]["point"] = serde_json::json!(desk);
            assert!(w.restore_matching_json(&bad.to_string()).is_err());
            assert!(w.leave_bed());
            let visitor = w
                .agents
                .spawn(
                    AgentKinematic {
                        pos_x: room.opening.outside.x,
                        pos_y: room.opening.outside.y,
                        level: room.level,
                        ..Default::default()
                    },
                    Default::default(),
                )
                .expect("visitor");
            let blocked = |w: &Sandbox| {
                w.actor_step_cost(
                    visitor,
                    room.opening.outside,
                    room.opening.inside,
                    room.bedside,
                )
                .is_none()
            };
            assert!(blocked(&w));
            let enter = crate::actions::ActionVerb::MoveStep {
                dx: room.opening.inside.x - room.opening.outside.x,
                dy: room.opening.inside.y - room.opening.outside.y,
            };
            let before = w.agent_position(player);
            assert!(!w.execute_actor_action(visitor, enter).is_ok());
            assert_eq!(w.agent_position(visitor).point, room.opening.outside);
            assert_eq!(w.agent_position(player), before);
            assert!(w.local_actor_path(visitor, room.bedside).is_none());
            let b = w.active_non_grid_building().expect("hotel");
            let edges = fx
                .suite_thresholds(&b, room.entrance())
                .expect("thresholds");
            assert!(!edges.is_empty());
            for &(outside, inside) in &edges {
                assert!(w.guest_may_cross(Some(player), outside, inside, room.level));
                assert!(!w.guest_may_cross(Some(visitor), outside, inside, room.level));
                assert!(w.guest_may_cross(Some(visitor), inside, outside, room.level));
            }
            go_to_desk(&mut w, &fx, desk);
            let checkout = w.player_usable_fixture_at(desk).expect("checkout");
            assert_eq!(
                (checkout.label, checkout.cost_cents),
                ("Return room key", 0)
            );
            assert!(w.start_player_fixture_action(checkout).accepted);
            assert!(w.hotel_stay(hotel).is_none());
            assert!(!blocked(&w));
            assert!(w.hotel_register.entrances.is_empty());
            let at_desk = w.agent_position(player);
            assert_eq!(
                w.execute_actor_action(visitor, enter),
                crate::actions::ActionOutcome::Moved(room.opening.inside)
            );
            assert_eq!(w.agent_position(visitor).level, room.level);
            assert_eq!(w.agent_position(player), at_desk);
            assert_eq!(w.player_cents(), buyer - offer.cost_cents);
            eprintln!(
                "seed {seed} {} storeys, room {} x{} beds, {} cents",
                fx.storey_count, room.number, room.beds, offer.cost_cents
            );
        }
    }
}
