use super::*;
use crate::{economy::accounts::AccountId, stock::ItemKind};

#[test]
fn a_repeat_or_a_larger_census_never_reopens_existing_accounts_or_stores() {
    for (version, seed) in [(300, 42), (400, 573114), (400, 731)] {
        let mut w = Sandbox::new_region_version(seed, version).expect("district");
        w.populate_regional_living_world(80);
        let first = w.total_saved_agent_count();
        assert!((80..85).contains(&first));
        let shop = *w.economy.grocery_sites.first().expect("grocery");
        let pantry = w.households.households[0].home.point;
        for site in [shop, pantry] {
            let count = w.economy.spoilage.site_qty(site, ItemKind::Bread);
            assert!(count > 0);
            assert_eq!(
                w.economy
                    .spoilage
                    .consume_from_site(site, ItemKind::Bread, count),
                count
            );
        }
        let initial = w.households.households.clone();
        let worker = initial
            .iter()
            .flat_map(|h| h.members.iter())
            .find(|m| m.workplace.is_some())
            .expect("active job");
        let wallet = AccountId::Agent(worker.stable_id);
        let before = w.economy.accounts.balance(wallet);
        let register = w.economy.accounts.balance(AccountId::Business(shop));
        let fixtures = w.ai_affordances().len();
        let seeded = w.economy.spoilage.initial_seeded.clone();
        let issued = w.economy.accounts.total_cents_issued;
        let directory = w.routines.venues.clone();
        assert!(directory.valid() && !directory.public_restrooms.is_empty());
        assert!(
            w.routines
                .facility_roles
                .iter()
                .all(|(&p, &r)| w.economy.production.role_of(p) == Some(r))
        );
        w.populate_regional_living_world(first);
        assert_eq!(seeded, w.economy.spoilage.initial_seeded);
        assert_eq!(issued, w.economy.accounts.total_cents_issued);
        assert_eq!(directory, w.routines.venues);
        assert_eq!(fixtures, w.ai_affordances().len());
        assert_eq!(initial, w.households.households);
        w.populate_regional_living_world(first + 67);
        assert!((first + 67..first + 72).contains(&w.total_saved_agent_count()));
        assert_eq!(initial, w.households.households[..initial.len()]);
        assert_eq!(w.economy.accounts.balance(wallet), before);
        assert_eq!(
            w.economy.accounts.balance(AccountId::Business(shop)),
            register
        );
        assert_eq!(w.economy.spoilage.site_qty(shop, ItemKind::Bread), 0);
        assert_eq!(w.economy.spoilage.site_qty(pantry, ItemKind::Bread), 0);
        assert_eq!(
            w.economy.accounts.sum_all_balances(),
            w.economy.accounts.total_cents_issued
        );
        assert!(w.economy.spoilage.check_item_conservation().is_ok());
        let mut pantries = FxHashSet::default();
        let mut sleepers = FxHashSet::default();
        for h in &w.households.households {
            assert!(pantries.insert(h.home.point));
            let floor = &w.routines.home_leases[&h.home];
            for i in 0..h.members.len() {
                let rest = floor.rest_for(i).expect("room for the whole family");
                assert!(floor.contains(rest) && sleepers.insert(rest));
            }
        }
        eprintln!(
            "v{version} seed {seed} {first} -> {} residents, {} occupied dwellings, {} sites",
            w.total_saved_agent_count(),
            pantries.len(),
            w.routines.facility_roles.len()
        );
    }
}

#[test]
fn both_saves_resume_destination_order_clocks_and_unloaded_households() {
    let mut w = Sandbox::new_region_version(42, 400).expect("town");
    w.populate_regional_living_world(96);
    w.step_living_world(66);
    let home = w.households.households[0].home;
    assert!(w.move_near_outdoor(Point::new(home.point.x + 900, home.point.y + 900), 120));
    let count = w.total_saved_agent_count();
    let agents = w.households.households.clone();
    let cash = w.economy.accounts.total_cents_issued;
    let json = w.to_json().expect("JSON");
    let mut packed = w
        .restore_matching_binary(&w.to_binary().expect("SLSAVE01"))
        .expect("binary");
    assert!(packed.lazy_chunk_count() > 0);
    assert!(packed.agents.len() < count);
    let mut text = w.restore_matching_json(&json).expect("JSON");
    for restored in [&mut packed, &mut text] {
        let loaded = restored.agents.len();
        restored.populate_regional_living_world(count);
        assert_eq!(restored.total_saved_agent_count(), count);
        assert_eq!(restored.agents.len(), loaded);
        assert_eq!(restored.routines.venues, w.routines.venues);
        assert_eq!(
            restored.economy.labor_market.last_pulse_tick,
            w.economy.labor_market.last_pulse_tick
        );
        assert_eq!(
            restored.routines.last_utility_fault_tick,
            w.routines.last_utility_fault_tick
        );
        assert_eq!(restored.households.households, agents);
        assert_eq!(restored.economy.accounts.total_cents_issued, cash);
    }
    packed.populate_regional_living_world(count + 16);
    let expanded = packed.total_saved_agent_count();
    assert!((count + 16..count + 21).contains(&expanded));
    packed
        .materialize_all_lazy_chunks()
        .expect("deferred residents");
    assert_eq!(packed.agents.len(), expanded);
    assert_eq!(agents, packed.households.households[..agents.len()]);
    assert!(
        agents
            .iter()
            .flat_map(|h| h.members.iter())
            .all(|m| packed.agents.is_alive(m.agent))
    );
}

#[test]
fn a_walk_in_and_a_district_opening_share_one_shipment_and_one_till() {
    for seed in [42, 573114, 99173] {
        let mut w = Sandbox::new_region_version(seed, 400).expect("town");
        let district = District::survey(&w, 64);
        let shop = district
            .interiors
            .iter()
            .find(|fx| district.groceries.contains(&fx.door) && w.move_near_outdoor(fx.approach, 0))
            .expect("ordinary street entrance");
        let door = shop.door;
        let mut baseline = Sandbox::new_region_version(seed, 400).expect("second survey");
        district.open_facilities(&mut baseline);
        let till = AccountId::Business(door);
        let opening = baseline.economy.accounts.balance(till);
        assert!(opening > 0);
        assert!(!w.economy.spoilage.site_stocks.contains_key(&door));
        assert_eq!(
            w.town_tenant(shop),
            Some(crate::economy::FacilityRole::Grocery)
        );
        assert_eq!(w.economy.accounts.balance(till), 0);
        for point in [door, shop.entry] {
            let p = w.player();
            assert!(w.step(point.x - p.x, point.y - p.y));
        }
        assert_eq!(w.economy.accounts.balance(till), opening);
        assert_eq!(
            w.economy.spoilage.site_stocks[&door],
            baseline.economy.spoilage.site_stocks[&door]
        );
        w.economy.ensure_player_account(25_000);
        let paid = w
            .purchase_retail_item_for_agent(door, 0, ItemKind::Milk, 2)
            .unwrap();
        let remaining = w.economy.spoilage.site_stocks[&door].clone();
        assert!(paid > 0);
        w.populate_regional_living_world(64);
        assert_eq!(w.economy.accounts.balance(till), opening + paid);
        assert_eq!(w.economy.spoilage.site_stocks[&door], remaining);
        assert_eq!(
            w.economy
                .grocery_sites
                .iter()
                .filter(|p| **p == door)
                .count(),
            1
        );
    }
}

#[test]
fn mismatched_legacy_controller_blocks_recover_the_same_slot_and_bag() {
    let mut world = Sandbox::new(42);
    let actor = world.ensure_player_agent();
    let old = world.player();
    world.agents.add_bag_item(actor, ItemKind::Milk, 3);
    let bag = world.agents.bag_of(actor).to_vec();
    assert!(!bag.is_empty());
    assert!(world.move_near_outdoor(Point::new(old.x + 1200, old.y), 50));
    let now = world.player();
    let k = world.agents.get_kinematic_mut(actor).unwrap();
    assert_eq!(Point::new(k.pos_x, k.pos_y), now);
    // A historical survey changed the observer without updating its actor.
    k.pos_x = old.x;
    k.pos_y = old.y;
    let packed = world.to_binary().unwrap();
    let json = world.to_json().unwrap();
    for mut w in [
        world.restore_matching_binary(&packed).unwrap(),
        world.restore_matching_json(&json).unwrap(),
    ] {
        assert!(w.agents.is_alive(actor));
        let k = w.agents.get_kinematic(actor).unwrap();
        assert_eq!(Point::new(k.pos_x, k.pos_y), now);
        assert_eq!(w.ensure_player_agent(), actor);
        assert_eq!(w.agents.bag_of(actor), bag);
        assert_eq!(w.total_saved_agent_count(), 1);
        w.materialize_all_lazy_chunks().unwrap();
        assert_eq!(w.agents.len(), 1);
    }
}

#[test]
fn further_households_fill_actual_vacancies_without_rehiring_incumbents() {
    for (version, seed) in [(300, 42), (300, 731), (400, 573114)] {
        let mut w = Sandbox::new_region_version(seed, version).unwrap();
        for population in [96, 160] {
            w.populate_regional_living_world(population);
            let mut jobs = 0;
            for (&site, roster) in &w.households.workplace_rosters {
                if roster.is_empty() {
                    continue;
                }
                let role = w
                    .economy
                    .production
                    .role_of(site)
                    .expect("registered employer");
                let target = usize::from(w.economy.venue_demand.staffing_target(site, role));
                assert!(
                    roster.len() <= target,
                    "{version}/{seed} {population} {site:?} {role:?}: {} employees vs {target}",
                    roster.len()
                );
                for (i, &id) in roster.iter().enumerate() {
                    assert!(!roster[..i].contains(&id));
                    let member = w.households.member_of_agent(id).unwrap();
                    assert_eq!(
                        (member.workplace, member.occupation_role),
                        (Some(site), Some(role))
                    );
                }
                jobs += roster.len();
            }
            assert!(jobs > 0);
            assert_eq!(
                jobs,
                w.households
                    .households
                    .iter()
                    .flat_map(|h| &h.members)
                    .filter(|m| m.workplace.is_some())
                    .count()
            );
        }
    }
}

#[test]
fn parallel_fitting_preserves_leases_jobs_and_the_order_of_service_ids() {
    let open = |workers| {
        let mut w = Sandbox::new_region_version(42, 400).expect("district");
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .stack_size(8 << 20)
            .build()
            .unwrap();
        let start = std::time::Instant::now();
        pool.install(|| w.populate_regional_living_world(160));
        eprintln!(
            "{workers} workers, {} agents in {:.2?}",
            w.agents.len(),
            start.elapsed()
        );
        let mut posts = Vec::new();
        for (&site, &role) in &w.economy.production.facility_roles {
            for ad in w.ai_affordances().affordances_in_building(site) {
                posts.push((ad.id, site, role, ad.kind, ad.at));
            }
        }
        posts.sort_by_key(|p| p.0);
        assert!(posts.len() >= 160);
        (
            w.households.households,
            posts,
            w.routines.venues.public_restrooms,
        )
    };
    let (single, a, a_sites) = open(1);
    let (parallel, b, b_sites) = open(4);
    assert!(!a_sites.is_empty());
    assert_eq!(a_sites, b_sites);
    assert_eq!(single.len(), parallel.len());
    for (one, many) in single.iter().zip(&parallel) {
        assert_eq!(one, many);
    }
    assert_eq!(a.len(), b.len());
    for (one, many) in a.iter().zip(&b) {
        assert_eq!(one, many);
    }
}

#[test]
fn a_town_workday_supplies_real_jobs_that_reach_a_machine_and_settle() {
    use std::collections::{BTreeMap, BTreeSet};
    use worldgen::regional::RegionalWorld;
    for seed in [42, 573114, 99173] {
        let region = RegionalWorld::load_or_build_cached(seed, 400).unwrap();
        let start = region.non_grid_start_point();
        let mut w = Sandbox::from_region_at(region, start).expect("town");
        w.set_clock_minute_of_day(7 * 60);
        w.populate_regional_living_world(96);
        let mut trades = BTreeSet::new();
        let mut workers = BTreeMap::new();
        for h in w.households() {
            for m in &h.members {
                if let Some(door) = m.workplace
                    && let Some(role) = w.economy.production.role_of(door)
                    && role.production_line().is_some()
                {
                    assert_eq!(m.bracket, crate::households::AgeBracket::Adult);
                    trades.insert(role);
                    workers.insert(m.agent.0, door);
                }
            }
        }
        assert!(trades.len() >= 3, "{seed} {trades:?}");
        let mut seen = BTreeMap::new();
        let mut made = None;
        for elapsed in 0..720 {
            if elapsed == 60 {
                for (&slot, &site) in &workers {
                    let id = crate::agents::AgentId(slot);
                    let hire = w.households.member_of_agent(id).unwrap();
                    assert_eq!(hire.workplace, Some(site));
                    assert!(
                        !w.agent_routine(id)
                            .unwrap()
                            .available_to_transfer(w.world_clock(), false)
                    );
                }
            }
            for (&slot, &site) in &workers {
                let worker = crate::agents::AgentId(slot);
                if let Some(session) = w.agent_work_session(worker)
                    && session.site == site
                {
                    assert_eq!(w.agent_position(worker), session.post);
                    assert!(session.wage_cents > 0);
                    seen.entry(slot)
                        .or_insert_with(|| w.agent_routine(worker).unwrap().work_shifts_completed);
                }
                if let Some(&before) = seen.get(&slot)
                    && w.agent_routine(worker).unwrap().work_shifts_completed > before
                    && w.economy.production.factories[&site].total_produced > 0
                {
                    made = Some((slot, site));
                    break;
                }
            }
            if made.is_some() && elapsed >= 60 {
                break;
            }
            w.advance_time(crate::WORLD_TICK);
        }
        assert!(made.is_some(), "{seed} {trades:?}, operators {seen:?}");
        assert!(w.economy.spoilage.check_item_conservation().is_ok());
        eprintln!(
            "{seed} {} jobs in {} trades, first paid production {made:?}",
            workers.len(),
            trades.len()
        );
    }
}

#[test]
fn the_first_review_survives_midnight_and_both_save_formats() {
    use crate::{clock::ShiftTemplate, economy::FacilityRole};
    let mut town = Sandbox::new(731);
    town.set_clock_minute_of_day(18 * 60);
    let id = town.ensure_player_agent();
    town.init_seeded_daily_chain(id, town.player(), Some(Point::new(12, 8)));
    let clock = town.world_clock();
    let state = town.routines.agents.get_mut(&id).unwrap();
    state.chain.as_mut().unwrap().shift = ShiftTemplate::Night;
    state.accept_post(id, Some(FacilityRole::Hotel), clock);
    let mut binary = town
        .restore_matching_binary(&town.to_binary().unwrap())
        .unwrap();
    let mut json = town
        .restore_matching_json(&town.to_json().unwrap())
        .unwrap();
    for w in [&mut town, &mut binary, &mut json] {
        let mut time = w.world_clock();
        let state = w.agent_routine(id).unwrap();
        assert!(!state.available_to_transfer(time, false));
        assert!(state.available_to_transfer(time, true));
        time.advance_ticks(13 * 60 - 1);
        assert!(!state.available_to_transfer(time, false));
        time.advance_ticks(1);
        assert!(state.available_to_transfer(time, false));
        time.advance_ticks(16 * 60);
        assert!(!state.available_to_transfer(time, false));
        // A last-minute hire must receive a full opportunity tomorrow.
        time.advance_ticks(7 * 60 + 15);
        let state = w.routines.agents.get_mut(&id).unwrap();
        state.accept_post(id, Some(FacilityRole::Hotel), time);
        time.advance_ticks(45);
        assert!(!state.available_to_transfer(time, false));
        time.advance_ticks(24 * 60);
        assert!(state.available_to_transfer(time, false));
    }
}

#[test]
fn vacancies_draw_from_the_whole_neighbourhood_in_any_survey_order() {
    use crate::{economy::FacilityRole, households::AgeBracket};
    let mut tested = 0;
    for (version, seed, target) in [(215, 42, 768), (300, 573114, 160), (400, 99173, 96)] {
        let mut w = Sandbox::new_region_version(seed, version).expect("district");
        w.ensure_player_agent();
        let mut district = District::survey(&w, target);
        district.move_in(&mut w, target);
        district.open_facilities(&mut w);
        let roster = |d: &District| {
            let mut hires = d
                .recruit(&w, 0)
                .into_iter()
                .map(|(id, job)| (id.0, job.site, job.role))
                .collect::<Vec<_>>();
            hires.sort_unstable();
            hires
        };
        let hires = roster(&district);
        assert!(!hires.is_empty());
        district.employers.reverse();
        assert_eq!(hires, roster(&district));
        // Advertise one shop on its own. The two closest eligible applicants
        // may belong to households at either end of the census.
        district.interests.clear();
        for shop in std::mem::take(&mut district.employers)
            .into_iter()
            .filter(|p| p.role == FacilityRole::Grocery)
        {
            let mut eligible = Vec::new();
            for h in w.households() {
                for (i, m) in h.members.iter().enumerate() {
                    let slot = h.slot_for_member(i);
                    let distance = slot.point.x.abs_diff(shop.site.x)
                        + slot.point.y.abs_diff(shop.site.y)
                        + u32::from(slot.level.unsigned_abs());
                    if m.bracket == AgeBracket::Adult && distance <= offers::WALK_LIMIT {
                        eligible.push((distance, m.stable_id, m.agent.0));
                    }
                }
            }
            eligible.sort_unstable();
            let count = usize::from(w.economy.venue_demand.staffing_target(shop.site, shop.role));
            district.employers = vec![shop];
            let mut expected: Vec<_> = eligible
                .iter()
                .take(count)
                .map(|x| (x.2, shop.site, shop.role))
                .collect();
            expected.sort_unstable();
            assert_eq!(roster(&district), expected);
            tested += usize::from(!expected.is_empty());
            if version == 215 {
                let hired: Vec<_> = hires.iter().filter(|v| v.1 == shop.site).collect();
                assert!(!hired.is_empty());
                assert!(
                    hired
                        .iter()
                        .all(|v| eligible.iter().any(|e| e.2 == v.0 && e.0 <= 80)),
                    "neighbours overlooked at {:?} {hired:?}",
                    shop.site
                );
            }
        }
    }
    assert!(tested >= 5);
}
