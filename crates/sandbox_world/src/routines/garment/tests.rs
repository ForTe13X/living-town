use super::*;
use crate::routines::test_visit::{select, tick, walk};
use PlayerFixtureActionKind::{LaundryWash, Vanity};
use worldgen::regional::RegionalWorld;

fn soiled(w: &mut Sandbox, id: AgentId) {
    let mut clothes = w.agents.apparel_of(id);
    clothes.soil_01 = 0.91;
    w.agents.set_apparel(id, clothes);
}

#[test]
fn dirt_drives_the_decision_and_residents_have_distinct_tolerances() {
    let mut wear = ApparelWearState::default();
    let count = |wear| {
        (1..=128)
            .filter(|&n| due(wear, Traits::from_stable_id(n)))
            .count()
    };
    wear.soil_01 = 0.64;
    assert_eq!(count(wear), 0);
    wear.soil_01 = 0.75;
    assert!((30..100).contains(&count(wear)));
    wear.soil_01 = 0.86;
    assert_eq!(count(wear), 128);
}

#[test]
fn changing_the_operation_keeps_the_same_basin_and_claim_across_storeys() {
    let (mut ground, mut upper, mut town, mut shared) = (false, false, false, false);
    for (version, seed) in [(300, 42), (215, 99173), (400, 573114)] {
        let mut w = if version == 400 {
            let region = RegionalWorld::load_or_build_cached(seed, version).expect("region");
            let p = region.non_grid_start_point();
            Sandbox::from_region_at(region, p)
        } else {
            Sandbox::new_region_version(seed, version)
        }
        .expect("settlement");
        w.populate_regional_living_world(128);
        let (id, basin, stand) = w
            .households()
            .iter()
            .filter_map(|h| {
                let id = h.members.first()?.agent;
                let (ad, at) = w.home_service(id, AffordanceKind::Vanity)?;
                (w.building_has_water(h.building)
                    && w.agent_position(id).level == at.level
                    && w.local_actor_path(id, at.point).is_some())
                .then(|| (id, ad.clone(), at))
            })
            .max_by_key(|(_, ad, p)| {
                (
                    !ground && p.level == 0,
                    !upper && p.level > 0,
                    !shared && ad.support == Some(ad.at.point),
                    p.level,
                )
            })
            .expect("inhabited washroom");
        ground |= stand.level == 0;
        upper |= stand.level > 0;
        town |= w.resolve_non_grid_at(basin.building).is_some();
        shared |= basin.support == Some(basin.at.point);
        let other = w
            .households()
            .iter()
            .find(|h| h.building != basin.building)
            .expect("another home")
            .members[0]
            .agent;
        w.set_active_protagonist(id).expect("control resident");
        let steps = walk(&mut w, id, stand);
        soiled(&mut w, id);
        soiled(&mut w, other);
        assert!(!w.may_wash_garment(other, stand, basin.building));
        select(&mut w, basin.at, |_, f| f.kind == Vanity);
        let turns = select(&mut w, basin.at, |_, f| f.kind == LaundryWash);
        assert!(turns > 0);
        let prompt = w.usable_fixture_for(id).expect("wash option");
        assert_eq!(prompt.cost_cents, 0);
        assert_eq!(prompt.at, basin.at);
        assert!(!w.start_fixture_action(other, prompt).accepted);
        assert_eq!(w.fixture_users(basin.building, basin.at).count(), 0);
        let start = w.start_fixture_action(id, prompt);
        assert!(start.accepted, "{seed} {start:?}");
        let (use_, ad) = w.agent_fixture_binding(id).expect("claimed basin");
        assert_eq!(ad.id, basin.id);
        assert_eq!(use_.activity, AtomicKind::WashGarment);
        assert!(!w.claim_affordance(other, basin.id, 100));
        tick(&mut w, id, 2);
        let elsewhere = Point::new(basin.building.x + 4096, basin.building.y);
        assert_ne!(
            w.district_anchor_at(elsewhere),
            w.district_anchor_at(basin.building)
        );
        w.set_district_water(Some(elsewhere), false);
        assert!(w.agent_fixture_use(id).is_some());
        w.set_district_power(Some(basin.building), false);
        assert!(
            w.agent_fixture_use(id).is_some(),
            "washing by hand needs no motor"
        );
        w.set_district_power(Some(basin.building), true);
        w.set_district_water(Some(basin.building), false);
        assert!(
            w.agent_routine(id)
                .expect("interrupted")
                .active_atomic
                .is_none()
        );
        assert!(
            w.ai_affordances()
                .get(basin.id)
                .expect("basin")
                .claimed_by
                .is_empty()
        );
        assert!(w.player_active_fixture_action().is_none());
        assert!(w.agent_fixture_use(id).is_none());
        tick(&mut w, id, 1);
        assert!(!w.start_fixture_action(id, prompt).accepted);
        assert!(w.agents.apparel_of(id).soil_01 > 0.9);
        assert_eq!(
            w.agent_routine(id)
                .expect("resident")
                .laundry_washes_completed,
            0
        );
        w.set_district_water(Some(basin.building), true);
        let circuit = w.ensure_circadian_circuit(id);
        let stop = w
            .garment_stop(id, &circuit, &FixtureTraffic::default(), |_| false)
            .expect("wash at home");
        assert_eq!(stop.stand, stand);
        assert!(w.wash_at_stop(id, stop));
        tick(&mut w, id, 1);
        let mut w = w
            .restore_matching_binary(&w.to_binary().expect("save wash"))
            .expect("restored wash");
        let active = w.agent_fixture_use(id).expect("still washing");
        assert_eq!(active.remaining_ticks, use_.total_ticks - 1);
        tick(&mut w, id, usize::from(active.remaining_ticks) - 1);
        assert!(w.agents.apparel_of(id).soil_01 > 0.9);
        tick(&mut w, id, 1);
        assert!(w.agent_fixture_use(id).is_none());
        assert_eq!(
            w.agent_routine(id)
                .expect("resident")
                .laundry_washes_completed,
            1
        );
        assert_eq!(w.agents.apparel_of(id).soil_01, 0.0);
        assert!(!w.start_fixture_action(id, prompt).accepted, "stale wash");
        assert!(w.control_for_action(id, basin.at, Vanity).is_some());
        eprintln!(
            "v{version} {seed} home laundry floor {} with {steps} steps and {turns} control turns",
            stand.level
        );
    }
    assert!(ground && upper && town);
}

#[test]
fn an_override_cannot_launder_clothes_without_a_fitting() {
    let mut w = Sandbox::new(42);
    w.ensure_player_agent();
    let id = w.active_protagonist_id();
    soiled(&mut w, id);
    assert!(
        w.start_agent_atomic_with_code(
            id,
            AtomicKind::RecreationBreak,
            Some(atomic_code::DO_LAUNDRY)
        )
        .is_err()
    );
    assert!(w.start_agent_atomic(id, AtomicKind::WashGarment).is_err());
    assert!(w.agents.apparel_of(id).needs_laundry());
}

/// Start with an ordinary lease above an open business. Compare the decision
/// at a point where a fresh search favours home and at the shop counter itself.
/// A return trip must not turn around only because those rankings changed.
#[test]
fn mixed_use_laundry_keeps_the_working_stop_until_it_becomes_unavailable() {
    use crate::economy::accounts::AccountId;
    use worldgen::regional::WorldFeatures;

    let mut layers = WorldFeatures::for_version(400);
    layers.pcg_v2 = true;
    layers.non_grid_towns = true;
    layers.venues_v2 = true;
    let mut w = Sandbox::new_region_with_features(42, 400, layers).expect("mixed-use town");
    w.populate_regional_living_world(160);
    w.set_clock_minute_of_day(14 * 60);
    let tenants: Vec<_> = w
        .households()
        .iter()
        .filter(|h| h.home.level > 0 && w.routines.venues.laundromats.contains(&h.building))
        .flat_map(|h| {
            h.members
                .iter()
                .map(move |m| (h.id, h.home, h.building, m.agent))
        })
        .collect();
    let (family, home, site, id, basin, post) = tenants
        .into_iter()
        .find_map(|(hh, home, site, id)| {
            let (_, basin) = w.home_service(id, AffordanceKind::Vanity)?;
            let post = w.venue_post(id, site, AiGoal::DoLaundry)?;
            (distance(post.at, basin) > 8 && post.at.level == 0)
                .then_some((hh, home, site, id, basin, post))
        })
        .expect("flat with a private basin over a laundry");
    assert!(!w.resident_at_home(id, post.at));
    let circuit = w.ensure_circadian_circuit(id);
    assert_eq!(circuit.laundromat_slot, Some(site));
    soiled(&mut w, id);
    w.economy
        .venue_demand
        .record_staff_shift(site, FacilityRole::Laundromat, 0, 0);
    let personal = AccountId::for_agent(w.economy_agent_id(id));
    w.economy
        .accounts
        .transfer(AccountId::BankReserve, personal, 500)
        .expect("fund customer");

    let choose =
        |w: &mut Sandbox| w.garment_stop(id, &circuit, &FixtureTraffic::default(), |_| false);
    let commit = |w: &mut Sandbox, place| {
        let state = w.routines.agents.entry(id).or_default();
        state.active_goal = Some(AiGoal::DoLaundry);
        state.active_venue_target = Some(place);
    };

    let at_home = w.agent_position(id);
    let domestic = choose(&mut w).expect("at home");
    assert_eq!((domestic.site, domestic.stand), (home.point, basin));
    let place = |w: &mut Sandbox, p: StoreyPosition| {
        let k = w.agents.get_kinematic_mut(id).expect("tenant pose");
        k.pos_x = p.point.x;
        k.pos_y = p.point.y;
        k.level = p.level;
    };
    place(&mut w, post.at);
    let paid = choose(&mut w).expect("at counter");
    assert_eq!((paid.site, paid.stand), (site, post.at));
    assert_ne!(paid.service, domestic.service);
    // A short visit during a long walk must neither turn the tenant
    // around nor transfer the other user's claim on the basin.
    let neighbour = w
        .households()
        .iter()
        .flat_map(|h| &h.members)
        .map(|m| m.agent)
        .find(|&a| a != id)
        .expect("another resident");
    let now = w.inhabitant_tick();
    let arrival = now + u64::from(distance(post.at, basin));
    assert!(w.ai_affordances_mut().claim_affordance_at(
        neighbour,
        domestic.service,
        now,
        arrival + SERVICE_CLAIM_GRACE_TICKS
    ));
    assert_ne!(choose(&mut w).map(|s| s.service), Some(domestic.service));
    commit(&mut w, domestic.site);
    assert_eq!(
        choose(&mut w).expect("home bound").service,
        domestic.service
    );
    place(&mut w, basin);
    assert_ne!(choose(&mut w).map(|s| s.service), Some(domestic.service));
    assert!(!w.wash_at_stop(id, domestic));
    assert!(
        w.ai_affordances()
            .get(domestic.service)
            .expect("shared basin")
            .held_at(neighbour, now)
    );
    place(&mut w, post.at);
    assert!(
        w.ai_affordances_mut()
            .claim_affordance_at(neighbour, domestic.service, now, u64::MAX)
    );
    assert_ne!(choose(&mut w).map(|s| s.service), Some(domestic.service));
    w.ai_affordances_mut()
        .release_affordance(neighbour, domestic.service);
    commit(&mut w, paid.site);
    place(&mut w, at_home);
    assert_eq!(choose(&mut w).expect("shop bound").service, paid.service);
    assert_eq!(
        w.garment_stop(id, &circuit, &FixtureTraffic::default(), |p| p == site)
            .expect("basin when shop congested")
            .service,
        domestic.service
    );
    w.set_district_power(Some(site), false);
    assert_eq!(
        choose(&mut w).expect("basin during power outage").service,
        domestic.service
    );
    w.set_district_power(Some(site), true);
    w.set_district_water(Some(site), false);
    assert!(choose(&mut w).is_none());
    w.set_district_water(Some(site), true);
    assert_eq!(
        choose(&mut w).expect("laundry reopens").service,
        paid.service
    );
    for payer in [personal, AccountId::Household(family)] {
        let balance = w.economy.accounts.balance(payer);
        if balance > 0 {
            w.economy
                .accounts
                .transfer(payer, AccountId::BankReserve, balance)
                .expect("empty account");
        }
    }
    assert_eq!(
        choose(&mut w).expect("free basin").service,
        domestic.service
    );
    assert!([paid, domestic].iter().all(|s| {
        w.ai_affordances()
            .get(s.service)
            .expect("service still installed")
            .users_at(w.inhabitant_tick())
            == 0
    }));
}
