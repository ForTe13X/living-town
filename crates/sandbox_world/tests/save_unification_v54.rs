//! Integration tests for P0-4 save/restore unification (`SLSAVE01` + JSON),
//! `FourTierSkuCustodyLedger`, `DiningServiceLedger`, `CountyShardedAgentStore`,
//! `intertown_v53` diplomacy accessors, and honest `completion_metrics` probes.

use std::cmp::Reverse;

use sandbox_world::{
    CustodyAxiomError, DinerSeatInput, DiningCourseStage, DiningVenueKind, EmbargoCause,
    InterTownTradeTreatyKind, Sandbox, SeatedMultiCourseDiningSession, WorldSource,
    agents::AgentId,
    axiomatic_ontology::OntologicalAxiom,
    city_block_slice::{HardwareStreamingProfile, InteriorLruCache, RealCityBlockSlice},
    clock::{DEFAULT_WAKE_MINUTE, TimeScale},
    community::{CommunityGroup, CommunityGroupKind, GossipRumour},
    completion_metrics::evaluate_honest_project_completion,
    dining_v53::course_kitchen_item,
    economy::accounts::AccountId,
    fauna::AnimalSpecies,
    gameplay_loop::{CoOpGuildKind, QuestError},
    nav::VehicleKind,
    ownership::OwnershipZone,
    stock::ItemKind,
    tiers::{SimEvent, SimEventKind},
    urban_demographics::{DemographicProfile, HouseholdSubKind},
};
use worldgen::{
    CustodyTier, Point,
    regional::{REGION_GENERATOR_VERSION, RegionalWorld, WorldFeatures},
    storeys::StoreyPosition,
};

#[test]
fn p0_4_community_clock_and_living_world_round_trip_in_both_binary_and_json() {
    for seed in [42_u64, 731] {
        let mut world = Sandbox::new(seed);
        world.populate_regional_living_world(24);
        let shop = world.ensure_playable_town_loop_seeded();
        let _ = world.player_buy_item(shop, ItemKind::Bread, 1);

        // Non-default clock start minute & time scale
        world.set_clock_minute_of_day(1_133);
        world.set_time_scale(TimeScale::X16);

        // Community ledger state (`Sandbox::community`)
        let anchor = world.player();
        world.community.groups.push(CommunityGroup {
            id: 90_001 + seed,
            settlement_id: 7,
            kind: CommunityGroupKind::ReadingCircle,
            anchor,
            day_of_week: 2,
            start_minute: 18 * 60 + 30,
            member_stable_ids: vec![101, 102, 103],
            last_meeting_day: Some(12),
        });
        world.community.introduce_rumour(
            101,
            GossipRumour {
                id: 777,
                topic: "Harvest grain surplus at north granary".into(),
                origin: anchor,
                hops_left: 2,
                confidence_pct: 85,
            },
        );
        world.community.seasons_elapsed = 3;
        world.community.last_life_course_day = 270;

        // Parking, Tiers, Utilities, Ownership, Fauna, Diplomacy
        let bay = world.parking.register_bay(anchor, 1, VehicleKind::Car);
        let vid = world
            .parking
            .spawn_vehicle(VehicleKind::Car, None, Some(bay), anchor);
        world.tiers.heap.push(Reverse(SimEvent {
            tick: 99,
            seq: 1,
            agent: AgentId(0),
            kind: SimEventKind::PeriodicNeedsUpdate,
        }));
        world.tiers.tier2_since.insert(AgentId(0), 14);
        world.tiers.next_seq = 2;
        world.set_district_power(Some(anchor), false);
        let restricted = StoreyPosition {
            point: Point::new(anchor.x + 2, anchor.y),
            level: 0,
        };
        world.set_ownership_override(restricted, OwnershipZone::Restricted);
        let deer_id = world.spawn_animal(AnimalSpecies::Deer, Point::new(anchor.x + 4, anchor.y));

        // Inter-town treaty + embargo persisted inside gameplay_loop
        if world.economy().accounts.balance(AccountId::Municipality) < 100_000 {
            world
                .economy_mut()
                .accounts
                .seed_account(AccountId::Municipality, 100_000);
        }
        let treaty = world
            .sign_intertown_trade_treaty(InterTownTradeTreatyKind::MutualGrainCorridor, 0, 1)
            .expect("sign treaty");
        let embargo = world
            .declare_rival_guild_embargo(
                CoOpGuildKind::MerchantsMutualExchange,
                2,
                3,
                EmbargoCause::TariffRetaliation,
                1_800,
            )
            .expect("declare embargo");
        world
            .table_embargo_counter_offer(embargo.embargo_id, 900)
            .expect("counter offer");

        let expected_cents = world.player_cents();
        let expected_agents = world.agents.len();
        let expected_households = world.households().len();
        let expected_loop = world.gameplay_loop().clone();

        // 1. SLSAVE01 binary round-trip (cold + matching quick-restore)
        let bin = world.to_binary().expect("to_binary");
        let bin_cold = Sandbox::from_binary(&bin).expect("from_binary");
        let bin_match = world
            .restore_matching_binary(&bin)
            .expect("restore_matching_binary");

        // 2. Unified JSON round-trip (cold + matching quick-restore + deterministic re-encode)
        let json = world.to_json().expect("to_json");
        let json_cold = Sandbox::from_json(&json).expect("from_json");
        let json_match = world
            .restore_matching_json(&json)
            .expect("restore_matching_json");
        assert_eq!(
            json_cold.to_json().expect("re-encode json"),
            json,
            "unified JSON save must be 100% deterministic across round-trip"
        );

        for mut restored in [bin_cold, bin_match, json_cold, json_match] {
            assert_eq!(restored.seed(), seed);
            assert_eq!(restored.world_clock().minute_of_day, 1_133);
            assert_eq!(restored.time_scale(), TimeScale::X16);
            assert_eq!(
                restored.community.groups.len(),
                world.community.groups.len()
            );
            assert_eq!(restored.community.groups[0], world.community.groups[0]);
            assert_eq!(
                restored.community.known_rumours.get(&101),
                world.community.known_rumours.get(&101)
            );
            assert_eq!(restored.community.seasons_elapsed, 3);
            assert_eq!(restored.community.last_life_course_day, 270);
            assert_eq!(restored.player_cents(), expected_cents);
            assert_eq!(restored.total_saved_agent_count(), expected_agents);
            let _ = restored
                .materialize_all_lazy_chunks()
                .expect("materialize deferred chunks");
            assert_eq!(restored.agents.len(), expected_agents);
            assert_eq!(restored.households().len(), expected_households);
            assert_eq!(*restored.gameplay_loop(), expected_loop);
            assert!(restored.parking.bays.contains_key(&bay));
            assert!(restored.parking.vehicles.contains_key(&vid));
            assert_eq!(restored.tiers.next_seq, 2);
            assert_eq!(restored.tiers.tier2_since.get(&AgentId(0)), Some(&14));
            assert!(!restored.building_has_power(anchor));
            assert_eq!(restored.ownership_at(restricted), OwnershipZone::Restricted);
            assert!(restored.fauna_agents().iter().any(|a| a.id == deer_id));
            assert!(
                restored
                    .active_intertown_treaties()
                    .any(|t| t.treaty_id == treaty.treaty_id)
            );
            assert!(
                restored
                    .active_rival_guild_embargoes()
                    .any(|e| e.embargo_id == embargo.embargo_id && e.counter_offer_bps == Some(900))
            );
        }
    }
}

#[test]
fn legacy_json_and_unmodified_world_serialization_remain_backwards_compatible() {
    let fresh = Sandbox::new(42);
    let fresh_json = fresh.to_json().expect("fresh to_json");
    // Unmodified baseline worlds keep slim legacy JSON without empty living-world envelopes.
    assert!(!fresh_json.contains("\"living_world\""));
    assert!(!fresh_json.contains("\"parking\""));
    assert!(!fresh_json.contains("\"tiers\""));
    assert!(!fresh_json.contains("\"agents\""));
    assert!(!fresh_json.contains("\"clock\""));

    // Strip optional newer fields to emulate an older v48 JSON save and confirm clean load.
    let legacy_json = serde_json::json!({
        "schema_version": 1,
        "generator_version": fresh.generation_version(),
        "seed": 42,
        "player": fresh.player(),
        "opened_doors": [],
        "emptied_caches": [],
        "relay_active": false
    })
    .to_string();
    let loaded = Sandbox::from_json(&legacy_json).expect("legacy JSON deserialize");
    assert_eq!(loaded.world_clock().minute_of_day, DEFAULT_WAKE_MINUTE);
    assert_eq!(loaded.time_scale(), TimeScale::X1);
    assert!(loaded.community.groups.is_empty());
    assert!(loaded.sku_custody().is_none());
    assert!(loaded.county_shards().is_none());
    assert!(loaded.dining_ledger().is_empty());

    // Partial `living_world` payload omitting v54 fields (`community`, `sku_custody`, `dining_ledger`,
    // `county_shards`, `household_demographics`) must deserialize cleanly via `#[serde(default)]`.
    let partial_lw_json = serde_json::json!({
        "schema_version": 1,
        "generator_version": fresh.generation_version(),
        "seed": 42,
        "player": fresh.player(),
        "opened_doors": [],
        "emptied_caches": [],
        "relay_active": false,
        "living_world": {
            "last_economy_tick": 77
        }
    })
    .to_string();
    let loaded_lw = Sandbox::from_json(&partial_lw_json).expect("partial living_world JSON");
    assert_eq!(loaded_lw.economy().last_economy_tick, 77);
    assert!(loaded_lw.community.groups.is_empty());
    assert!(loaded_lw.sku_custody().is_none());
    assert!(loaded_lw.county_shards().is_none());
    assert!(loaded_lw.dining_ledger().is_empty());

    // Ensure `DemographicProfile` serde compatibility remains intact for household demographics.
    let demo = DemographicProfile {
        sub_kind: HouseholdSubKind::NuclearFamily,
        income_quintile: 3,
        monthly_income: 4_800,
        owns_home: true,
        has_car: true,
        culture_tag: 2,
        school: Some(Point::new(10, 20)),
        mean_commute_m: 320,
        third_places: vec![Point::new(5, 6)],
    };
    let encoded_demo = serde_json::to_string(&demo).expect("serialize demo");
    let decoded_demo: DemographicProfile =
        serde_json::from_str(&encoded_demo).expect("deserialize demo");
    assert_eq!(decoded_demo, demo);
}

#[test]
fn four_tier_sku_custody_sandbox_wiring_gpu_sync_and_persistence() {
    let mut world = Sandbox::new_region_v2(42).expect("v300 regional sandbox");
    assert!(world.sku_custody().is_none());

    let (sid, shop_id, home_id, shop_chunk, test_sku) = {
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("expected regional world");
        };
        let chain = region.default_town_sku_atlas().custody_chains()[0].clone();
        let sid = chain.settlement_id;
        let shop_id = chain.retail_shop_building_ids[0];
        let home_id = chain.household_pantry_building_ids[0];
        let shop_batch = region
            .sku_atlas_batches_for_settlement(sid)
            .into_iter()
            .find(|b| b.building_id == shop_id)
            .expect("retail shop batch");
        (
            sid,
            shop_id,
            home_id,
            shop_batch.chunk,
            shop_batch.slots[0].sku_id,
        )
    };

    // Before seeding, GPU shelf pod compilation falls back cleanly to DefaultTownSkuAtlas baseline.
    let baseline_pods = world.compile_live_sku_chunk_gpu_instances(shop_chunk);
    assert!(!baseline_pods.is_empty());

    // Seed custody lazily on Sandbox and run conserved A01-A08 verified transfers.
    {
        let seeded = world.ensure_sku_custody_seeded();
        assert_eq!(seeded.towns_count(), 24);
        assert!(seeded.conservation_holds_exact());
    }

    // A02 uncolocated rejection must not mutate stock or cents.
    let err_a02 = world
        .purchase_sku_custody_retail_to_pantry(sid, shop_id, home_id, test_sku, 1, false, true)
        .expect_err("uncolocated purchase must fail A02");
    assert!(matches!(
        err_a02,
        CustodyAxiomError::OntologicalViolation(ref v)
            if v.contains(&OntologicalAxiom::A02SpatialColocation)
    ));

    // A03 closed-venue rejection must not mutate stock or cents.
    let err_a03 = world
        .purchase_sku_custody_retail_to_pantry(sid, shop_id, home_id, test_sku, 1, true, false)
        .expect_err("closed purchase must fail A03");
    assert!(matches!(
        err_a03,
        CustodyAxiomError::OntologicalViolation(ref v)
            if v.contains(&OntologicalAxiom::A03InstitutionalAuthorization)
    ));

    // Full 4-tier conserved pipeline via Sandbox methods:
    world
        .record_sku_custody_farm_harvest(sid, test_sku, 6)
        .expect("farm harvest");
    world
        .ship_sku_custody_farm_to_warehouse(sid, test_sku, 4)
        .expect("farm -> warehouse");
    world
        .restock_sku_custody_warehouse_to_retail(sid, shop_id, test_sku, 2)
        .expect("warehouse -> retail");
    world
        .purchase_sku_custody_retail_to_pantry(sid, shop_id, home_id, test_sku, 2, true, true)
        .expect("retail -> pantry");
    world
        .consume_sku_custody_pantry(sid, home_id, test_sku, 1, true)
        .expect("pantry consume");
    let audit = world.step_sku_custody_daily_cycle();
    assert_eq!(audit.towns_stepped, 24);
    assert!(audit.unit_conservation_exact);
    assert!(audit.cent_conservation_exact);
    assert_eq!(audit.axiom_leak_count, 0);

    let fill = world
        .sku_shelf_fill_ratio(sid, CustodyTier::RetailShop, shop_id)
        .expect("retail fill ratio");
    assert!((0.0..=1.0).contains(&fill));

    let live_pods = world.compile_live_sku_chunk_gpu_instances(shop_chunk);
    let scenery_pods = world
        .scenery_snapshot()
        .compile_live_sku_chunk_gpu_instances(shop_chunk);
    assert_eq!(live_pods, scenery_pods);

    let expected_ledger = world.sku_custody().expect("seeded").clone();

    // Round-trip through BOTH SLSAVE01 binary and JSON saves.
    let bin = world.to_binary_serial().expect("sku to_binary_serial");
    let from_bin = world
        .restore_matching_binary(&bin)
        .expect("sku restore_matching_binary");
    assert_eq!(from_bin.sku_custody(), Some(&expected_ledger));
    assert!(from_bin.sku_custody().unwrap().conservation_holds_exact());

    let json = world.to_json().expect("sku to_json");
    let from_json = world
        .restore_matching_json(&json)
        .expect("sku restore_matching_json");
    assert_eq!(from_json.sku_custody(), Some(&expected_ledger));
    assert!(from_json.sku_custody().unwrap().conservation_holds_exact());
}

#[test]
fn dining_service_ledger_sandbox_wiring_conservation_and_persistence() {
    let mut world = Sandbox::new(42);
    world.ensure_player_agent();
    world.seed_economy_baseline(100_000);
    let venue_site = world.player();
    for course in DiningCourseStage::ALL {
        world.economy_mut().spoilage.seed_site_item(
            venue_site,
            course_kitchen_item(course),
            10,
            false,
        );
    }

    let make_diners = |n: usize| -> Vec<DinerSeatInput> {
        (0..n)
            .map(|i| DinerSeatInput {
                actor_id: 9_000 + i as u64,
                age_years: 28.0 + i as f32 * 8.0,
                initial_satiety: 35,
                initial_morale: 50,
                wallet_cents: 8_000,
            })
            .collect()
    };

    let s1 = SeatedMultiCourseDiningSession::new(
        DiningVenueKind::OakAndBrassTavern,
        77,
        [0.0, 0.0, 0.0],
        0.0,
        make_diners(2),
    )
    .expect("2-diner session");
    let s2 = SeatedMultiCourseDiningSession::new(
        DiningVenueKind::ResidentialHome,
        78,
        [2.0, 0.0, -1.0],
        0.4,
        make_diners(3),
    )
    .expect("3-diner session");

    let r1 = world
        .host_seated_multi_course_dinner(venue_site, &s1)
        .expect("dinner 1");
    let r2 = world
        .host_seated_multi_course_dinner(venue_site, &s2)
        .expect("dinner 2");
    assert!(r1.passed && r2.passed);

    let ledger = world.dining_ledger().clone();
    assert!(!ledger.is_empty());
    assert_eq!(ledger.portions_served, (2 + 3) * 4);
    assert!(ledger.item_conservation_holds());
    assert!(ledger.cent_conservation_holds());
    assert_eq!(
        ledger.host_till_cents,
        r1.ledger.host_till_cents + r2.ledger.host_till_cents
    );
    assert_eq!(
        world.economy().accounts.sum_all_balances(),
        world.economy().accounts.total_cents_issued
    );

    let bin = world.to_binary_serial().expect("dining to_binary");
    let from_bin = Sandbox::from_binary(&bin).expect("dining from_binary");
    assert_eq!(*from_bin.dining_ledger(), ledger);

    let json = world.to_json().expect("dining to_json");
    let from_json = Sandbox::from_json(&json).expect("dining from_json");
    assert_eq!(*from_json.dining_ledger(), ledger);
}

#[test]
fn county_sharded_agent_store_sandbox_wiring_stepping_and_persistence() {
    let mut world = Sandbox::new(42);
    assert!(world.county_shards().is_none());

    {
        let store = world
            .ensure_county_shards_with_grid(64, 2, 2)
            .expect("seed 2x2 county shards");
        assert_eq!(store.shard_count(), 4);
        assert_eq!(store.total_active_residents(), 64);
    }

    let stats = world.step_county_shards_tick().expect("step county shards");
    assert_eq!(stats.tick, 1);
    assert_eq!(stats.total_active_residents, 64);

    // `step_living_world` also advances attached county shards cleanly.
    world.step_living_world(1);
    let expected_tick = world.county_shards().unwrap().tick();
    assert_eq!(expected_tick, 2);
    let expected_digest = world.county_shards().unwrap().state_blake3_digest();

    // Round-trip through SLSAVE01 binary (serial path) and JSON.
    let bin = world.to_binary_serial().expect("county to_binary_serial");
    let from_bin = Sandbox::from_binary(&bin).expect("county from_binary");
    let bin_store = from_bin.county_shards().expect("restored county_shards");
    assert_eq!(bin_store.tick(), expected_tick);
    assert_eq!(bin_store.total_active_residents(), 64);
    assert_eq!(bin_store.state_blake3_digest(), expected_digest);

    let json = world.to_json().expect("county to_json");
    let from_json = Sandbox::from_json(&json).expect("county from_json");
    let json_store = from_json.county_shards().expect("json county_shards");
    assert_eq!(json_store.tick(), expected_tick);
    assert_eq!(json_store.total_active_residents(), 64);
    assert_eq!(json_store.state_blake3_digest(), expected_digest);

    // Disk bundle save/load + cross-world seed rejection guard.
    let tmp_dir = std::env::temp_dir().join(format!(
        "survival_lab_sandbox_county_shards_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let written = world
        .save_county_shards_to_dir(&tmp_dir)
        .expect("save county shards dir");
    assert!(written > 0);

    let mut fresh_same = Sandbox::new(42);
    fresh_same
        .load_county_shards_from_dir(&tmp_dir)
        .expect("load matching seed dir");
    assert_eq!(
        fresh_same.county_shards().unwrap().state_blake3_digest(),
        expected_digest
    );

    let mut wrong_seed = Sandbox::new(999);
    assert!(wrong_seed.load_county_shards_from_dir(&tmp_dir).is_err());
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn intertown_treaties_embargoes_accessors_and_zero_double_apply_across_reload() {
    let mut world = Sandbox::new(42);
    world.seed_economy_baseline(50_000);
    let total_before = world.economy().accounts.sum_all_balances();

    let t1 = world
        .sign_intertown_trade_treaty(InterTownTradeTreatyKind::MutualGrainCorridor, 0, 1)
        .expect("t1");
    let t2 = world
        .sign_intertown_trade_treaty(InterTownTradeTreatyKind::ArtisanToolCompact, 1, 2)
        .expect("t2");
    let t3 = world
        .sign_intertown_trade_treaty(InterTownTradeTreatyKind::ApothecaryReliefPact, 2, 3)
        .expect("t3");
    assert_eq!(world.intertown_treaties().len(), 3);
    assert_eq!(world.active_intertown_treaties().count(), 3);

    let emb = world
        .declare_rival_guild_embargo(
            CoOpGuildKind::FarmersGranaryCoOp,
            4,
            5,
            EmbargoCause::ScarcityHoarding,
            2_000,
        )
        .expect("embargo");
    assert_eq!(world.active_rival_guild_embargoes().count(), 1);
    assert_eq!(
        world.total_intertown_escrow_cents(),
        t1.escrow_bond_cents
            + t2.escrow_bond_cents
            + t3.escrow_bond_cents
            + emb.escrowed_penalty_cents
    );
    let utt = world
        .latest_intertown_diplomacy_utterance()
        .expect("provenanced utterance");
    assert!(utt.provenance.starts_with("embargo#"));

    // Reload via JSON and complete arbitration + dissolution with strict zero-double-apply.
    let json = world.to_json().expect("diplomacy to_json");
    let mut reloaded = Sandbox::from_json(&json).expect("diplomacy from_json");
    let outcome = reloaded
        .arbitrate_rival_guild_embargo(emb.embargo_id)
        .expect("arbitrate");
    assert_eq!(
        outcome.refund_to_origin_cents + outcome.damages_to_target_cents,
        emb.escrowed_penalty_cents
    );
    assert_eq!(
        reloaded.arbitrate_rival_guild_embargo(emb.embargo_id),
        Err(QuestError::AlreadyCompleted)
    );
    assert_eq!(reloaded.active_rival_guild_embargoes().count(), 0);

    let refund = reloaded
        .dissolve_intertown_trade_treaty(t1.treaty_id)
        .expect("dissolve t1");
    assert_eq!(refund, t1.escrow_bond_cents);
    assert_eq!(
        reloaded.dissolve_intertown_trade_treaty(t1.treaty_id),
        Err(QuestError::AlreadyCompleted)
    );
    assert_eq!(reloaded.active_intertown_treaties().count(), 2);
    assert_eq!(reloaded.economy().accounts.sum_all_balances(), total_before);
}

#[test]
fn urban_planning_demographics_aging_and_community_survive_binary_and_json_round_trip() {
    let mut features = WorldFeatures::for_version(REGION_GENERATOR_VERSION);
    features.venues_v2 = true;
    features.urban_planning_v1 = true;
    let region = RegionalWorld::with_features(42, REGION_GENERATOR_VERSION, features)
        .expect("regional world seed 42");
    let spawn = region.spawn();
    let mut world = Sandbox::from_region_at(region, spawn).expect("sandbox at spawn");
    world.populate_regional_living_world(64);
    world.step_living_world(1);

    assert!(!world.household_ledger().demographics.is_empty());
    assert!(world.household_ledger().last_aged_year >= 1);
    assert!(!world.community.groups.is_empty());

    let bin = world.to_binary_serial().expect("to_binary_serial");
    let from_bin = world
        .restore_matching_binary(&bin)
        .expect("restore_matching_binary");
    assert_eq!(
        from_bin.household_ledger().demographics,
        world.household_ledger().demographics
    );
    assert_eq!(
        from_bin.household_ledger().last_aged_year,
        world.household_ledger().last_aged_year
    );
    assert_eq!(from_bin.community.groups, world.community.groups);

    let json = world.to_json().expect("to_json");
    let from_json = world
        .restore_matching_json(&json)
        .expect("restore_matching_json");
    assert_eq!(
        from_json.household_ledger().demographics,
        world.household_ledger().demographics
    );
    assert_eq!(
        from_json.household_ledger().last_aged_year,
        world.household_ledger().last_aged_year
    );
    assert_eq!(from_json.community.groups, world.community.groups);
    assert_eq!(from_json.to_json().expect("deterministic json"), json);
}

#[test]
fn honest_completion_metrics_and_hardened_city_block_slice_invariants() {
    let report = evaluate_honest_project_completion();
    assert_eq!(report.total_weight_pct, 100);
    assert_eq!(report.tracks.len(), 8);
    assert!(!report.runtime_validated);
    for track in &report.tracks {
        assert!(
            (track.net_completion_pct - (track.raw_implemented_pct - track.gap_deduction_pct))
                .abs()
                < 0.01
        );
        assert!(track.gap_deduction_pct > 0.0 && !track.open_gaps.is_empty());
    }
    assert!(report.overall_gap_deduction_pct >= 5.0);
    assert!((60.0..=95.0).contains(&report.overall_net_completion_pct));

    let block = RealCityBlockSlice::canonical_rue_de_seine();
    for profile in [
        HardwareStreamingProfile::DesktopRtx4090,
        HardwareStreamingProfile::MacStudioUltra,
        HardwareStreamingProfile::AndroidSd8EliteSustained,
    ] {
        let mut lru = InteriorLruCache::new(profile);
        assert!(block.verify_all_domain_codes(&mut lru).is_ok());
    }
}
