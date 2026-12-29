use super::*;
use crate::economy::accounts::AccountId;
use worldgen::regional::RegionalWorld;

fn scenario(seed: u64, version: u32) -> Sandbox {
    let mut w = if version == 215 {
        Sandbox::new_region(seed).expect("county")
    } else {
        let region = RegionalWorld::load_or_build_cached(seed, version).expect("town");
        let at = region.non_grid_start_point();
        Sandbox::from_region_at(region, at).expect("arrival")
    };
    w.set_clock_minute_of_day(10 * 60);
    w.populate_regional_living_world(96);
    w
}

#[test]
fn a_failed_connection_dispatches_one_paid_worker_and_keeps_the_street_out_of_payroll() {
    let mut paid = 0;
    for (seed, version) in [(42, 215), (573114, 400), (99173, 400)] {
        let mut w = scenario(seed, version);
        let plants: Vec<_> = w
            .household_ledger()
            .workplace_rosters
            .iter()
            .filter(|(s, r)| {
                !r.is_empty()
                    && w.economy.production.role_of(**s) == Some(FacilityRole::UtilityPlant)
            })
            .map(|(&p, _)| w.district_anchor_at(p))
            .collect();
        let mut pool = std::collections::BTreeMap::new();
        for h in w.households() {
            let district = w.district_anchor_at(h.building);
            if !plants.contains(&district) && w.district_anchor_at(district) == district {
                *pool.entry(district).or_insert(0) += h
                    .members
                    .iter()
                    .filter(|m| m.bracket == AgeBracket::Adult)
                    .count();
            }
        }
        let Some((district, n)) = pool.into_iter().max_by_key(|&(d, n)| (n, d)) else {
            continue;
        };
        assert!(n > 0);
        w.set_district_water(Some(district), false);
        w.set_district_power(Some(district), false);
        let alerts = w.active_utility_outage_districts();
        w.dispatch_relief(&alerts, 0);
        assert!(
            w.routines.dispatch.assignments.is_empty(),
            "manual shutdown"
        );
        w.set_district_outage_reason(Some(district), Some(Fault::StormDamage));
        let num = w.economy.labor_market.utility_repairs_total;
        let mut started = None;
        for minute in 0..360 {
            w.step_living_world(1);
            let mut calls = w
                .routines
                .dispatch
                .assignments
                .iter()
                .filter(|(_, c)| c.district == district);
            let Some((&id, &call)) = calls.next() else {
                continue;
            };
            assert!(calls.next().is_none());
            if let Some(shift) = w.agent_routine(id).and_then(|s| s.active_shift)
                && shift.callout == Some(call)
            {
                assert!(call.on_site(&w, id));
                assert_eq!(w.district_anchor_at(call.work), district);
                assert!(!w.is_indoor_or_building_tile(call.work));
                assert_eq!(w.economy.production.role_of(call.work), None);
                started = Some((id, shift, minute));
                break;
            }
        }
        let (id, shift, walk) = started.unwrap_or_else(|| {
            panic!(
                "{seed} v{version}, no worker arrived in {district:?}: {:?}",
                w.routines.dispatch
            )
        });
        let sid = w.economy_agent_id(id);
        let cents = shift.wage.expect("reserved").cents;
        let before = w.economy.accounts.balance(AccountId::for_agent(sid));
        let payment = AccountId::Payroll(sid);
        assert_eq!(w.economy.accounts.balance(payment), cents);
        let remain = w
            .agent_routine(id)
            .and_then(|s| s.active_atomic.as_ref())
            .expect("repair")
            .remaining_ticks;
        assert_eq!(remain, 59);
        let balance = w.economy.accounts.total_cents_issued;
        let mut aborted = w
            .restore_matching_json(&w.to_json().expect("save"))
            .expect("resume");
        aborted.set_district_water(Some(district), false);
        aborted.step_agent_routine_tick(id);
        assert_eq!(aborted.economy.accounts.balance(payment), 0);
        assert_eq!(
            aborted.economy.accounts.balance(AccountId::for_agent(sid)),
            before
        );
        assert!(!aborted.building_has_water(shift.site));
        let restored = w
            .restore_matching_binary(&w.to_binary().expect("binary"))
            .expect("restore");
        for mut run in [restored, w] {
            for _ in 1..remain {
                run.step_agent_routine_tick(id);
            }
            assert!(!run.building_has_water(shift.site));
            assert_eq!(run.economy.accounts.balance(payment), cents);
            run.step_agent_routine_tick(id);
            run.step_agent_routine_tick(id);
            assert!(run.building_has_power(shift.site) && run.building_has_water(shift.site));
            assert_eq!(
                run.economy.accounts.balance(AccountId::for_agent(sid)),
                before + cents
            );
            assert_eq!(run.economy.accounts.balance(payment), 0);
            assert_eq!(run.economy.production.role_of(shift.site), None);
            assert_eq!(run.economy.labor_market.utility_repairs_total, num + 1);
            assert_eq!(run.economy.accounts.sum_all_balances(), balance);
        }
        eprintln!(
            "{seed} v{version} {id:?} arrived after {} ticks, {cents} cents {shift:?}",
            walk + 1
        );
        paid += 1;
    }
    assert!(paid >= 2);
}
