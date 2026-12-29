use super::*;
use crate::Sandbox;
use FacilityRole as Role;
use ItemKind::*;

const OVEN: Point = Point::new(12, 0);
const DEPOT: Point = Point::new(21_012, 20_000);

fn open(role: Role) -> Sandbox {
    let mut w = Sandbox::new(42);
    w.ensure_player_agent();
    w.seed_economy_baseline(10_000);
    w.register_economy_facility(OVEN, role, None);
    w
}

fn work(w: &mut Sandbox, role: Role, hours: f32) {
    w.pay_work_shift_wage(OVEN, 0, hours, role)
        .expect("paid shift");
}

#[test]
fn an_empty_site_needs_actual_inputs_and_real_hours_even_with_a_distant_supplier() {
    let mut w = open(Role::Bakery);
    assert_eq!(w.step_offsite_factories(1440), 0);
    w.register_economy_facility(DEPOT, Role::Warehouse, None);
    let stock = &mut w.economy_mut().spoilage;
    let remote = stock.site_qty(DEPOT, CornGrain);
    assert_eq!(stock.consume_from_site(OVEN, CornGrain, u16::MAX), 16);
    work(&mut w, Role::Bakery, 8.);
    assert_eq!(w.step_offsite_factories(60), 0);
    assert_eq!(w.economy().spoilage.site_qty(DEPOT, CornGrain), remote);
    assert_eq!(
        w.economy().production.factories[&OVEN].progress_milli_units,
        56_000
    );
    w.economy_mut()
        .spoilage
        .transfer_site_item(DEPOT, OVEN, CornGrain, 14, false);
    w.set_district_power(None, false);
    assert_eq!(w.step_offsite_factories(60), 0);
    w.set_district_power(None, true);
    w.set_district_water(None, false);
    assert_eq!(w.step_offsite_factories(60), 0);
    w.set_district_water(None, true);
    assert_eq!(w.step_offsite_factories(1), 56);
    assert_eq!(w.step_offsite_factories(1440), 0);
    let stock = &w.economy().spoilage;
    assert_eq!(stock.site_qty(OVEN, Bread), 56);
    assert_eq!(stock.site_qty(OVEN, PastryBox), 28);
    assert_eq!(stock.site_qty(OVEN, CornGrain), 0);
    assert_eq!(stock.site_qty(DEPOT, CornGrain), remote - 14);
    assert!(stock.check_item_conservation().is_ok());
}

#[test]
fn every_line_commutes_with_shift_splitting_and_a_mid_batch_save() {
    let roles = [
        Role::Farm,
        Role::Mill,
        Role::Bakery,
        Role::Dairy,
        Role::Factory,
        Role::TextileApparelWorks,
        Role::SoapPaperWorks,
    ];
    for role in roles {
        let line = role.production_line().expect("manufacturing role");
        let mut whole = open(role);
        work(&mut whole, role, 8.);
        let expected = whole.step_offsite_factories(1440);
        assert_eq!(expected, u64::from(role.default_base_units_per_day()));
        for (hours, binary) in [(2., false), (1., true)] {
            let mut w = open(role);
            let n = (8. / hours) as usize;
            let mut made = 0;
            for i in 0..n {
                work(&mut w, role, hours);
                made += w.step_offsite_factories(1440 / n as u64);
                if i == 0 {
                    w = if binary {
                        w.restore_matching_binary(&w.to_binary().expect("save in progress"))
                            .expect("reload line")
                    } else {
                        w.restore_matching_json(&w.to_json().expect("save in progress"))
                            .expect("reload line")
                    };
                }
            }
            let stock = &w.economy().spoilage;
            let factory = &w.economy().production.factories[&OVEN];
            assert_eq!(made, expected, "{role:?}, {n} shifts");
            assert_eq!(factory.output_item, line.product);
            assert_eq!(factory.total_produced, made);
            assert_eq!(factory.progress_milli_units, 0);
            assert_eq!(stock.site_stocks, whole.economy().spoilage.site_stocks);
            assert_eq!(
                stock.consumed_items,
                whole.economy().spoilage.consumed_items
            );
            assert_eq!(
                stock.produced_items,
                whole.economy().spoilage.produced_items
            );
            for input in line.inputs {
                assert_eq!(stock.consumed_items[&input.to_item_kind()], expected / 4);
            }
            assert_eq!(w.player_cents(), whole.player_cents());
            assert!(stock.check_item_conservation().is_ok());
        }
    }
}

#[test]
fn a_full_secondary_bin_holds_the_whole_batch_and_closed_sites_cannot_run() {
    let mut w = open(Role::SoapPaperWorks);
    let stock = &mut w.economy_mut().spoilage;
    stock.seed_site_item(OVEN, BlankPaper, u16::MAX - 1, false);
    work(&mut w, Role::SoapPaperWorks, 2.);
    assert_eq!(w.step_offsite_factories(60), 0);
    assert_eq!(w.economy().spoilage.site_qty(OVEN, CrudeSoyOil), 16);
    w.economy_mut()
        .spoilage
        .consume_from_site(OVEN, BlankPaper, 6);
    w.economy_mut()
        .venue_demand
        .venues
        .get_mut(&OVEN)
        .expect("soap works")
        .manual_closed = true;
    assert_eq!(w.step_offsite_factories(60), 0);
    w.economy_mut()
        .venue_demand
        .venues
        .get_mut(&OVEN)
        .expect("soap works")
        .manual_closed = false;
    assert_eq!(w.step_offsite_factories(60), 4);
    let stock = &w.economy().spoilage;
    assert_eq!(stock.site_qty(OVEN, BlankPaper), u16::MAX - 3);
    assert_eq!(stock.site_qty(OVEN, CrudeSoyOil), 15);
    assert_eq!(stock.site_qty(OVEN, Fiber), 15);
    assert_eq!(stock.site_qty(OVEN, Soap), 4);
    assert_eq!(stock.site_qty(OVEN, Detergent), 2);
    assert_eq!(
        w.economy().production.factories[&OVEN].progress_milli_units,
        7000
    );
    assert!(stock.check_item_conservation().is_ok());
}
