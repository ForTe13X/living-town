use super::*;
use crate::routines::test_visit::{select, tick, walk};
use worldgen::regional::RegionalWorld;

fn begin(w: &mut Sandbox, id: AgentId, task: MealTask) -> StoreyPosition {
    let prompt = w.usable_fixture_for(id).expect("at the service");
    let action = w.start_fixture_action(id, prompt);
    assert!(action.accepted, "{id:?} {task:?} {prompt:?} {action:?}");
    let session = w.agent_fixture_use(id).expect("held");
    assert_eq!(session.activity, AtomicKind::Kitchen(task));
    assert_eq!(session.at, prompt.at);
    assert_eq!(session.service, task.service());
    prompt.at
}

#[test]
fn a_leased_kitchen_turns_one_egg_into_one_seated_meal_across_both_save_formats() {
    let mut types = std::collections::BTreeSet::new();
    let mut floors = std::collections::BTreeSet::new();
    for seed in [42, 573114, 99173] {
        let region = RegionalWorld::load_or_build_cached(seed, 400).expect("region");
        let start = region.non_grid_start_point();
        let mut w = Sandbox::from_region_at(region, start).expect("town");
        w.set_clock_minute_of_day(7 * 60);
        w.populate_regional_living_world(96);
        let survey = w
            .households()
            .iter()
            .filter_map(|h| {
                let id = h.members.first()?.agent;
                let (_, fx) = w.resolve_non_grid_at(h.home.point)?;
                let service = |kind| {
                    w.ai_affordances()
                        .affordances_in_building(h.building)
                        .find(|a| a.kind == kind && w.resident_at_home(id, a.at))
                        .map(|a| a.at)
                };
                Some((
                    id,
                    h.home,
                    h.building,
                    fx.role,
                    [
                        service(AffordanceKind::Fridge)?,
                        service(AffordanceKind::Stove)?,
                        service(AffordanceKind::DiningChair)?,
                    ],
                ))
            })
            .collect::<Vec<_>>();
        assert!(!survey.is_empty(), "no fitted kitchen in {seed}");
        let &(id, home, site, role, [fridge, stove, chair]) = survey
            .iter()
            .max_by_key(|(_, home, _, role, _)| {
                (
                    !types.contains(&(*role as u8)),
                    !floors.contains(&home.level),
                    home.level,
                )
            })
            .expect("a surveyed floor");
        types.insert(role as u8);
        floors.insert(home.level);
        if seed != 573114 {
            w.set_active_protagonist(id).expect("play as resident");
        }
        let mut needs = w.agents.needs_of(id);
        needs.hunger = 80;
        w.agents.set_needs(id, needs);
        let eggs = w.economy.spoilage.site_qty(home.point, ItemKind::Egg);
        assert!(eggs > 0);
        let before = w.agent_bag_item_count(id, ItemKind::Egg);
        let mut steps = walk(&mut w, id, fridge);
        let other = w
            .households()
            .iter()
            .find(|h| h.home != home)
            .expect("another household")
            .members[0]
            .agent;
        assert_eq!(w.accessible_pantry(other, fridge, site, fridge), None);
        let collect = MealTask::Collect(ItemKind::Egg);
        begin(&mut w, id, collect);
        tick(&mut w, id, 2);
        assert_eq!(w.economy.spoilage.site_qty(home.point, ItemKind::Egg), eggs);
        assert_eq!(w.agent_bag_item_count(id, ItemKind::Egg), before);
        // Check at the fault, before an uncontrolled resident can spend
        // the new idle turn on a different breakfast.
        w.set_district_power(None, false);
        assert!(
            w.agent_routine(id)
                .expect("resident")
                .active_atomic
                .is_none()
        );
        assert!(w.agent_fixture_use(id).is_none());
        assert!(w.agent_needs(id).hunger >= 80);
        assert_eq!(w.economy.spoilage.site_qty(home.point, ItemKind::Egg), eggs);
        w.set_district_power(None, true);
        begin(&mut w, id, collect);
        tick(&mut w, id, 1);
        for replay in &mut [
            w.restore_matching_json(&w.to_json().expect("fridge JSON"))
                .expect("restore pantry"),
            w.restore_matching_binary(&w.to_binary().expect("fridge binary"))
                .expect("restore pantry"),
        ] {
            assert!(replay.resident_at_home(id, fridge));
            assert_eq!(
                replay
                    .agent_fixture_use(id)
                    .expect("resumed private fridge")
                    .remaining_ticks,
                2
            );
            assert_eq!(replay.accessible_pantry(other, fridge, site, fridge), None);
            tick(replay, id, 2);
            assert_eq!(
                replay.economy.spoilage.site_qty(home.point, ItemKind::Egg),
                eggs - 1
            );
            assert_eq!(replay.agent_bag_item_count(id, ItemKind::Egg), before + 1);
        }
        tick(&mut w, id, 2);
        assert_eq!(
            w.economy.spoilage.site_qty(home.point, ItemKind::Egg),
            eggs - 1
        );
        assert_eq!(w.agent_bag_item_count(id, ItemKind::Egg), before + 1);
        assert!(w.economy.spoilage.check_item_conservation().is_ok());
        steps += walk(&mut w, id, stove);
        begin(&mut w, id, MealTask::Cook(ItemKind::Egg));
        tick(&mut w, id, 4);
        assert_eq!(w.agent_bag_item_count(id, ItemKind::Egg), before + 1);
        assert_eq!(w.agent_bag_item_count(id, ItemKind::PreparedBreakfast), 0);
        let json = w
            .restore_matching_json(&w.to_json().expect("save JSON"))
            .expect("load JSON");
        let binary = w
            .restore_matching_binary(&w.to_binary().expect("save binary"))
            .expect("load binary");
        for replay in &mut [json, binary] {
            assert_eq!(
                replay
                    .agent_fixture_use(id)
                    .expect("resumed stove")
                    .remaining_ticks,
                4
            );
            tick(replay, id, 4);
            assert_eq!(replay.agent_bag_item_count(id, ItemKind::Egg), before);
            assert_eq!(
                replay.agent_bag_item_count(id, ItemKind::PreparedBreakfast),
                1
            );
            assert!(replay.agent_needs(id).hunger >= 80);
            steps += walk(replay, id, chair);
            begin(replay, id, MealTask::Eat(ItemKind::PreparedBreakfast));
            tick(replay, id, 7);
            assert!(replay.agent_needs(id).hunger >= 80);
            assert_eq!(
                replay.agent_bag_item_count(id, ItemKind::PreparedBreakfast),
                1
            );
            tick(replay, id, 2);
            assert!(replay.agent_needs(id).hunger < 36);
            assert_eq!(
                replay.agent_bag_item_count(id, ItemKind::PreparedBreakfast),
                0
            );
            assert!(replay.agent_fixture_use(id).is_none());
            let events = replay
                .drain_interaction_fx()
                .filter(|e| e.actor == id)
                .inspect(|e| assert!(e.settled_service))
                .map(|e| (e.verb, e.item, e.pos))
                .collect::<Vec<_>>();
            assert_eq!(
                events,
                [
                    (InteractionVerb::Cook, Some(ItemKind::Egg), stove),
                    (
                        InteractionVerb::ConsumeEat,
                        Some(ItemKind::PreparedBreakfast),
                        chair
                    ),
                ]
            );
        }
        tick(&mut w, id, 3);
        steps += walk(&mut w, id, chair);
        assert_eq!(w.agent_bag_item_count(id, ItemKind::Egg), before + 1);
        assert_eq!(w.agent_bag_item_count(id, ItemKind::PreparedBreakfast), 0);
        assert!(w.agent_fixture_use(id).is_none());
        eprintln!(
            "breakfast {seed} {role:?} L{} {steps} steps including replays",
            home.level
        );
    }
    assert!(types.len() >= 2 && floors.len() >= 2 && floors.iter().any(|&l| l > 0));
}

#[test]
fn recipes_reject_raw_dinner_condiments_lost_claims_and_unavailable_services() {
    let mut w = Sandbox::new(42);
    let actor = w.ensure_player_agent();
    let here = w.agent_position(actor);
    let station = |w: &mut Sandbox, kind| {
        w.ai_affordances_mut().clear();
        w.ai_affordances_mut()
            .register(kind, here, here.point, false, false, 110, 1);
    };
    let item = |w: &Sandbox, i| w.agent_bag_item_count(actor, i);
    let denied = |w: &mut Sandbox| {
        let prompt = w.usable_fixture_for(actor).expect("installed");
        assert!(!w.start_fixture_action(actor, prompt).accepted);
        assert!(w.agent_fixture_use(actor).is_none());
    };
    let plate = ItemKind::PreparedBreakfast;
    station(&mut w, AffordanceKind::Stove);
    for i in [ItemKind::OliveOil, ItemKind::Soap] {
        w.agents.add_bag_item(actor, i, 1);
        denied(&mut w);
        assert!(
            w.start_agent_atomic(actor, AtomicKind::Kitchen(MealTask::Cook(i)))
                .is_err()
        );
    }
    w.agents.add_bag_item(actor, ItemKind::PastaPack, 1);
    w.set_district_water(None, false);
    denied(&mut w);
    w.set_district_water(None, true);
    begin(&mut w, actor, MealTask::Cook(ItemKind::PastaPack));
    tick(&mut w, actor, 6);
    station(&mut w, AffordanceKind::DiningChair);
    tick(&mut w, actor, 2);
    assert!(w.agent_fixture_use(actor).is_none());
    assert_eq!(item(&w, plate), 0);
    assert_eq!(item(&w, ItemKind::PastaPack), 1);
    denied(&mut w);
    for action in [AtomicKind::EatMeal, AtomicKind::LunchBreak] {
        assert!(
            w.start_agent_atomic(actor, action).is_err(),
            "raw dinner or condiment"
        );
    }
    assert_eq!(item(&w, ItemKind::OliveOil), 1);
    assert_eq!(item(&w, ItemKind::PastaPack), 1);
    station(&mut w, AffordanceKind::Stove);
    let pasta = w.usable_fixture_for(actor).expect("pasta");
    w.agents.add_bag_item(actor, ItemKind::Egg, 1);
    assert!(!w.start_fixture_action(actor, pasta).accepted);
    begin(&mut w, actor, MealTask::Cook(ItemKind::Egg));
    assert_eq!(w.remove_agent_bag_item(actor, ItemKind::Egg, 1), 1);
    tick(&mut w, actor, 8);
    assert_eq!(item(&w, plate), 0);
    station(&mut w, AffordanceKind::Toaster);
    denied(&mut w);
    w.agents.add_bag_item(actor, ItemKind::Bread, 1);
    begin(&mut w, actor, MealTask::Toast);
    tick(&mut w, actor, 4);
    assert_eq!((item(&w, ItemKind::Bread), item(&w, plate)), (0, 1));
    station(&mut w, AffordanceKind::CoffeeMachine);
    w.agents.add_bag_item(actor, ItemKind::CoffeeGrounds, 1);
    denied(&mut w);
    w.agents.add_bag_item(actor, ItemKind::StonewareMug, 1);
    begin(&mut w, actor, MealTask::Brew);
    w.set_district_power(None, false);
    tick(&mut w, actor, 1);
    assert_eq!(item(&w, ItemKind::CoffeeGrounds), 1);
    w.set_district_power(None, true);
    begin(&mut w, actor, MealTask::Brew);
    tick(&mut w, actor, 4);
    assert_eq!(item(&w, ItemKind::BrewedCoffee), 1);
    assert_eq!(item(&w, ItemKind::CoffeeGrounds), 0);
    assert_eq!(item(&w, ItemKind::StonewareMug), 1);
    station(&mut w, AffordanceKind::HeatSource);
    let heater = w.usable_fixture_for(actor).expect("heater");
    assert_eq!(heater.kind, PlayerFixtureActionKind::Heater);
    assert!(w.start_player_fixture_action(heater).accepted);
    tick(&mut w, actor, 6);
    assert_eq!(item(&w, plate), 1);
    assert_eq!(w.drain_interaction_fx().count(), 2);
}

fn select_kitchen_control(w: &mut Sandbox, task: MealTask, at: StoreyPosition) -> usize {
    select(w, at, |world, prompt| {
        world.player_meal_task(prompt) == Some(task)
    })
}

#[test]
fn player_walks_to_a_fitted_kitchen_and_retains_one_working_space_across_reloads() {
    let mut shared = false;
    let mut split = false;
    for (version, seed) in [(300, 42), (215, 573114), (300, 99173)] {
        let mut w = Sandbox::new_region_version(seed, version).expect("district");
        w.set_clock_minute_of_day(7 * 60);
        w.populate_regional_living_world(96);
        let (id, home, fridge, stove, blocked) = w
            .households()
            .iter()
            .filter_map(|h| {
                let id = h.members.first()?.agent;
                let installed = |kind| {
                    w.home_services(id, kind)
                        .find_map(|a| Some((a.at, a.standing()?)))
                };
                let fridge = installed(AffordanceKind::Fridge)?;
                let stove = installed(AffordanceKind::Stove)?;
                let other = w
                    .ai_affordances()
                    .affordances_in_building(h.building)
                    .find(|a| a.kind != AffordanceKind::Fridge && a.standing() == Some(fridge.1))
                    .map(|a| a.id);
                (h.home.level > 0
                    && w.building_has_power(h.building)
                    && w.economy.spoilage.site_qty(h.home.point, ItemKind::Egg) > 0)
                    .then_some((id, h.home, fridge, stove, other))
            })
            .max_by_key(|(_, h, f, s, _)| ((f.0 == s.0) != shared, h.level))
            .expect("leased upper kitchen");
        shared |= fridge.0 == stove.0;
        split |= fridge.0 != stove.0;
        let neighbor = w
            .households()
            .iter()
            .find(|h| h.home != home)
            .expect("a different household")
            .members[0]
            .agent;
        w.set_active_protagonist(id).expect("resident");
        let mut steps = walk(&mut w, id, fridge.1);
        let collect = MealTask::Collect(ItemKind::Egg);
        let initial = w.economy.spoilage.site_qty(home.point, ItemKind::Egg);
        let mut turns = select_kitchen_control(&mut w, collect, fridge.0);
        if blocked.is_some() {
            w.cycle_player_fixture()
                .expect("another service at this cabinet");
            turns += 1 + select_kitchen_control(&mut w, collect, fridge.0);
        }
        assert_eq!(begin(&mut w, id, collect), fridge.0);
        tick(&mut w, id, 1);
        for mut resumed in [
            w.restore_matching_json(&w.to_json().expect("save JSON"))
                .expect("restore JSON"),
            w.restore_matching_binary(&w.to_binary().expect("save binary"))
                .expect("restore binary"),
        ] {
            assert_eq!(resumed.agent_position(id), fridge.1);
            assert_eq!(
                resumed.agent_fixture_use(id).expect("resumed drawer").at,
                fridge.0
            );
            if let Some(key) = blocked {
                assert!(!resumed.claim_affordance(neighbor, key, 1000));
            }
            tick(&mut resumed, id, 2);
            assert_eq!(
                resumed.economy.spoilage.site_qty(home.point, ItemKind::Egg),
                initial - 1
            );
            assert_eq!(resumed.agent_bag_item_count(id, ItemKind::Egg), 1);
            steps += walk(&mut resumed, id, stove.1);
            let cook = MealTask::Cook(ItemKind::Egg);
            turns += select_kitchen_control(&mut resumed, cook, stove.0);
            assert_eq!(begin(&mut resumed, id, cook), stove.0);
            tick(&mut resumed, id, 8);
            assert_eq!(resumed.agent_bag_item_count(id, ItemKind::Egg), 0);
            assert_eq!(
                resumed.agent_bag_item_count(id, ItemKind::PreparedBreakfast),
                1
            );
        }
        eprintln!(
            "controls v{version} {seed} L{} joined {} {steps} steps {turns} turns including replays",
            home.level,
            fridge.0 == stove.0
        );
    }
    assert!(shared && split);
}

#[test]
fn ordinary_mornings_reach_installed_food_services_with_real_ingredients() {
    use crate::WORLD_TICK;
    for (version, seed) in [
        (400, 42),
        (400, 573114),
        (400, 99173),
        (300, 42),
        (300, 573114),
        (300, 99173),
        (215, 42),
    ] {
        let region = RegionalWorld::load_or_build_cached(seed, version).expect("region");
        let start = if version == 400 {
            region.non_grid_start_point()
        } else {
            region.spawn()
        };
        let mut w = Sandbox::from_region_at(region, start).expect("town");
        w.set_clock_minute_of_day(6 * 60 + 15);
        w.populate_regional_living_world(96);
        let ids: Vec<_> = w
            .households()
            .iter()
            .flat_map(|h| h.members.iter().map(|m| m.agent))
            .collect();
        let mut progress = FxHashMap::<AgentId, u8>::default();
        let mut servings = 0;
        let mut levels = std::collections::BTreeSet::new();
        for _ in 0..220 {
            w.advance_time(WORLD_TICK);
            let mut busy = std::collections::BTreeSet::new();
            for &id in &ids {
                let Some(AtomicKind::Kitchen(task)) = w
                    .agent_routine(id)
                    .and_then(|s| s.active_atomic.as_ref())
                    .map(|a| a.kind)
                else {
                    continue;
                };
                let binding = w.agent_fixture_use(id).expect("reachable service");
                assert_eq!(binding.service, task.service());
                assert_eq!(w.fixture_users(binding.site, binding.at).count(), 1);
                assert!(w.resident_at_home(id, w.agent_position(id)));
                if version != 400 {
                    let post = w
                        .ai_affordances()
                        .at_position(binding.at)
                        .find(|a| a.kind == binding.service)
                        .expect("advertised meal service");
                    let stand = post.standing().expect("physical working side");
                    assert_eq!(stand, w.agent_position(id));
                    if matches!(task, MealTask::Eat(_)) {
                        if let Some(table) = post.support {
                            let chair = post.at.point;
                            assert!(chair.x.abs_diff(table.x) + chair.y.abs_diff(table.y) <= 1);
                        } else {
                            assert!(post.uses_lap_tray());
                            // The sofa is solid. Its approach, like a
                            // hob's working side, belongs to the lease.
                            assert_eq!(w.home_side(id, post), Some(stand));
                            assert_eq!(w.household_of(id).map(|h| h.building), Some(post.building));
                            assert!(crate::cardinal_neighbors(stand.point, post.at.point));
                        }
                    }
                    assert!(
                        busy.insert(stand),
                        "two people at one working side on {stand:?}"
                    );
                    levels.insert(stand.level);
                }
                *progress.entry(id).or_default() |= match task {
                    MealTask::Collect(_) => 1,
                    MealTask::Cook(_) | MealTask::Toast => 2,
                    MealTask::Eat(_) => 4,
                    MealTask::Brew => 8,
                };
            }
            for e in w.drain_interaction_fx() {
                if e.verb == InteractionVerb::ConsumeEat
                    && e.item == Some(ItemKind::PreparedBreakfast)
                    && progress.get(&e.actor).is_some_and(|v| v & 6 == 6)
                {
                    servings += 1;
                }
            }
        }
        let counts: Vec<_> = [1, 2, 4, 7]
            .map(|mask| progress.values().filter(|&&x| x & mask == mask).count())
            .into();
        eprintln!(
            "breakfast v{version} {seed} floors {levels:?} collect/cook/eat/chain {counts:?} served {servings}"
        );
        assert!(servings > 0 && counts[3] > 0);
    }
}

#[test]
fn diners_own_their_servings_and_release_separate_chairs_at_one_table() {
    for (version, seed) in [(300, 573114), (215, 42), (300, 731)] {
        let region = RegionalWorld::load_or_build_cached(seed, version).expect("region");
        let start = region.spawn();
        let mut w = Sandbox::from_region_at(region, start).expect("neighbourhood");
        w.set_clock_minute_of_day(7 * 60);
        w.populate_regional_living_world(512);
        let (site, diners) = w
            .households()
            .iter()
            .find_map(|h| {
                let first = h.members.first()?.agent;
                let second = h.members.get(1)?.agent;
                let (seat, from) = w.home_service(first, AffordanceKind::DiningChair)?;
                let table = seat.support?;
                w.ai_affordances()
                    .affordances_in_building(h.building)
                    .find_map(|other| {
                        let side = other.standing()?;
                        (other.support == Some(table)
                            && other.at.level == seat.at.level
                            && other.id != seat.id
                            && side != from
                            && w.resident_at_home(second, side))
                        .then_some((
                            h.building,
                            [(first, seat.at, from), (second, other.at, side)],
                        ))
                    })
            })
            .expect("a shared table in an occupied home");
        let [(player, left, _), (guest, right, _)] = diners;
        w.set_active_protagonist(player).expect("household member");
        let meal = ItemKind::PreparedBreakfast;
        // Both people already have their own portion. Walk each to a
        // different chair and order the meal through its actual prompt.
        for (id, chair, side) in diners {
            assert!(w.add_agent_bag_item(id, meal, 1));
            walk(&mut w, id, side);
            assert_eq!(begin(&mut w, id, MealTask::Eat(meal)), chair);
        }
        assert_eq!(
            w.fixture_users(site, left)
                .map(|u| u.actor)
                .collect::<Vec<_>>(),
            [player]
        );
        assert_eq!(
            w.fixture_users(site, right)
                .map(|u| u.actor)
                .collect::<Vec<_>>(),
            [guest]
        );
        let mut replay = w
            .restore_matching_binary(&w.to_binary().expect("meal"))
            .expect("resume both");
        assert!(replay.abort_agent_atomic(player, true));
        assert_eq!(replay.fixture_users(site, left).count(), 0);
        let serving = replay.agent_fixture_use(guest).expect("other diner");
        assert_eq!(serving.at, right);
        tick(&mut replay, guest, usize::from(serving.remaining_ticks));
        assert_eq!(replay.agent_bag_item_count(guest, meal), 0);
        assert_eq!(replay.agent_bag_item_count(player, meal), 1);
        assert_eq!(replay.fixture_users(site, right).count(), 0);
    }
}

#[test]
fn conflicting_needs_do_not_restart_the_same_meal_on_every_tick() {
    use crate::{WORLD_TICK, needs::NeedsPacked};
    let mut storeys = std::collections::BTreeSet::new();
    for (version, seed) in [(300, 42), (215, 99173), (400, 573114)] {
        let map = RegionalWorld::load_or_build_cached(seed, version).expect("region");
        let start = if version == 400 {
            map.non_grid_start_point()
        } else {
            map.spawn()
        };
        let mut w = Sandbox::from_region_at(map, start).expect("district");
        // No shop or dispatch is needed to cook the food already at home.
        w.set_clock_minute_of_day(23 * 60);
        w.populate_regional_living_world(128);
        let (id, family) = w
            .households()
            .iter()
            .flat_map(|h| h.members.iter().map(move |m| (h, m.agent)))
            .filter_map(|(h, id)| {
                let here = w.agent_position(id);
                (!w.is_active_protagonist(id)
                    && w.resident_at_home(id, here)
                    && w.can_prepare_delivery(id, ItemKind::Egg)
                    && w.home_service(id, AffordanceKind::Vanity).is_some()
                    && w.building_has_water(h.building))
                .then_some((id, h))
            })
            .max_by_key(|(_, h)| {
                (
                    !storeys.contains(&h.home.level),
                    h.home.level,
                    std::cmp::Reverse(h.members.len()),
                )
            })
            .map(|(id, h)| (id, h.clone()))
            .unwrap_or_else(|| panic!("{version}/{seed} resident with a usable kitchen and tap"));
        // Hold competition for this last egg constant, including where
        // the district has no single-person households.
        for member in &family.members {
            w.agents.set_needs(member.agent, NeedsPacked::default());
        }
        let pantry = family.home;
        storeys.insert(pantry.level);
        for item in ItemKind::meal_items().chain([
            ItemKind::WaterMeasure,
            ItemKind::Tea,
            ItemKind::OrangeJuice,
        ]) {
            w.agents.remove_bag_item(id, item, u16::MAX);
            w.economy
                .spoilage
                .consume_from_site(pantry.point, item, u16::MAX);
        }
        w.economy
            .spoilage
            .seed_site_item(pantry.point, ItemKind::Egg, 1, true);
        w.agents.set_drives(id, CharacterDrivesPacked::default());
        w.agents.set_needs(
            id,
            NeedsPacked {
                hunger: 89,
                thirst: 91,
                ..Default::default()
            },
        );
        let before = w.agents.get_warm(id).expect("resident").meals;
        let mut used = Vec::new();
        let mut settled = false;
        for _ in 0..130 {
            w.advance_time(WORLD_TICK);
            if let Some(binding) = w.agent_fixture_use(id) {
                let action = binding.activity;
                if used.last() != Some(&action) {
                    used.push(action);
                }
            }
            let n = w.agents.needs_of(id);
            if n.hunger < 75 && n.thirst < 75 {
                settled = true;
                break;
            }
        }
        let n = w.agents.needs_of(id);
        assert!(
            settled,
            "{version}/{seed} floor {} {id:?} {n:?} {used:?}",
            pantry.level
        );
        assert!(used.contains(&AtomicKind::DrinkWater), "{id:?} {used:?}");
        assert_eq!(
            used.into_iter()
                .filter_map(|a| match a {
                    AtomicKind::Kitchen(task) => Some(task),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            [
                MealTask::Collect(ItemKind::Egg),
                MealTask::Cook(ItemKind::Egg),
                MealTask::Eat(ItemKind::PreparedBreakfast),
            ]
        );
        assert_eq!(w.agents.get_warm(id).expect("resident").meals, before + 1);
        assert_eq!(w.economy.spoilage.site_qty(pantry.point, ItemKind::Egg), 0);
        assert_eq!(w.agent_bag_item_count(id, ItemKind::Egg), 0);
        assert_eq!(w.agent_bag_item_count(id, ItemKind::PreparedBreakfast), 0);
    }
    assert!(storeys.len() > 1);
}
