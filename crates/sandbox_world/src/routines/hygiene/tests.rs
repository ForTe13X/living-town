use super::*;
use crate::{
    WORLD_TICK,
    agents::{AgentKinematic, AgentWarm},
};
use std::collections::BTreeSet;
use worldgen::regional::RegionalWorld;

#[test]
fn only_discretionary_trips_anticipate_a_drink_on_a_long_walk() {
    for approach in [0, 1, 58, 60, 90, 240, u32::MAX] {
        for may_drink in [false, true] {
            assert_eq!(restroom_threshold(approach, true, may_drink), 72);
        }
    }
    assert_eq!(restroom_threshold(58, false, true), 71);
    assert_eq!(restroom_threshold(60, false, false), 70);
    assert_eq!(restroom_threshold(60, false, true), 52);
    assert_eq!(restroom_threshold(u32::MAX, false, true), 40);
}

#[test]
fn a_table_en_route_must_beat_both_the_walk_and_actual_urgency() {
    let interval = CharacterDrivesPacked::BLADDER_TICKS as u32;
    assert!(can_finish_meal(2 * interval, 12 * interval, 69));
    assert!(!can_finish_meal(2 * interval + 1, 12 * interval, 69));
    assert!(!can_finish_meal(interval, interval, 40));
    assert!(!can_finish_meal(0, interval, 72));
}

#[test]
fn a_carried_drink_can_finish_before_the_trip_to_a_private_toilet() {
    let mut storeys = BTreeSet::new();
    for (version, seed, item, action) in [
        (300, 42, ItemKind::WaterMeasure, AtomicKind::DrinkWater),
        (300, 99173, ItemKind::Tea, AtomicKind::DrinkTea),
        (400, 573114, ItemKind::WaterMeasure, AtomicKind::DrinkWater),
        (400, 42, ItemKind::Tea, AtomicKind::DrinkTea),
    ] {
        let region = RegionalWorld::load_or_build_cached(seed, version).expect("region");
        let start = if version == 400 {
            region.non_grid_start_point()
        } else {
            region.spawn()
        };
        let mut w = Sandbox::from_region_at(region, start).expect("town");
        w.populate_regional_living_world(96);
        let traffic = attendance::FixtureTraffic::survey(&w);
        let candidates: Vec<_> = w
            .households()
            .iter()
            .flat_map(|h| h.members.iter().map(|m| m.agent))
            .filter(|&id| {
                !w.is_active_protagonist(id)
                    && w.resident_at_home(id, w.agent_position(id))
                    && w.home_service(id, AffordanceKind::Toilet).is_some()
                    && w.home_service(id, AffordanceKind::Vanity).is_some()
                    && matches!(
                        w.available_service(id, AffordanceKind::Vanity, w.inhabitant_tick()),
                        Ok(None)
                    )
            })
            .collect();
        let (id, here, target) = candidates
            .into_iter()
            .filter_map(|id| {
                let here = w.agent_position(id);
                let circuit = w.ensure_circadian_circuit(id);
                let target =
                    w.find_washroom(id, here, &circuit, AffordanceKind::Toilet, &traffic)?;
                (w.home_wash_at(id, &circuit, AffordanceKind::Toilet, target)
                    && approach::fixture_ticks(here, target) >= 10)
                    .then_some((id, here, target))
            })
            .min_by_key(|(id, _, at)| (storeys.contains(&at.level), id.0))
            .expect("resident with a walk to the bathroom");
        storeys.insert(target.level);
        for drink in [ItemKind::WaterMeasure, ItemKind::Tea] {
            w.agents.remove_bag_item(id, drink, u16::MAX);
        }
        w.agents.add_bag_item(id, item, 2);
        let mut needs = w.agents.needs_of(id);
        needs.thirst = 94;
        w.agents.set_needs(id, needs);
        let mut drives = w.agents.drives_of(id);
        drives.bladder = 74;
        w.agents.set_drives(id, drives);
        let mut began = false;
        let mut relieved = false;
        for minute in 1..=90 {
            w.advance_time(WORLD_TICK);
            let running = w
                .agent_routine(id)
                .and_then(|r| r.active_atomic.as_ref())
                .map(|a| a.kind);
            if running == Some(action) {
                assert_eq!(w.agent_position(id), here);
                assert!(w.agent_fixture_use(id).is_none());
                began = true;
            }
            if !began {
                assert_eq!(
                    w.agent_position(id),
                    here,
                    "{version} {seed} walked before drinking at {minute}"
                );
            }
            if running == Some(AtomicKind::UseToilet) {
                assert!(began);
                assert!(w.agent_needs(id).thirst < 70);
                assert_eq!(
                    w.agent_fixture_use(id).expect("installed toilet").service,
                    AffordanceKind::Toilet
                );
            }
            if w.agents.drives_of(id).bladder < 25 {
                relieved = true;
                break;
            }
        }
        eprintln!("{version} {seed} {id:?} {item:?} at {here:?}, bathroom {target:?}");
        assert!(began && relieved);
        let remaining = w
            .agents
            .bag_of(id)
            .iter()
            .find(|s| s.item == item)
            .map(|s| s.quantity);
        assert_eq!(remaining, Some(1));
    }
    assert!(storeys.len() > 1);
}

#[test]
fn a_pantry_drink_ends_the_trip_even_during_an_outage() {
    let mut world = Sandbox::new_region_version(42, 300).expect("district");
    world.populate_regional_living_world(32);
    let id = world
        .households()
        .iter()
        .flat_map(|h| h.members.iter())
        .map(|m| m.agent)
        .find(|&id| {
            !world.is_active_protagonist(id) && world.resident_at_home(id, world.agent_position(id))
        })
        .expect("resident in the unit");
    let home = world.household_of(id).expect("leased home").home.point;
    world.set_district_water(None, false);
    let mut needs = world.agents.needs_of(id);
    needs.thirst = 68;
    world.agents.set_needs(id, needs);
    let mut drives = world.agents.drives_of(id);
    drives.bladder = 54;
    for item in [ItemKind::WaterMeasure, ItemKind::Tea]
        .into_iter()
        .chain(PANTRY_DRINKS)
    {
        world.agents.remove_bag_item(id, item, u16::MAX);
        world
            .economy
            .spoilage
            .consume_from_site(home, item, u16::MAX);
    }
    world
        .economy
        .spoilage
        .seed_site_item(home, ItemKind::Milk, 2, true);
    let goal = world.routines.agents.entry(id).or_default();
    goal.active_goal = Some(AiGoal::DrinkWater);
    goal.active_venue_target = Some(home);
    world.drink_here(id, home, &mut drives);
    world.agents.set_drives(id, drives);
    assert_eq!(world.agent_needs(id).thirst, 32);
    assert_eq!(drives.bladder, 72);
    let finished = world.agent_routine(id).expect("hydration routine");
    assert!(finished.active_goal.is_none() && finished.active_venue_target.is_none());
    world.step_living_world(2);
    assert_eq!(world.economy.spoilage.site_qty(home, ItemKind::Milk), 1);
    assert!(world.agents.drives_of(id).bladder < 75);
}

#[test]
fn a_real_basin_draws_only_soap_after_the_last_minute_of_a_valid_claim() {
    let mut w = Sandbox::new(42);
    w.ensure_player_agent();
    let site = w.player();
    let at = StoreyPosition {
        point: site,
        level: 1,
    };
    let npc = |w: &mut Sandbox, n| {
        w.agents
            .spawn(
                AgentKinematic {
                    pos_x: site.x,
                    pos_y: site.y,
                    level: 1,
                    goal_x: site.x,
                    goal_y: site.y,
                    flags: FLAG_ALIVE,
                    ..Default::default()
                },
                AgentWarm {
                    stable_id: n,
                    ..Default::default()
                },
            )
            .expect("spawn test resident")
    };
    let id = npc(&mut w, 10249);
    let other = npc(&mut w, 10250);
    w.set_district_utilities(true, true);
    w.seed_venue_toiletry_stock(site, 9, 12);
    let stall =
        w.ai_affordances_mut()
            .register(AffordanceKind::Toilet, at, site, false, true, 85, 1);
    let start = |w: &mut Sandbox, id| w.start_agent_atomic(id, AtomicKind::WashHands);
    assert_eq!(start(&mut w, id), Err(ActionRejectReason::Unavailable));
    w.start_agent_atomic(id, AtomicKind::UseToilet)
        .expect("use installed stall");
    let work = atomic_spec(AtomicKind::UseToilet);
    let occupied = w.agent_fixture_use(id).expect("reserved stall").total_ticks;
    assert_eq!(occupied, work.duration_ticks + 2);
    for elapsed in 0..occupied {
        let active = w
            .agent_routine(id)
            .and_then(|r| r.active_atomic.as_ref())
            .expect("still occupied");
        if elapsed == 0 {
            // A restored pre-transfer action has work on every remaining tick.
            let mut legacy = active.clone();
            legacy.total_ticks = work.duration_ticks;
            for tick in 1..=work.duration_ticks {
                legacy.remaining_ticks = tick;
                assert!(work.working_tick(&legacy));
            }
        }
        assert_eq!(
            work.working_tick(active),
            (1..occupied - 1).contains(&elapsed)
        );
        w.step_agent_routine_tick(id);
    }
    let flushes: Vec<_> = w
        .drain_interaction_fx()
        .filter(|e| e.verb == InteractionVerb::Flush)
        .map(|e| (e.actor, e.pos, e.settled_service, e.item))
        .collect();
    assert_eq!(flushes, [(id, at, true, None)]);
    assert_eq!(w.venue_toiletry_units(site), (8, 12));
    assert!(
        !w.ai_affordances()
            .get(stall)
            .expect("stall")
            .claimed_by
            .contains(&id)
    );
    assert!(w.agent_routine(id).expect("after use").pending_wash_hands);
    w.ai_affordances_mut().register(
        AffordanceKind::Vanity,
        StoreyPosition { level: 0, ..at },
        site,
        false,
        true,
        85,
        1,
    );
    assert!(start(&mut w, id).is_err());
    let tap = w
        .ai_affordances_mut()
        .register(AffordanceKind::Vanity, at, site, false, true, 85, 1);
    for trial in 0..4 {
        start(&mut w, id).expect("new use");
        let session = w.agent_fixture_use(id).expect("active wash");
        assert!(w.can_lather(session));
        assert!(start(&mut w, other).is_err());
        assert_eq!(
            w.fixture_users(site, at)
                .next()
                .expect("active tap user")
                .actor,
            id
        );
        w.step_agent_routine_tick(id);
        match trial {
            0 => w.set_district_water(None, false),
            1 => w.release_affordance(id, tap),
            2 => w.agents.get_kinematic_mut(id).expect("visitor").level = -1,
            _ => {}
        }
        for _ in 0..2 {
            w.step_agent_routine_tick(id);
        }
        assert!(
            w.agent_routine(id)
                .expect("after wash or interruption")
                .active_atomic
                .is_none()
        );
        assert_eq!(w.fixture_users(site, at).count(), 0);
        assert_eq!(
            w.venue_toiletry_units(site),
            (8, if trial == 3 { 11 } else { 12 })
        );
        assert_eq!(
            w.agent_routine(id).expect("after use").pending_wash_hands,
            trial != 3
        );
        w.agents.get_kinematic_mut(id).expect("visitor").level = at.level;
        w.set_district_water(None, true);
    }
    w.economy
        .toiletry_stocks
        .get_mut(&site)
        .expect("stock")
        .soap_uses = 0;
    start(&mut w, id).expect("water only");
    let session = w.agent_fixture_use(id).expect("basin");
    assert!(!w.can_lather(session));
    w.economy
        .spoilage
        .seed_site_item(site, ItemKind::Soap, 1, false);
    assert!(w.can_lather(session));
    assert_eq!(w.venue_toiletry_units(site).1, 0);
    assert_eq!(w.economy.spoilage.site_qty(site, ItemKind::Soap), 1);
    assert!(w.abort_agent_atomic(id, true));
    w.set_district_water(None, false);
    w.agents.add_bag_item(id, ItemKind::WaterMeasure, 1);
    assert!(start(&mut w, id).is_err());
    w.start_agent_atomic(id, AtomicKind::DrinkWater)
        .expect("bottle");
    assert!(w.agent_fixture_use(id).is_none());
    assert!(w.abort_agent_atomic(id, true));
    assert!(
        w.agents
            .bag_of(id)
            .iter()
            .any(|s| s.item == ItemKind::WaterMeasure && s.quantity == 1)
    );
}

#[test]
fn ordinary_morning_washes_reach_basin_after_releasing_the_toilet() {
    let mut levels = BTreeSet::new();
    let mut types = BTreeSet::new();
    for seed in [42, 573114, 99173] {
        let region = RegionalWorld::load_or_build_cached(seed, 400).expect("region");
        let start = region.non_grid_start_point();
        let mut w = Sandbox::from_region_at(region, start).expect("town");
        w.set_clock_minute_of_day(6 * 60 + 15);
        w.populate_regional_living_world(96);
        let ids: Vec<_> = w
            .households()
            .iter()
            .flat_map(|h| h.members.iter().map(|m| m.agent))
            .collect();
        let mut used = FxHashMap::default();
        let mut washed = BTreeSet::new();
        let mut completed = BTreeSet::new();
        // Include every visit begun in the first four hours. Follow the
        // same people for an additional half hour so a late release still
        // has time to reach the basin and finish a complete wash.
        for minute in 1..=270 {
            w.advance_time(WORLD_TICK);
            for &id in &ids {
                let Some(state) = w.agent_routine(id) else {
                    continue;
                };
                if washed.contains(&id.0) && !state.pending_wash_hands {
                    completed.insert(id.0);
                }
                let Some(active) = state.active_atomic.as_ref() else {
                    continue;
                };
                if !matches!(active.kind, AtomicKind::UseToilet | AtomicKind::WashHands) {
                    continue;
                }
                let session = w.agent_fixture_use(id).expect("reachable plumbing");
                let at = session.at;
                if session.activity == AtomicKind::UseToilet {
                    assert_eq!(session.service, AffordanceKind::Toilet);
                    if minute <= 240 {
                        used.insert(id, at);
                    }
                    continue;
                }
                assert_eq!(session.service, AffordanceKind::Vanity);
                if state.pending_wash_hands
                    && let Some(toilet) = used.get(&id)
                {
                    assert_ne!(*toilet, at);
                    assert_eq!(w.fixture_users(session.site, at).count(), 1);
                    let (_, fx) = w.resolve_non_grid_at(at.point).expect("bathroom");
                    types.insert(fx.role as u8);
                    levels.insert(at.level);
                    washed.insert(id.0);
                }
            }
        }
        eprintln!(
            "{seed} {} toilet users, {} reached a basin, {} completed a wash",
            used.len(),
            washed.len(),
            completed.len()
        );
        assert!(!washed.is_empty());
        assert_eq!(
            used.len(),
            completed.len(),
            "{seed}: late toilet visit with no wash"
        );
    }
    assert!(types.len() > 1 && levels.iter().any(|&n| n > 0));
}

#[test]
fn residents_operate_ground_and_upper_washrooms_from_their_own_side() {
    use crate::routines::test_visit::{select, tick, walk};
    use AffordanceKind as A;
    use PlayerFixtureActionKind as Control;
    let mut compact = false;
    let mut upper = false;
    let mut ground = false;
    let mut tub = false;
    let is_tub = |ad: &crate::ai::affordances::AdvertisedAffordance| {
        matches!(
            ad.wash_fitting(),
            Some(worldgen::furnishing::service::WashFitting::Tub { .. })
        )
    };
    for (version, seed) in [(300, 42), (300, 573114), (215, 99173), (300, 99173)] {
        let mut w = Sandbox::new_region_version(seed, version).expect("district");
        w.populate_regional_living_world(128);
        let (id, home, toilet, basin, shower) = w
            .households()
            .iter()
            .filter_map(|h| {
                let id = h.members.first()?.agent;
                if !w.building_has_water(h.building) || w.agent_position(id).level != h.home.level {
                    return None;
                }
                let find = |kind| {
                    let (ad, at) = w.home_service(id, kind)?;
                    (ad.standing()? == at).then_some(ad.clone())
                };
                Some((
                    id,
                    h.home,
                    find(A::Toilet)?,
                    find(A::Vanity)?,
                    find(A::Shower),
                ))
            })
            .max_by_key(|(_, h, wc, sink, bath)| {
                (
                    !compact && wc.at == sink.at,
                    !tub && bath.as_ref().is_some_and(is_tub),
                    !ground && h.level == 0,
                    h.level,
                )
            })
            .expect("accessible home plumbing");
        w.set_active_protagonist(id).expect("resident");
        let other = w
            .households()
            .iter()
            .find(|h| h.home != home)
            .expect("another household")
            .members[0]
            .agent;
        let shared = toilet.at == basin.at;
        if shared {
            assert_eq!(toilet.standing(), basin.standing());
            assert_eq!(toilet.support, Some(toilet.at.point));
        }
        compact |= shared;
        upper |= home.level > 0;
        ground |= home.level == 0;
        tub |= shower.as_ref().is_some_and(is_tub);
        let mut steps = 0;
        for (ad, action) in [(&toilet, Control::Toilet), (&basin, Control::Vanity)]
            .into_iter()
            .chain(shower.as_ref().map(|s| (s, Control::Shower)))
        {
            let work = ad.standing().expect("working side");
            use worldgen::furnishing::service::WashFitting;
            let ware = ad.wash_fitting().expect("saved installation");
            assert_eq!(
                ware == WashFitting::Combined,
                shared && action != Control::Shower
            );
            assert_eq!(
                matches!(ware, WashFitting::Tub { .. }),
                action == Control::Shower && ad.support.is_some() && ad.support != ad.working
            );
            assert_ne!(ad.at, work);
            steps += walk(&mut w, id, work);
            assert!(w.resident_at_home(id, work));
            assert!(!w.household_supply_point(id, ad.kind));
            assert!(!w.in_service_position(ad.at, ad));
            select(&mut w, ad.at, |_, f| f.kind == action);
            let prompt = w.usable_fixture_for(id).expect("mounted control");
            let started = w.start_fixture_action(id, prompt);
            assert!(started.accepted, "{seed} {id:?} {action:?} {started:?}");
            let active = w.agent_fixture_use(id).expect("held");
            assert_eq!((active.at, active.service), (ad.at, ad.kind));
            assert_eq!(w.fixture_users(ad.building, ad.at).count(), 1);
            tick(&mut w, id, 1);
            if shared && action == Control::Toilet {
                let mut resumed = w
                    .restore_matching_binary(&w.to_binary().expect("save held WC"))
                    .expect("resume held WC");
                assert_eq!(resumed.agent_fixture_use(id).expect("resumed").at, ad.at);
                assert!(!resumed.claim_affordance(other, basin.id, 1000));
                w = resumed;
            }
            tick(&mut w, id, usize::from(active.total_ticks) - 1);
            assert!(w.agent_fixture_use(id).is_none());
            assert_eq!(w.fixture_users(ad.building, ad.at).count(), 0);
            if action == Control::Toilet {
                assert!(w.agents.drives_of(id).bladder < 25);
            }
        }
        eprintln!(
            "district {seed} level {} shared={shared} walk={steps} bath={:?}",
            home.level,
            shower.as_ref().map(|s| s.support)
        );
    }
    assert!(
        compact && ground && upper && tub,
        "compact={compact} ground={ground} upper={upper} tub={tub}"
    );
}

#[test]
fn the_same_wet_floor_serves_a_basin_and_shower_one_resident_at_a_time() {
    use crate::routines::test_visit::{select, tick, walk};
    use AffordanceKind as A;
    use PlayerFixtureActionKind as Control;
    use worldgen::furnishing::service::WashFitting;
    let mut floors = [false; 2];
    let mut suites = 0;
    for (version, seed) in [(215, 42), (300, 573114), (300, 99173)] {
        let mut w = Sandbox::new_region_version(seed, version).expect("district");
        w.populate_regional_living_world(256);
        let mut choices = Vec::new();
        for h in w.households() {
            if h.members.len() < 2 || !w.building_has_water(h.building) {
                continue;
            }
            let (a, b) = (h.members[0].agent, h.members[1].agent);
            let Some((tap, stand)) = w.home_service(a, A::Vanity) else {
                continue;
            };
            let Some((rail, feet)) = w.home_service(b, A::Shower) else {
                continue;
            };
            if rail.wash_fitting() != Some(WashFitting::RinseRail)
                || tap.at != rail.at
                || w.agent_position(a).level != feet.level
            {
                continue;
            }
            assert_eq!(feet, stand);
            assert_eq!(rail.support, Some(stand.point));
            assert_eq!(tap.destination(), stand);
            let suite = tap.wash_fitting() == Some(WashFitting::Combined);
            suites += usize::from(suite);
            choices.push((a, b, rail.id, tap.id, rail.at, stand, suite));
        }
        let &(a, b, rail, tap, at, stand, _) = choices
            .iter()
            .max_by_key(|c| (!floors[usize::from(c.4.level > 0)], c.6, c.4.level))
            .expect("wet floor");
        floors[usize::from(at.level > 0)] = true;
        w.set_active_protagonist(a).expect("control resident");
        let n = walk(&mut w, a, stand);
        for (kind, key, other) in [(Control::Vanity, tap, rail), (Control::Shower, rail, tap)] {
            select(&mut w, at, |_, f| f.kind == kind);
            let prompt = w.usable_fixture_for(a).expect("water control");
            assert!(w.start_fixture_action(a, prompt).accepted);
            let (active, ad) = w.agent_fixture_binding(a).expect("using fixture");
            assert_eq!(ad.id, key);
            assert_eq!(w.fixture_users(active.site, at).count(), 1);
            assert!(!w.claim_affordance(b, other, 100));
            tick(&mut w, a, 1);
            if kind == Control::Shower {
                let data = w.to_binary().expect("save while running");
                w = w
                    .restore_matching_binary(&data)
                    .expect("restore while running");
                let (_, ad) = w.agent_fixture_binding(a).expect("restored shower");
                assert_eq!(ad.wash_fitting(), Some(WashFitting::RinseRail));
                assert_eq!(ad.id, key);
                assert!(!w.claim_affordance(b, other, 100));
            }
            tick(&mut w, a, usize::from(active.total_ticks) - 1);
            assert_eq!(w.fixture_users(active.site, at).count(), 0);
            assert!(w.agent_fixture_use(a).is_none());
            assert_eq!(w.agent_position(a), stand);
        }
        eprintln!(
            "{seed} v{version} {} shared rail choices, L{}, {n} steps",
            choices.len(),
            at.level
        );
    }
    assert_eq!(floors, [true; 2]);
    assert!(suites > 0);
}
