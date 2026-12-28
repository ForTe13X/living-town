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
            let floor = &w.routines.home_floors[&h.home];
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
            restored.routines.last_labor_pulse_tick,
            w.routines.last_labor_pulse_tick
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
        (w.households.households, posts)
    };
    let (single, a) = open(1);
    let (parallel, b) = open(4);
    assert_eq!(single.len(), parallel.len());
    for (one, many) in single.iter().zip(&parallel) {
        assert_eq!(one, many);
    }
    assert_eq!(a.len(), b.len());
    for (one, many) in a.iter().zip(&b) {
        assert_eq!(one, many);
    }
}
