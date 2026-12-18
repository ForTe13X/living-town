//! Comprehensive integration test suite for Track 1 Continuous Content & Gameplay Expansion:
//! - Multi-week (28-day) housing, rent/mortgage, arrears grace/recovery, foreclosure & 4-tier career ladder
//! - 30 structured NPC quest templates across 6 civic domains -> 50+ distinct deterministic quests,
//!   prerequisite chains, and strict zero-double-apply conservation invariants
//! - Winter cold-snap, summer heatwave, supply-shortage survival loop with shelter/hearth & mutual-aid mitigation
//! - Deterministic 3-to-5 turn branching NPC dialogue, relationship memory, and zero-fabrication provenance audit
//! - Legacy v48 JSON backwards compatibility and full `SLSAVE01` binary round-trip persistence

use std::collections::BTreeSet;

use sandbox_world::Sandbox;
use sandbox_world::agents::AgentId;
use sandbox_world::ai::social_acting::{
    DialogueChoiceKind, DialogueProvenance, DialogueStage, DialogueWorldContext,
    MultiTurnDialogueSession, WorldFactKind, verify_dialogue_provenance_integrity,
};
use sandbox_world::ai::traits::Traits;
use sandbox_world::economy::accounts::AccountId;
use sandbox_world::gameplay_loop::{
    CareerTier, GameplayLoopState, HazardKind, HazardSeverity, HousingStanding, HousingTenure,
    HousingTier, QuestDomain, QuestError, QuestObjectiveKind, QuestStatus, TICKS_PER_GAMEPLAY_DAY,
    generate_deterministic_quest_slate, quest_template_catalog,
};
use sandbox_world::inhabitants::Temperament;
use sandbox_world::memory::{EpisodicMemory, MemoryKind, MemoryRing};
use sandbox_world::needs::NeedsPacked;
use sandbox_world::relations::{RoleBond, SocialLedger};
use sandbox_world::stock::ItemKind;
use worldgen::Point;
use worldgen::storeys::StoreyPosition;

fn assert_exact_conservation(world: &Sandbox, context: &str) {
    assert_eq!(
        world.economy().accounts.sum_all_balances(),
        world.economy().accounts.total_cents_issued,
        "AccountLedger cent conservation violated during {context}"
    );
    assert!(
        world.economy().spoilage.check_item_conservation().is_ok(),
        "SpoilageLedger item conservation violated during {context}: {:?}",
        world.economy().spoilage.check_item_conservation()
    );
}

fn stock_for_quest_objective(world: &mut Sandbox, shop: Point, obj: QuestObjectiveKind) {
    let player_site = world.player();
    let ensure_buy = |w: &mut Sandbox, item: ItemKind, qty: u16| {
        let have = w.economy().spoilage.site_qty(player_site, item);
        if have < qty {
            let need = qty - have;
            let shop_have = w.economy().spoilage.site_qty(shop, item);
            if shop_have < need {
                w.economy_mut()
                    .spoilage
                    .record_produced(shop, item, need - shop_have + 4, false);
            }
            let _ = w.player_buy_item(shop, item, need);
        }
    };
    match obj {
        QuestObjectiveKind::DeliverItem { item, qty } => ensure_buy(world, item, qty),
        QuestObjectiveKind::CookAndShareMeals {
            ingredient,
            meals_required,
            ..
        } => ensure_buy(world, ingredient, meals_required),
        QuestObjectiveKind::MedicalCareAid {
            requires_bandage, ..
        } => {
            if requires_bandage {
                ensure_buy(world, ItemKind::Bandage, 1);
            }
        }
        QuestObjectiveKind::CraftAndDeliver {
            input_item, qty, ..
        } => ensure_buy(world, input_item, qty),
        QuestObjectiveKind::HostCulturalSalon {
            refreshment, qty, ..
        } => ensure_buy(world, refreshment, qty),
        QuestObjectiveKind::RuralCaravanTrade {
            export_item, qty, ..
        } => ensure_buy(world, export_item, qty),
        QuestObjectiveKind::ResolveSupplyShock { .. } => {
            let _ = world.player_trigger_or_resolve_supply_shock(shop, false);
        }
    }
}

#[test]
fn multi_week_28_day_career_housing_and_mortgage_lifecycle_conserves_every_cent() {
    let mut world = Sandbox::new(42);
    world.populate_regional_living_world(64);
    let shop = world.ensure_playable_town_loop_seeded();
    world.seed_expanded_market_stock(shop);

    assert_eq!(world.career_tier(), CareerTier::Apprentice);
    assert_eq!(world.gameplay_loop().housing.tier, HousingTier::SharedRoom);
    assert_eq!(world.gameplay_loop().housing.tenure, HousingTenure::Rented);

    // Populate a deep quest board spanning 60 quests across all 6 civic domains.
    let added = world.populate_quest_board(60);
    assert_eq!(added, 60);

    // Simulate 28 full calendar days (4 full weeks) of active play, promotions, and housing upgrades.
    let mut weekly_settlements = 0u32;
    let mut leased_studio = false;
    let mut mortgaged_townhouse = false;
    let mut completed_quests = 0u32;

    for day in 1..=28u32 {
        // Keep a healthy stream of playable commissions completing across the 4 weeks.
        let candidates: Vec<(u32, QuestObjectiveKind)> = world
            .gameplay_loop()
            .quests
            .iter()
            .filter(|q| {
                q.status == QuestStatus::Available
                    && q.min_career_tier <= world.career_tier()
                    && q.prerequisite_template
                        .as_ref()
                        .is_none_or(|p| world.gameplay_loop().completed_quest_templates.contains(p))
            })
            .take(2)
            .map(|q| (q.quest_id, q.objective))
            .collect();

        for (qid, obj) in candidates {
            if world.accept_quest(qid).is_ok() {
                stock_for_quest_objective(&mut world, shop, obj);
                if world.complete_quest(qid).is_ok() {
                    completed_quests += 1;
                }
            }
        }

        // Refresh board periodically so fresh multi-day commissions rotate across all 4 weeks.
        if day % 3 == 0 {
            let _ = world.populate_quest_board(15);
        }

        // Week 1 upgrade: lease a StudioFlat once player can comfortably cover deposit.
        if !leased_studio
            && day >= 4
            && world.player_cents() >= HousingTier::StudioFlat.weekly_rent_cents() * 3
        {
            let dep = world
                .player_lease_housing(HousingTier::StudioFlat)
                .expect("lease StudioFlat");
            assert_eq!(dep, HousingTier::StudioFlat.weekly_rent_cents());
            assert_eq!(world.gameplay_loop().housing.tier, HousingTier::StudioFlat);
            leased_studio = true;
        }

        // Week 2-3 upgrade: open a Townhouse mortgage once savings exceed down payment + buffer.
        if leased_studio
            && !mortgaged_townhouse
            && day >= 12
            && world.player_cents() >= HousingTier::Townhouse.down_payment_cents() + 8_000
        {
            let down = world
                .player_take_mortgage(HousingTier::Townhouse)
                .expect("open Townhouse mortgage");
            assert_eq!(down, HousingTier::Townhouse.down_payment_cents());
            assert_eq!(world.gameplay_loop().housing.tier, HousingTier::Townhouse);
            assert_eq!(
                world.gameplay_loop().housing.tenure,
                HousingTenure::Mortgaged
            );
            assert!(world.gameplay_loop().housing.mortgage_principal_cents > 0);
            mortgaged_townhouse = true;
        }

        let summary = world.advance_gameplay_day(14);
        assert_eq!(summary.days_elapsed, day);
        if let Some(week) = summary.weekly_settlement {
            weekly_settlements += 1;
            assert!(week.stipend_paid_cents > 0);
            assert_eq!(week.week_number, weekly_settlements);
        }
        assert_exact_conservation(&world, &format!("28-day lifecycle day {day}"));
    }

    assert_eq!(
        weekly_settlements, 4,
        "28 days must execute exactly 4 weekly settlements"
    );
    assert_eq!(world.gameplay_loop().current_week, 4);
    assert!(
        leased_studio,
        "player should upgrade to StudioFlat during month"
    );
    assert!(
        mortgaged_townhouse,
        "player should acquire Townhouse mortgage during month"
    );
    assert!(
        completed_quests >= 18,
        "expected >= 18 completed quests, got {completed_quests}"
    );
    assert_eq!(
        world.career_tier(),
        CareerTier::CivicSteward,
        "player completing 18+ quests across 28 days should climb Apprentice -> CivicSteward"
    );
    assert!(world.gameplay_loop().career.promotions_earned >= 3);
    assert!(world.gameplay_loop().career.total_stipends_cents > 0);
    assert!(
        world.gameplay_loop().housing.equity_cents > HousingTier::Townhouse.down_payment_cents()
    );

    // Pay off remaining Townhouse mortgage principal voluntarily -> OwnedOutright!
    let rem_principal = world.gameplay_loop().housing.mortgage_principal_cents;
    if world.player_cents() < rem_principal {
        let gap = rem_principal - world.player_cents() + 5_000;
        world
            .economy_mut()
            .accounts
            .transfer(AccountId::Municipality, AccountId::Player, gap)
            .expect("civic grant for payoff test");
    }
    let paid = world
        .player_pay_extra_mortgage_principal(rem_principal)
        .expect("extra mortgage principal payoff");
    assert_eq!(paid, rem_principal);
    assert_eq!(
        world.gameplay_loop().housing.tenure,
        HousingTenure::OwnedOutright
    );
    assert_eq!(world.gameplay_loop().housing.mortgage_principal_cents, 0);

    // Upgrade to AtelierLoft mortgage to prove all 4 housing tiers work end-to-end.
    if world.player_cents() < HousingTier::AtelierLoft.down_payment_cents() {
        let gap = HousingTier::AtelierLoft.down_payment_cents() - world.player_cents() + 5_000;
        world
            .economy_mut()
            .accounts
            .transfer(AccountId::Municipality, AccountId::Player, gap)
            .expect("grant for AtelierLoft test");
    }
    world
        .player_take_mortgage(HousingTier::AtelierLoft)
        .expect("AtelierLoft mortgage");
    assert_eq!(world.gameplay_loop().housing.tier, HousingTier::AtelierLoft);
    assert_exact_conservation(&world, "AtelierLoft mortgage & payoff");
}

#[test]
fn housing_arrears_grace_recovery_and_eviction_downgrade_are_conservation_exact() {
    // Part A: Grace warning -> Final notice -> Arrears recovery back to Current.
    let mut world = Sandbox::new(77);
    let _shop = world.ensure_playable_town_loop_seeded();
    world
        .player_lease_housing(HousingTier::StudioFlat)
        .expect("lease StudioFlat");

    // Drain player cash into bank deposit so weekly rent cannot be auto-paid.
    let bal = world.player_cents();
    world
        .economy_mut()
        .accounts
        .transfer(AccountId::Player, AccountId::BankReserve, bal)
        .expect("park cash in bank");
    assert_eq!(world.player_cents(), 0);

    // Week 1 missed: stipend ($20) < StudioFlat rent ($34) -> GraceWarning.
    let w1 = world.process_weekly_housing_and_career();
    assert_eq!(w1.standing, HousingStanding::GraceWarning);
    assert_eq!(w1.housing_paid_cents, 0);
    assert!(w1.arrears_cents >= HousingTier::StudioFlat.weekly_rent_cents());

    // Drain stipend again so Week 2 also misses -> FinalNotice (+ late fee).
    let bal2 = world.player_cents();
    world
        .economy_mut()
        .accounts
        .transfer(AccountId::Player, AccountId::BankReserve, bal2)
        .expect("park stipend");
    let w2 = world.process_weekly_housing_and_career();
    assert_eq!(w2.standing, HousingStanding::FinalNotice);
    assert_eq!(world.gameplay_loop().housing.arrears_weeks, 2);

    // Recover during grace window by paying full arrears!
    let owed = world.gameplay_loop().housing.arrears_cents;
    world
        .economy_mut()
        .accounts
        .transfer(AccountId::BankReserve, AccountId::Player, owed + 1_000)
        .expect("withdraw savings");
    let recovered = world
        .player_pay_housing_arrears(owed)
        .expect("pay housing arrears");
    assert_eq!(recovered, owed);
    assert_eq!(
        world.gameplay_loop().housing.standing,
        HousingStanding::Current
    );
    assert_eq!(world.gameplay_loop().housing.arrears_cents, 0);
    assert_eq!(world.gameplay_loop().housing.arrears_weeks, 0);
    assert_eq!(world.gameplay_loop().housing.arrears_recoveries, 1);
    assert_exact_conservation(&world, "arrears recovery");

    // Part B: 3 consecutive missed weeks on mortgaged Townhouse triggers foreclosure downgrade + conserved equity refund.
    let mut foreclose = Sandbox::new(88);
    let _shop2 = foreclose.ensure_playable_town_loop_seeded();
    foreclose
        .player_take_mortgage(HousingTier::Townhouse)
        .expect("take Townhouse mortgage");
    for _ in 0..3 {
        let cash = foreclose.player_cents();
        if cash > 0 {
            foreclose
                .economy_mut()
                .accounts
                .transfer(AccountId::Player, AccountId::BankReserve, cash)
                .expect("drain cash");
        }
        let _ = foreclose.process_weekly_housing_and_career();
    }
    assert_eq!(
        foreclose.gameplay_loop().housing.tier,
        HousingTier::StudioFlat,
        "Townhouse foreclosure must downgrade one tier to StudioFlat"
    );
    assert_eq!(
        foreclose.gameplay_loop().housing.standing,
        HousingStanding::EvictedDowngraded
    );
    assert_eq!(foreclose.gameplay_loop().housing.eviction_count, 1);
    assert_eq!(
        foreclose.gameplay_loop().housing.mortgage_principal_cents,
        0
    );
    assert_exact_conservation(&foreclose, "foreclosure equity refund");
}

#[test]
fn quest_engine_provides_50_plus_distinct_deterministic_quests_chains_and_zero_double_apply() {
    // 1. Verify >= 24 structured templates across all 6 civic domains.
    let catalog = quest_template_catalog();
    assert!(
        catalog.len() >= 24,
        "expected >= 24 structured templates, found {}",
        catalog.len()
    );
    for domain in QuestDomain::ALL {
        let count = catalog.iter().filter(|t| t.domain == domain).count();
        assert!(
            count >= 4,
            "domain {:?} should have >= 4 templates, found {count}",
            domain
        );
    }

    // 2. Verify deterministic 60-quest slate instantiation (>= 50 distinct playable multi-day quests).
    let anchor = Point::new(10, 12);
    let slate_a = generate_deterministic_quest_slate(1337, 60, anchor, 100, HazardKind::Clear);
    let slate_b = generate_deterministic_quest_slate(1337, 60, anchor, 100, HazardKind::Clear);
    assert_eq!(slate_a, slate_b, "quest generation must be deterministic");
    assert_eq!(slate_a.len(), 60);

    let unique_keys: BTreeSet<&str> = slate_a.iter().map(|q| q.instance_key.as_str()).collect();
    let unique_titles: BTreeSet<&str> = slate_a.iter().map(|q| q.title.as_str()).collect();
    let domains_seen: BTreeSet<QuestDomain> = slate_a.iter().map(|q| q.domain).collect();
    assert_eq!(unique_keys.len(), 60);
    assert!(
        unique_titles.len() >= 50,
        "expected >= 50 distinct quest titles, got {}",
        unique_titles.len()
    );
    assert_eq!(
        domains_seen.len(),
        6,
        "all 6 civic domains must be represented"
    );
    for q in &slate_a {
        assert!(
            q.deadline_tick >= q.issued_tick + 2 * TICKS_PER_GAMEPLAY_DAY,
            "every quest must have a multi-day deadline"
        );
        assert!(!q.reward_claimed);
        assert_eq!(q.status, QuestStatus::Available);
    }

    // 3. Test prerequisite gating, career gating, execution across all 6 domains, and ZERO double-apply!
    let mut world = Sandbox::new(1337);
    world.populate_regional_living_world(48);
    let shop = world.ensure_playable_town_loop_seeded();
    world.seed_expanded_market_stock(shop);
    world.populate_quest_board(60);

    // Stage-2 quest in hearth_guild chain must reject acceptance before Stage-1 completes.
    let stage2_id = world
        .gameplay_loop()
        .quests
        .iter()
        .find(|q| q.template_id == "cul_02_orchard_compote_table")
        .expect("cul_02 present")
        .quest_id;
    assert_eq!(
        world.accept_quest(stage2_id),
        Err(QuestError::PrerequisiteNotMet)
    );

    // SeniorArtisan quest must reject Apprentice.
    let senior_id = world
        .gameplay_loop()
        .quests
        .iter()
        .find(|q| q.min_career_tier == CareerTier::SeniorArtisan)
        .expect("senior quest present")
        .quest_id;
    assert_eq!(
        world.accept_quest(senior_id),
        Err(QuestError::CareerTierTooLow)
    );

    // Complete Stage-1 quest from EVERY ONE of the 6 domains!
    let stage1_templates = [
        "cul_01_morning_hearth_bread",
        "sup_01_depot_bread_dispatch",
        "med_01_neighborhood_first_aid",
        "crf_01_kiln_stoneware_mugs",
        "sal_01_tea_poetry_evening",
        "rur_01_orchard_apple_exchange",
    ];
    let mut completed_ids = Vec::new();
    let mut missing_item_rejects = 0u32;
    for tpl in stage1_templates {
        let (qid, obj) = world
            .gameplay_loop()
            .quests
            .iter()
            .find(|q| q.template_id == tpl)
            .map(|q| (q.quest_id, q.objective))
            .expect("stage1 template present");
        world.accept_quest(qid).expect("accept stage1 quest");

        // Verify atomic failure whenever player site lacks required items.
        let p_site = world.player();
        let lacks_items = match obj {
            QuestObjectiveKind::DeliverItem { item, qty } => {
                world.economy().spoilage.site_qty(p_site, item) < qty
            }
            QuestObjectiveKind::CookAndShareMeals {
                ingredient,
                meals_required,
                ..
            } => world.economy().spoilage.site_qty(p_site, ingredient) < meals_required,
            QuestObjectiveKind::MedicalCareAid {
                requires_bandage, ..
            } => {
                requires_bandage && world.economy().spoilage.site_qty(p_site, ItemKind::Bandage) < 1
            }
            QuestObjectiveKind::CraftAndDeliver {
                input_item, qty, ..
            } => world.economy().spoilage.site_qty(p_site, input_item) < qty,
            QuestObjectiveKind::HostCulturalSalon {
                refreshment, qty, ..
            } => world.economy().spoilage.site_qty(p_site, refreshment) < qty,
            QuestObjectiveKind::RuralCaravanTrade {
                export_item, qty, ..
            } => world.economy().spoilage.site_qty(p_site, export_item) < qty,
            QuestObjectiveKind::ResolveSupplyShock { .. } => false,
        };
        if lacks_items {
            let bal_pre = world.player_cents();
            assert_eq!(
                world.complete_quest(qid),
                Err(QuestError::MissingRequiredItems)
            );
            assert_eq!(world.player_cents(), bal_pre);
            missing_item_rejects += 1;
        }

        stock_for_quest_objective(&mut world, shop, obj);
        let outcome = world.complete_quest(qid).expect("complete stage1 quest");
        assert!(outcome.reward_cents > 0);
        assert!(outcome.reputation_gained > 0);
        completed_ids.push(qid);
        assert_exact_conservation(&world, &format!("after {tpl}"));
    }
    assert!(
        missing_item_rejects >= 4,
        "expected atomic MissingRequiredItems rejection on unstocked quests, got {missing_item_rejects}"
    );

    // All 6 domains recorded in career mastery!
    assert_eq!(world.gameplay_loop().career.domain_completions.len(), 6);

    // Now Stage-2 quest in hearth_guild chain MUST unlock and succeed!
    let stage2_obj = world
        .gameplay_loop()
        .quests
        .iter()
        .find(|q| q.quest_id == stage2_id)
        .expect("stage2 quest")
        .objective;
    world
        .accept_quest(stage2_id)
        .expect("stage2 unlocked after stage1");
    stock_for_quest_objective(&mut world, shop, stage2_obj);
    let _ = world
        .complete_quest(stage2_id)
        .expect("complete unlocked stage2");
    completed_ids.push(stage2_id);

    // ZERO DOUBLE-APPLY AUDIT: attempting to complete ANY completed quest a second time MUST fail
    // and leave cents, stock, reputation, and completed_commissions completely unchanged!
    let cents_before = world.player_cents();
    let rep_before = world.player_reputation_at(None);
    let completed_before = world.gameplay_loop().completed_commissions;
    let stock_before = world.economy().spoilage.current_site_totals();
    for qid in completed_ids {
        assert_eq!(world.complete_quest(qid), Err(QuestError::AlreadyCompleted));
    }
    assert_eq!(world.player_cents(), cents_before);
    assert_eq!(world.player_reputation_at(None), rep_before);
    assert_eq!(
        world.gameplay_loop().completed_commissions,
        completed_before
    );
    assert_eq!(world.economy().spoilage.current_site_totals(), stock_before);
    assert_exact_conservation(&world, "zero double-apply audit");
}

#[test]
fn winter_cold_snap_heatwave_and_mutual_aid_survival_mitigation() {
    // Compare Exposed vs. Sheltered + Hearth + Mutual Aid under Severe Winter Cold Snap.
    let mut exposed_world = Sandbox::new(505);
    exposed_world.populate_regional_living_world(32);
    let _shop_a = exposed_world.ensure_playable_town_loop_seeded();

    let mut sheltered_world = Sandbox::new(505);
    sheltered_world.populate_regional_living_world(32);
    let shop_b = sheltered_world.ensure_playable_town_loop_seeded();
    sheltered_world.seed_expanded_market_stock(shop_b);
    sheltered_world
        .player_take_mortgage(HousingTier::Townhouse)
        .expect("Townhouse shelter");

    // Trigger identical Severe 18-hour Winter Cold Snap in both worlds.
    let hz_a = exposed_world.trigger_weather_hazard(
        HazardKind::WinterColdSnap,
        HazardSeverity::Severe,
        18,
    );
    let hz_b = sheltered_world.trigger_weather_hazard(
        HazardKind::WinterColdSnap,
        HazardSeverity::Severe,
        18,
    );
    assert!(hz_a.price_pressure_bps > 12_000);
    assert_eq!(hz_a.price_pressure_bps, hz_b.price_pressure_bps);

    // Sheltered world buys Timber + Bread, lights hearth, and contributes mutual aid!
    let _ = sheltered_world.player_buy_item(shop_b, ItemKind::Timber, 1);
    let _ = sheltered_world.player_buy_item(shop_b, ItemKind::Bread, 2);
    let hearth = sheltered_world
        .stoke_hearth_and_shelter(Some(ItemKind::Timber))
        .expect("light hearth with timber");
    assert!(hearth.hearth_lit);
    assert!(hearth.hearth_fuel_hours >= 24);
    let aid = sheltered_world
        .contribute_mutual_aid(ItemKind::Bread, 2)
        .expect("contribute winter mutual aid");
    assert!(aid.mutual_aid_tier >= 1);
    assert!(aid.citizens_assisted >= 4);
    assert!(aid.price_pressure_bps < hz_b.price_pressure_bps);

    // Step 12 hours in both worlds.
    exposed_world.set_player_sheltered(false);
    let out_exposed = exposed_world.step_survival_hazard_hours(12);
    let out_sheltered = sheltered_world.step_survival_hazard_hours(12);

    assert!(
        out_exposed.cold_condition_active,
        "unsheltered player in severe winter cold snap must suffer COLD condition"
    );
    assert!(
        !out_sheltered.cold_condition_active,
        "sheltered player with lit hearth must avoid COLD condition"
    );
    assert!(
        out_sheltered.player_warmth_after >= out_exposed.player_warmth_after + 35,
        "hearth & Townhouse shelter must dramatically preserve warmth ({} vs {})",
        out_sheltered.player_warmth_after,
        out_exposed.player_warmth_after
    );
    assert!(
        out_sheltered.player_health_after > out_exposed.player_health_after,
        "sheltered player must maintain higher health ({} vs {})",
        out_sheltered.player_health_after,
        out_exposed.player_health_after
    );

    // Step final 6 hours so the 18h cold snap resolves cleanly.
    let fin = sheltered_world.step_survival_hazard_hours(6);
    assert!(fin.hazard_resolved);
    assert_eq!(fin.active_hazard, HazardKind::Clear);
    assert_eq!(sheltered_world.gameplay_loop().hazard.hazards_survived, 1);

    // Also verify Summer Heatwave shelter cools warmth & limits thirst compared to exposed.
    let _ = exposed_world.trigger_weather_hazard(
        HazardKind::SummerHeatwave,
        HazardSeverity::Severe,
        10,
    );
    exposed_world.set_player_sheltered(false);
    let heat_exposed = exposed_world.step_survival_hazard_hours(6);

    let _ = sheltered_world.trigger_weather_hazard(
        HazardKind::SummerHeatwave,
        HazardSeverity::Severe,
        10,
    );
    sheltered_world.set_player_sheltered(true);
    let heat_sheltered = sheltered_world.step_survival_hazard_hours(6);
    assert!(heat_sheltered.player_warmth_after < heat_exposed.player_warmth_after);
    assert!(heat_sheltered.player_thirst_after < heat_exposed.player_thirst_after);

    assert_exact_conservation(&exposed_world, "winter/summer exposed world");
    assert_exact_conservation(&sheltered_world, "winter/summer sheltered world");
}

#[test]
fn multi_turn_dialogue_branches_3_to_5_turns_remembers_history_and_never_fabricates() {
    let mut social = SocialLedger::default();
    social.record_pair(1, 9001, 100, RoleBond::Neighbor, 25, 20, 25);

    // Case 1: Empty MemoryRing -> AskLocalGossip MUST NOT fabricate any WitnessedMemory!
    let quiet_ctx = DialogueWorldContext {
        npc_stable_id: 9001,
        npc_name: "Elena Park".into(),
        player_stable_id: 1,
        tick: 500,
        player_career_tier: CareerTier::Apprentice,
        active_hazard: HazardKind::Clear,
        local_shortage_active: false,
        community_meals_shared: 0,
        shared_meals_with_npc: 0,
        player_reputation: 10,
        npc_needs: NeedsPacked::default(),
        npc_traits: Traits::default(),
        npc_temperament: Temperament::Steady,
    };

    // 3-turn clean exit branch (`Greeting -> InquiryGossip -> OutcomeMemory`).
    let mut session_3 = MultiTurnDialogueSession::start(quiet_ctx.clone(), None, &social, None);
    let t2 = session_3
        .choose(DialogueChoiceKind::AskLocalGossip, None, &social)
        .expect("turn 2 ask gossip");
    assert_eq!(t2.stage, DialogueStage::InquiryGossip);
    assert!(
        !t2.provenance
            .iter()
            .any(|p| matches!(p, DialogueProvenance::WitnessedMemory { .. })),
        "NPC with no MemoryRing must NEVER fabricate a WitnessedMemory claim"
    );
    assert!(
        !t2.npc_utterance.to_lowercase().contains("theft"),
        "NPC must not invent unseen theft: {}",
        t2.npc_utterance
    );
    let t3 = session_3
        .choose(DialogueChoiceKind::PoliteFarewell, None, &social)
        .expect("turn 3 farewell");
    assert_eq!(t3.stage, DialogueStage::OutcomeMemory);
    assert!(session_3.is_finished());
    assert_eq!(session_3.turn_count(), 3);
    assert!(verify_dialogue_provenance_integrity(&session_3, None));

    // Case 2: Seeded MemoryRing + CivicSteward + WinterColdSnap + Shared Meals -> full 5-turn arc!
    let mut ring = MemoryRing::new();
    ring.record(EpisodicMemory {
        tick: 480,
        place: StoreyPosition {
            point: Point::new(14, -6),
            level: 0,
        },
        subject_id: 777,
        kind: MemoryKind::WitnessedTheft,
        salience: 88,
        gossip_hops: 0,
    });
    let rich_ctx = DialogueWorldContext {
        player_career_tier: CareerTier::CivicSteward,
        active_hazard: HazardKind::WinterColdSnap,
        local_shortage_active: true,
        community_meals_shared: 4,
        shared_meals_with_npc: 1,
        player_reputation: 260,
        ..quiet_ctx
    };

    let run_5_turn = |prev_mem| {
        let mut s =
            MultiTurnDialogueSession::start(rich_ctx.clone(), Some(&ring), &social, prev_mem);
        assert!(s.history[0].npc_utterance.contains("Civic Steward"));
        assert!(s.history[0].npc_utterance.contains("cold snap"));
        let _ = s
            .choose(DialogueChoiceKind::AskLocalGossip, Some(&ring), &social)
            .expect("turn 2");
        assert!(s.history[1].provenance.iter().any(|p| matches!(
            p,
            DialogueProvenance::WitnessedMemory {
                kind: MemoryKind::WitnessedTheft,
                place_x: 14,
                place_y: -6,
                ..
            }
        )));
        let _ = s
            .choose(
                DialogueChoiceKind::OfferMutualAidOrMeal,
                Some(&ring),
                &social,
            )
            .expect("turn 3 offer");
        assert_eq!(s.stage, DialogueStage::OfferNegotiate);
        let _ = s
            .choose(
                DialogueChoiceKind::NegotiateBetterTerms,
                Some(&ring),
                &social,
            )
            .expect("turn 4 counter-negotiate");
        assert_eq!(s.stage, DialogueStage::CounterNegotiate);
        let _ = s
            .choose(
                DialogueChoiceKind::InvokeCivicStanding,
                Some(&ring),
                &social,
            )
            .expect("turn 5 outcome");
        assert_eq!(s.stage, DialogueStage::OutcomeMemory);
        assert_eq!(s.turn_count(), 5);
        s
    };

    let session_5a = run_5_turn(None);
    let session_5b = run_5_turn(None);
    assert_eq!(
        session_5a, session_5b,
        "5-turn dialogue must be 100% deterministic"
    );
    assert!(verify_dialogue_provenance_integrity(
        &session_5a,
        Some(&ring)
    ));
    assert!(
        !verify_dialogue_provenance_integrity(&session_5a, None),
        "provenance verifier must catch claims unsupported by an empty memory ring"
    );

    let outcome_5 = session_5a.outcome().expect("outcome present");
    assert_eq!(outcome_5.total_turns, 5);
    assert!(outcome_5.negotiated_discount_bps >= 800);
    assert_eq!(
        outcome_5.unlocked_quest_domain,
        Some(QuestDomain::SupplyShockLogistics)
    );
    assert_eq!(outcome_5.updated_memory.conversations_held, 1);
    assert_eq!(outcome_5.updated_memory.shared_meals_remembered, 1);
    assert_eq!(outcome_5.updated_memory.hazards_weathered_together, 1);

    // Follow-up conversation MUST remember the previous conversation & shared meal!
    let mut social_after = social.clone();
    outcome_5.apply_to_social_ledger(&mut social_after, 1, 505);
    let followup = MultiTurnDialogueSession::start(
        rich_ctx,
        Some(&ring),
        &social_after,
        Some(&outcome_5.updated_memory),
    );
    assert!(
        followup.history[0].npc_utterance.contains("warm meal"),
        "follow-up greeting must recall remembered shared meal: {}",
        followup.history[0].npc_utterance
    );
    assert!(followup.history[0].provenance.iter().any(|p| matches!(
        p,
        DialogueProvenance::DirectDialogueHistory {
            conversations_held: 1,
            shared_meals_remembered: 1
        }
    )));
    assert!(followup.history[0].provenance.iter().any(|p| matches!(
        p,
        DialogueProvenance::VerifiedWorldFact(WorldFactKind::PlayerCareerTier(
            CareerTier::CivicSteward
        ))
    )));
}

#[test]
fn serde_v48_backwards_compatibility_and_slsave01_full_round_trip() {
    // 1. Backwards compatibility: deserialize a legacy v48 GameplayLoopState JSON containing
    //    ONLY the original 9 fields (none of the new Track 1 fields).
    let legacy_v48_json = r#"{
        "active_commissions": [],
        "completed_commissions": 3,
        "meals_cooked": 2,
        "meals_shared": 2,
        "trades_executed": 4,
        "shocks_resolved": 1,
        "supply_shock_active": false,
        "next_commission_id": 3,
        "ledger": []
    }"#;
    let decoded: GameplayLoopState =
        serde_json::from_str(legacy_v48_json).expect("legacy v48 JSON must deserialize cleanly");
    assert_eq!(decoded.completed_commissions, 3);
    assert_eq!(decoded.housing.tier, HousingTier::SharedRoom);
    assert_eq!(decoded.career.tier, CareerTier::Apprentice);
    assert_eq!(decoded.hazard.active_hazard, HazardKind::Clear);
    assert!(decoded.quests.is_empty());
    assert!(decoded.npc_dialogue_memories.is_empty());

    // 2. Clean Sandbox remains `is_empty() == true` so fresh saves incur zero bloat.
    let fresh = Sandbox::new(99);
    assert!(fresh.gameplay_loop().is_empty());

    // 3. Full Track 1 state round-trips bit-for-bit through SLSAVE01 binary save/load!
    let mut world = Sandbox::new(2026);
    world.populate_regional_living_world(32);
    let shop = world.ensure_playable_town_loop_seeded();
    world.seed_expanded_market_stock(shop);
    world.populate_quest_board(54);
    world
        .player_take_mortgage(HousingTier::StudioFlat)
        .expect("StudioFlat mortgage");
    let _ = world.trigger_weather_hazard(HazardKind::WinterColdSnap, HazardSeverity::Advisory, 24);
    let _ = world.player_buy_item(shop, ItemKind::Timber, 1);
    let _ = world
        .stoke_hearth_and_shelter(Some(ItemKind::Timber))
        .expect("stoke hearth");

    // Conduct a 4-turn live NPC dialogue via Sandbox bridge & commit memory!
    let npc = AgentId(1);
    let mut dlg = world
        .start_npc_dialogue_session(npc)
        .expect("start live npc dialogue");
    let _ = dlg
        .choose(
            DialogueChoiceKind::WarmGreeting,
            None,
            &SocialLedger::default(),
        )
        .expect("turn 2");
    let _ = dlg
        .choose(
            DialogueChoiceKind::ProposeCommissionOrTrade,
            None,
            &SocialLedger::default(),
        )
        .expect("turn 3");
    let _ = dlg
        .choose(
            DialogueChoiceKind::AcceptProposedTerms,
            None,
            &SocialLedger::default(),
        )
        .expect("turn 4");
    assert_eq!(dlg.turn_count(), 4);
    let outcome = dlg.outcome().expect("4-turn outcome").clone();
    world.commit_npc_dialogue_outcome(&outcome);

    assert!(!world.gameplay_loop().is_empty());
    let expected_loop = world.gameplay_loop().clone();
    let expected_cents = world.player_cents();
    let expected_rep = world.player_reputation_at(None);

    let bytes = world.to_binary().expect("SLSAVE01 encode");
    let reloaded = Sandbox::from_binary(&bytes).expect("SLSAVE01 decode");
    assert_eq!(*reloaded.gameplay_loop(), expected_loop);
    assert_eq!(reloaded.player_cents(), expected_cents);
    assert_eq!(reloaded.player_reputation_at(None), expected_rep);
    assert_eq!(reloaded.gameplay_loop().quests.len(), 54);
    assert_eq!(
        reloaded.gameplay_loop().housing.tier,
        HousingTier::StudioFlat
    );
    assert_eq!(
        reloaded.gameplay_loop().hazard.active_hazard,
        HazardKind::WinterColdSnap
    );
    assert!(reloaded.gameplay_loop().hazard.hearth_lit);
    assert_eq!(reloaded.gameplay_loop().npc_dialogue_memories.len(), 1);
    assert_exact_conservation(&reloaded, "SLSAVE01 reloaded world");
}

#[test]
fn simulate_multi_week_full_arc_verification() {
    use sandbox_world::ai::social_acting::{
        compose_civic_crisis_or_freight_utterance, evaluate_dialogue_lipsync_facs_24,
    };
    use sandbox_world::gameplay_loop::{
        CivicCrisisKind, CivicCrisisStage, FreightCustodyStage,
        simulate_multi_week_full_arc_verification as run_full_arc,
    };

    let rep = run_full_arc(42);
    assert!(
        rep.passed,
        "simulate_multi_week_full_arc_verification failed: {rep:#?}"
    );
    assert!(
        rep.catalog_template_count >= 36,
        "expected >= 36 structured templates, got {}",
        rep.catalog_template_count
    );
    assert!(
        rep.distinct_templates_completed >= 36,
        "expected all >= 36 templates completed across 4-week live playtest, got {}",
        rep.distinct_templates_completed
    );
    assert!(
        rep.total_quests_completed >= 64,
        "expected >= 64 completed multi-day quests, got {}",
        rep.total_quests_completed
    );
    assert_eq!(rep.crises_resolved, 3);
    assert_eq!(rep.freight_contracts_delivered, 4);
    assert_eq!(rep.final_career_tier, CareerTier::CivicSteward);
    assert!(rep.cent_conservation_exact);
    assert!(rep.item_conservation_exact);
    assert!(rep.zero_double_apply_verified);
    assert!(rep.legacy_serde_default_compat);
    assert!(rep.slsave01_round_trip_exact);

    // Also verify conserved Farm -> Granary -> Depot -> RetailMerchant custody & crisis dialogue
    // on a real v300 regional world (`Sandbox::new_region_v2(42)`).
    let mut reg_world = Sandbox::new_region_v2(42).expect("v300 regional world");
    reg_world.populate_regional_living_world(32);
    let corridor = reg_world.seed_v300_regional_freight_corridor();
    let [farm, granary, depot, merchant] = corridor;
    assert_ne!(farm, granary);
    assert_ne!(granary, depot);
    assert_ne!(depot, merchant);

    let crisis =
        reg_world.start_civic_crisis_arc(CivicCrisisKind::RiverLeveeReinforcement, merchant);
    assert_eq!(crisis.stage, CivicCrisisStage::AlertMobilization);
    let contract = reg_world
        .dispatch_regional_freight_contract(ItemKind::Beans, 8, corridor)
        .expect("v300 freight contract");
    assert!(contract.conservation_holds());

    let line = compose_civic_crisis_or_freight_utterance(Some(&crisis), Some(&contract))
        .expect("fact-grounded crisis utterance");
    assert!(line.contains("river levee"));
    let facs = evaluate_dialogue_lipsync_facs_24(&line, 0.25);
    assert!(facs.iter().any(|&w| w > 0.10));

    for expected in [
        FreightCustodyStage::AtGranaryWarehouse,
        FreightCustodyStage::AtRegionalDepot,
        FreightCustodyStage::DeliveredToRetailMerchant,
    ] {
        let leg = reg_world
            .advance_regional_freight_leg(contract.contract_id)
            .expect("v300 freight leg");
        assert_eq!(leg.stage_after, expected);
        assert!(
            reg_world.gameplay_loop().freight_contracts[0].conservation_holds(),
            "freight contract unit conservation violated at {expected:?}"
        );
        assert_exact_conservation(&reg_world, "v300 regional freight custody step");
    }
}

#[test]
fn v52_coop_governance_municipal_elections_and_q013_4tier_sku_custody() {
    use sandbox_world::{
        FourTierSkuCustodyLedger, compose_coop_guild_or_election_utterance,
        evaluate_dialogue_lipsync_facs_24,
        gameplay_loop::{
            CoOpGuildKind, MunicipalOrdinanceKind,
            simulate_28day_coop_governance_and_pacing_verification,
        },
    };
    use worldgen::regional::RegionalWorld;

    let rep = simulate_28day_coop_governance_and_pacing_verification(42);
    assert!(rep.passed, "v52 28-day co-op governance failed: {rep:#?}");
    assert_eq!(rep.guilds_seeded, 3);
    assert_eq!(rep.elections_concluded, 4);
    assert_eq!(rep.distinct_ordinances_enacted, 3);
    assert!(rep.participating_households_max >= 12);
    assert!(rep.total_dividends_disbursed_cents > 0);
    assert!(rep.cent_conservation_exact);
    assert!(rep.item_conservation_exact);
    assert!(rep.zero_double_apply_verified);
    assert!(rep.pacing_bounds_verified);
    assert!(rep.legacy_serde_default_compat);
    assert!(rep.slsave01_round_trip_exact);

    // Provenanced NPC campaign utterance + lip-sync verification
    let mut world = Sandbox::new(42);
    world.populate_regional_living_world(32);
    let _ = world.seed_coop_guilds();
    let cyc = world.open_municipal_election_cycle();
    world
        .cast_player_municipal_ballot(cyc.election_id, MunicipalOrdinanceKind::WinterFuelMutualAid)
        .expect("cast ballot");
    let _ = world
        .tally_and_settle_municipal_election(cyc.election_id)
        .expect("tally election");
    let line = compose_coop_guild_or_election_utterance(
        world
            .gameplay_loop()
            .coop_guilds
            .get(&CoOpGuildKind::ArtisansBuildersGuild),
        world.gameplay_loop().election_cycles.first(),
        world.active_municipal_ordinance(),
    )
    .expect("provenanced election utterance");
    assert!(line.contains("ratified"));
    assert!([0.10_f32, 0.18, 0.34, 0.48].into_iter().any(|t| {
        evaluate_dialogue_lipsync_facs_24(&line, t)
            .iter()
            .any(|&w| w > 0.10)
    }));
    assert_exact_conservation(&world, "v52 co-op election settlement");

    // Q-013 24-town 4-tier conserved SKU custody verification
    let reg = RegionalWorld::new_v2(42).expect("v300 RegionalWorld::new_v2(42)");
    let q013 = reg.q013_default_town_sku_summary();
    assert_eq!(q013.towns_covered, 24);
    assert!(q013.distinct_stocked_skus_across_towns >= 1_152);
    assert!(q013.shared_sku_atlas_vram_mib <= 32.0);
    let mut custody = FourTierSkuCustodyLedger::from_regional_world(&reg);
    for day in 1..=7 {
        let audit = custody.step_24town_daily_conserved_cycle(day);
        assert!(audit.unit_conservation_exact);
        assert!(audit.cent_conservation_exact);
        assert_eq!(audit.axiom_leak_count, 0);
    }
}
