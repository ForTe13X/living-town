#[allow(unused_imports)]
use crate::common::bank_branch;
#[allow(unused_imports)]
use crate::common::indoor_walk;
#[allow(unused_imports)]
use crate::common::venue_walk;
use bank_branch::{pocket, stock, walk};
use sandbox_world::{
    Sandbox, WORLD_TICK,
    bank::{BankCustomer, BankPhase, slip_counter},
    stock::ItemKind,
};
use serde_json::{Value, json};
use worldgen::{
    Point,
    regional::{BankProgram, RegionalWorld, SiteKind},
};
fn stand(b: &worldgen::regional::BankBranch) -> Point {
    let s = slip_counter(b);
    venue_walk::adjacent(s.point)[s.facing as usize]
}
#[test]
fn paid_roll_stays_in_custody_while_visitor_leaves_and_a_second_customer_waits() {
    let v = bank_branch::visit(42, Some(BankProgram::OfficeBonsai), None).unwrap();
    assert_eq!(v.report["office_bookcase"]["fixture_before"], 8);
    assert_eq!(v.report["office_bookcase"]["pocket_borrowed"], 8);
    assert_eq!(v.report["office_bookcase"]["fixture_returned"], 8);
    assert_eq!(v.routes["npc-route"]["stops"].as_array().unwrap().len(), 4);
    let b = &v.branch;
    let forms = slip_counter(b);
    let mut w = v.world.restore_json(&v.saves["before-npc"]).unwrap();
    let f = w.active_interior().unwrap().floor(b.level).unwrap().clone();
    let pos = |point| worldgen::storeys::StoreyPosition {
        point,
        level: b.level,
    };
    walk(&mut w, &f, b.customer).unwrap();
    assert!(!w.request_bank_service());
    walk(&mut w, &f, stand(b)).unwrap();
    assert!(w.take_item(pos(forms.point), ItemKind::DepositSlip));
    assert!(!w.request_bank_service());
    walk(&mut w, &f, b.customer).unwrap();
    assert!(w.request_bank_service());
    assert!(!w.request_bank_service());
    w.advance_time(WORLD_TICK * 4);
    assert_eq!(w.bank_service().unwrap().phase, BankPhase::Ready);
    walk(&mut w, &f, stand(b)).unwrap();
    assert!(!w.collect_bank_service());
    let bytes = w.to_json().unwrap();
    let mut replay = Sandbox::from_json(&bytes).unwrap();
    assert_eq!(bytes, replay.to_json().unwrap());
    for _ in 0..40 {
        w.advance_time(WORLD_TICK);
        replay.advance_time(WORLD_TICK);
        assert_eq!(w.to_json().unwrap(), replay.to_json().unwrap());
        let state = w.bank_service().unwrap();
        assert_eq!(state.customer, Some(BankCustomer::Player));
        assert_eq!(state.phase, BankPhase::Ready);
        let clerk = w
            .inhabitants()
            .into_iter()
            .find(|p| p.id == state.teller)
            .unwrap();
        assert_eq!(clerk.at, state.staff);
        assert_eq!(clerk.carrying, Some(ItemKind::CoinRoll));
        assert!(
            w.inhabitants()
                .iter()
                .filter(|p| p.bank_counter.is_some())
                .all(|p| p.at != state.customer_side)
        );
    }
    walk(&mut w, &f, b.customer).unwrap();
    assert!(w.collect_bank_service());
    assert!(!w.collect_bank_service());
    assert_eq!(pocket(&w, ItemKind::CoinRoll), 1);
    fn active_ticket(snapshot: &mut Value) -> &mut Value {
        snapshot["life"]["sites"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|s| s.get("bank_customer").is_some())
            .unwrap()
    }
    let mut corrupt: Value = serde_json::from_str(&bytes).unwrap();
    let mut wrong_side = corrupt.clone();
    let teller = active_ticket(&mut wrong_side)["people"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| p["parcel"] == "coin_roll")
        .unwrap();
    teller["point"] = json!(b.customer);
    assert!(w.restore_json(&wrong_side.to_string()).is_err());
    active_ticket(&mut corrupt)["bank_customer"] = json!({"resident":1});
    assert!(w.restore_json(&corrupt.to_string()).is_err());
}
#[test]
fn empty_or_changed_drawer_never_charges_a_form_and_refill_enables_one_payment() {
    let v = bank_branch::visit(191, Some(BankProgram::TellerTerminal), None).unwrap();
    let mut w = v.world.restore_json(&v.saves["before-service"]).unwrap();
    let active = w.active_stock();
    assert!(
        v.branch
            .public_counter
            .iter()
            .all(|p| active.iter().all(|s| s.at.point != p.point))
    );
    assert!(
        v.branch
            .queue_rails
            .iter()
            .all(|p| active.iter().all(|s| s.at.point != p.point))
    );
    let group = v.branch.waiting_sofa.as_ref().unwrap();
    assert!(w.inhabitants().iter().any(|p| {
        p.carrying == Some(ItemKind::CoinRoll)
            && p.seated_at
                .is_some_and(|at| group.seats.contains(&at.point))
    }));
    let drawer = w.bank_service().unwrap().counter;
    while w.take_item(drawer, ItemKind::CoinRoll) {}
    assert_eq!(stock(&w, drawer.point, ItemKind::CoinRoll), 0);
    assert_eq!(pocket(&w, ItemKind::DepositSlip), 1);
    assert!(!w.request_bank_service());
    assert!(w.put_item(drawer, ItemKind::CoinRoll));
    assert!(w.request_bank_service());
    assert!(w.take_item(drawer, ItemKind::CoinRoll));
    w.advance_time(WORLD_TICK * 4);
    assert_eq!(w.bank_service().unwrap().phase, BankPhase::Idle);
    assert_eq!(pocket(&w, ItemKind::DepositSlip), 1);
    assert_eq!(stock(&w, drawer.point, ItemKind::DepositSlip), 1);
    assert!(w.put_item(drawer, ItemKind::CoinRoll));
    assert!(w.request_bank_service());
    let before = pocket(&w, ItemKind::CoinRoll);
    w.advance_time(WORLD_TICK * 4);
    assert_eq!(w.bank_service().unwrap().phase, BankPhase::Ready);
    assert_eq!(pocket(&w, ItemKind::DepositSlip), 0);
    assert_eq!(stock(&w, drawer.point, ItemKind::CoinRoll), 0);
    assert_eq!(stock(&w, drawer.point, ItemKind::DepositSlip), 2);
    assert!(w.collect_bank_service());
    assert!(!w.collect_bank_service());
    assert_eq!(pocket(&w, ItemKind::CoinRoll), before + 1);
    assert_eq!(w.bank_service().unwrap().completed, 2);
}
#[test]
fn archived_bank_retains_its_original_staff_inventory_and_save() {
    let r = RegionalWorld::with_version(42, 61).unwrap();
    assert_eq!(r.bank_branches().count(), 0);
    let start = r.spawn();
    let w = Sandbox::from_region_at(r, start).unwrap();
    let mut w = w.fresh_site_visit(SiteKind::Bank).unwrap();
    w.advance_time(WORLD_TICK * 17);
    assert!(w.bank_service().is_none() && !w.request_bank_service() && !w.collect_bank_service());
    assert!(w.inhabitants().iter().all(|p| p.bank_counter.is_none()));
    let bytes = w.to_json().unwrap();
    assert!(!bytes.contains("bank_customer"));
    let mut cold = w.restore_json(&bytes).unwrap();
    assert_eq!(cold.to_json().unwrap(), bytes);
    for _ in 0..24 {
        w.advance_time(WORLD_TICK);
        cold.advance_time(WORLD_TICK);
        assert_eq!(w.to_json().unwrap(), cold.to_json().unwrap())
    }
}
