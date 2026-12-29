use sandbox_world::actions::{ActionRejectReason, VehicleMode};
use sandbox_world::agents::{AgentId, AgentKinematic, AgentWarm, FLAG_ALIVE};
use sandbox_world::ai::affordances::AffordanceKind;
use sandbox_world::radio::RadioStation;
use sandbox_world::routines::atomic::{AtomicKind, BreakfastVariant, MediaChannel};
use sandbox_world::routines::procedures::{
    TransitMediaPreference, commute_with_media_procedure, eat_meal_with_media_procedure,
    make_coffee_procedure, prepare_breakfast_procedure,
};
use sandbox_world::stock::ItemKind;
use sandbox_world::television::TelevisionChannel;
use sandbox_world::{Sandbox, SaveError, WORLD_TICK};
use serde_json::Value;
use worldgen::config::{ARCHETYPES_RON, BIOMES_RON, DENSITY_BUDGETS_RON, DESIGN_SCHOOLS_RON};
use worldgen::region::{REGION_MIN_X, REGION_MIN_Y};
use worldgen::regional::RegionalWorld;
use worldgen::storeys::StoreyPosition;
use worldgen::{CHUNK_SIZE, Point, WorldgenConfigError, WorldgenSpecs};

fn spawn_npc(world: &mut Sandbox, pos: Point, stable_id: u64) -> AgentId {
    world.ensure_player_agent();
    world
        .agents
        .spawn(
            AgentKinematic {
                pos_x: pos.x,
                pos_y: pos.y,
                goal_x: pos.x,
                goal_y: pos.y,
                level: 0,
                tier: 0,
                flags: FLAG_ALIVE,
                ..Default::default()
            },
            AgentWarm {
                stable_id,
                ..Default::default()
            },
        )
        .expect("spawn npc")
}

fn register_kitchen_affordances(world: &mut Sandbox, home: Point, include_stove: bool) {
    let p = |dx, dy| StoreyPosition {
        point: Point::new(home.x + dx, home.y + dy),
        level: 0,
    };
    let aff = world.ai_affordances_mut();
    aff.register(AffordanceKind::Bed, p(0, 0), home, false, false, 100, 4);
    aff.register(AffordanceKind::Toilet, p(1, 0), home, false, true, 100, 4);
    aff.register(AffordanceKind::Shower, p(2, 0), home, false, true, 100, 4);
    aff.register(AffordanceKind::Vanity, p(3, 0), home, false, true, 100, 4);
    aff.register(
        AffordanceKind::CoffeeMachine,
        p(4, 0),
        home,
        true,
        true,
        100,
        4,
    );
    if include_stove {
        aff.register(AffordanceKind::Stove, p(5, 0), home, false, false, 100, 4);
    }
    aff.register(AffordanceKind::Toaster, p(6, 0), home, true, false, 100, 4);
    aff.register(
        AffordanceKind::DiningChair,
        p(7, 0),
        home,
        false,
        false,
        100,
        4,
    );
    aff.register(
        AffordanceKind::Television,
        p(8, 0),
        home,
        true,
        false,
        100,
        4,
    );
    aff.register(AffordanceKind::Radio, p(9, 0), home, true, false, 100, 4);
}

#[test]
fn challenger_overlapping_atomics_and_power_cut_mid_breakfast_conserve_items() {
    let mut world = Sandbox::new(42);
    let home = world.player();
    register_kitchen_affordances(&mut world, home, true);
    let npc = spawn_npc(&mut world, home, 10_001);

    world.agents.add_bag_item(npc, ItemKind::CoffeeGrounds, 2);
    world.agents.add_bag_item(npc, ItemKind::StonewareMug, 1);
    world.agents.add_bag_item(npc, ItemKind::MokaPot, 1);
    world.agents.add_bag_item(npc, ItemKind::Bread, 2);
    world.agents.add_bag_item(npc, ItemKind::Egg, 1);

    let baseline = world.agents.conserved_item_totals();

    // Start electric coffee, then attempt overlapping coffee/breakfast/shower/eat -> all rejected cleanly.
    world
        .start_agent_atomic(npc, AtomicKind::MakeCoffeeElectric)
        .unwrap();
    for second in [
        AtomicKind::MakeCoffeeMokaPot,
        AtomicKind::PrepareBreakfastVariant(BreakfastVariant::FriedEgg),
        AtomicKind::TakeShower,
        AtomicKind::EatMeal,
    ] {
        assert_eq!(
            world.start_agent_atomic(npc, second),
            Err(ActionRejectReason::OverlappingAction),
            "overlapping {second:?} must be rejected"
        );
    }
    assert_eq!(world.agents.conserved_item_totals(), baseline);
    assert!(world.abort_agent_atomic(npc, false));
    assert_eq!(world.agents.conserved_item_totals(), baseline);

    // Start GrilledToast -> cut power mid-toast -> aborts and refunds Bread cleanly.
    world
        .start_agent_atomic(
            npc,
            AtomicKind::PrepareBreakfastVariant(BreakfastVariant::GrilledToast),
        )
        .unwrap();
    world.step_agent_routine_tick(npc);
    world.set_district_utilities(false, true);
    world.step_agent_routine_tick(npc);
    assert!(world.agent_routine(npc).unwrap().active_atomic.is_none());
    assert_eq!(world.agents.conserved_item_totals(), baseline);
}

#[test]
fn challenger_mokapot_with_water_measure_when_piped_water_is_off() {
    let mut world = Sandbox::new(731);
    let home = world.player();
    register_kitchen_affordances(&mut world, home, true);
    let npc = spawn_npc(&mut world, home, 20_001);

    world.agents.add_bag_item(npc, ItemKind::MokaPot, 1);
    world.agents.add_bag_item(npc, ItemKind::CoffeeGrounds, 1);
    world.agents.add_bag_item(npc, ItemKind::StonewareMug, 1);
    world.agents.add_bag_item(npc, ItemKind::WaterMeasure, 1);

    // Cut BOTH grid power and piped water: MokaPot + WaterMeasure must still brew coffee!
    world.set_district_utilities(false, false);
    world
        .start_agent_atomic(npc, AtomicKind::MakeCoffeeMokaPot)
        .expect("MokaPot with WaterMeasure in bag should start even without piped water");
    for _ in 0..8 {
        world.step_agent_routine_tick(npc);
    }
    assert!(
        world
            .agents
            .bag_of(npc)
            .iter()
            .any(|s| s.item == ItemKind::BrewedCoffee && s.quantity == 1),
        "MokaPot + WaterMeasure should complete BrewedCoffee when piped water is off"
    );
    assert!(
        world
            .agents
            .bag_of(npc)
            .iter()
            .any(|s| s.item == ItemKind::MokaPot && s.quantity == 1)
    );
    assert!(
        world
            .agents
            .bag_of(npc)
            .iter()
            .any(|s| s.item == ItemKind::StonewareMug && s.quantity == 1)
    );
}

#[test]
fn challenger_make_coffee_fallback_when_missing_grounds_mug_or_stove() {
    // 1. Missing CoffeeGrounds -> falls back to DrinkTea
    let mut w1 = Sandbox::new(42);
    let h1 = w1.player();
    register_kitchen_affordances(&mut w1, h1, true);
    let a1 = spawn_npc(&mut w1, h1, 30_001);
    w1.agents.add_bag_item(a1, ItemKind::MokaPot, 1);
    w1.agents.add_bag_item(a1, ItemKind::StonewareMug, 1);
    w1.agents.add_bag_item(a1, ItemKind::Tea, 1);
    w1.start_agent_procedure(a1, make_coffee_procedure());
    for _ in 0..10 {
        w1.step_agent_routine_tick(a1);
    }
    assert!(
        !w1.agents
            .bag_of(a1)
            .iter()
            .any(|s| s.item == ItemKind::Tea && s.quantity > 0),
        "missing CoffeeGrounds should fall back to DrinkTea"
    );

    // 2. Missing StonewareMug with CoffeeGrounds + MokaPot + Tea -> should fall back to DrinkTea cleanly
    let mut w2 = Sandbox::new(42);
    let h2 = w2.player();
    register_kitchen_affordances(&mut w2, h2, true);
    let a2 = spawn_npc(&mut w2, h2, 30_002);
    w2.agents.add_bag_item(a2, ItemKind::MokaPot, 1);
    w2.agents.add_bag_item(a2, ItemKind::CoffeeGrounds, 1);
    w2.agents.add_bag_item(a2, ItemKind::Tea, 1);
    w2.start_agent_procedure(a2, make_coffee_procedure());
    for _ in 0..10 {
        w2.step_agent_routine_tick(a2);
    }
    assert!(
        !w2.agents
            .bag_of(a2)
            .iter()
            .any(|s| s.item == ItemKind::Tea && s.quantity > 0),
        "missing StonewareMug should fall back to DrinkTea instead of timing out"
    );

    // 3. Missing Stove with MokaPot + CoffeeGrounds + StonewareMug + Tea -> should fall back to DrinkTea
    let mut w3 = Sandbox::new(42);
    let h3 = w3.player();
    register_kitchen_affordances(&mut w3, h3, false);
    w3.set_district_utilities(false, true);
    let a3 = spawn_npc(&mut w3, h3, 30_003);
    w3.agents.add_bag_item(a3, ItemKind::MokaPot, 1);
    w3.agents.add_bag_item(a3, ItemKind::CoffeeGrounds, 1);
    w3.agents.add_bag_item(a3, ItemKind::StonewareMug, 1);
    w3.agents.add_bag_item(a3, ItemKind::Tea, 1);
    w3.start_agent_procedure(a3, make_coffee_procedure());
    for _ in 0..30 {
        w3.step_agent_routine_tick(a3);
    }
    assert!(
        !w3.agents
            .bag_of(a3)
            .iter()
            .any(|s| s.item == ItemKind::Tea && s.quantity > 0),
        "missing Stove affordance should fall back to DrinkTea without waiting/timing out"
    );
}

#[test]
fn challenger_all_8_breakfast_variants_under_low_stock_and_no_food() {
    for variant in BreakfastVariant::ALL {
        let mut world = Sandbox::new(42);
        let home = world.player();
        register_kitchen_affordances(&mut world, home, true);
        let npc = spawn_npc(&mut world, home, 40_001);

        // Low stock: only ConvenienceSandwich available, missing variant's primary ingredient.
        world
            .agents
            .add_bag_item(npc, ItemKind::ConvenienceSandwich, 1);
        world.start_agent_procedure(npc, prepare_breakfast_procedure(variant));
        for _ in 0..10 {
            world.step_agent_routine_tick(npc);
        }
        assert!(world.agent_routine(npc).unwrap().active_procedure.is_none());
        assert!(
            world
                .agents
                .bag_of(npc)
                .iter()
                .any(|s| s.item == ItemKind::ConvenienceSandwich && s.quantity == 1)
        );

        // Zero food at all -> terminates cleanly with no deadlock.
        let empty_npc = spawn_npc(&mut world, home, 40_002);
        world.start_agent_procedure(empty_npc, prepare_breakfast_procedure(variant));
        for _ in 0..5 {
            world.step_agent_routine_tick(empty_npc);
        }
        assert!(
            world
                .agent_routine(empty_npc)
                .unwrap()
                .active_procedure
                .is_none()
        );
    }

    // GrilledToast with Bread when power is OFF -> falls back to ConvenienceSandwich!
    let mut world = Sandbox::new(42);
    let home = world.player();
    register_kitchen_affordances(&mut world, home, true);
    let npc = spawn_npc(&mut world, home, 40_003);
    world.agents.add_bag_item(npc, ItemKind::Bread, 1);
    world
        .agents
        .add_bag_item(npc, ItemKind::ConvenienceSandwich, 1);
    world.set_district_utilities(false, true);
    world.start_agent_procedure(
        npc,
        prepare_breakfast_procedure(BreakfastVariant::GrilledToast),
    );
    for _ in 0..10 {
        world.step_agent_routine_tick(npc);
    }
    assert!(
        world
            .agents
            .bag_of(npc)
            .iter()
            .any(|s| s.item == ItemKind::Bread && s.quantity == 1),
        "Bread must remain untouched when power is off"
    );
}

#[test]
fn challenger_change_clothes_morning_dressing_produces_work_clothing() {
    let mut world = Sandbox::new(42);
    let home = world.player();
    let npc = spawn_npc(&mut world, home, 50_001);
    world.init_seeded_daily_chain(npc, home, Some(Point::new(home.x + 30, home.y)));
    let expected_work = world
        .agent_routine(npc)
        .unwrap()
        .chain
        .as_ref()
        .unwrap()
        .work_clothing;

    // Morning DressingAndCommute runs ChangeClothes before commuting to work.
    world
        .start_agent_atomic(npc, AtomicKind::ChangeClothes)
        .unwrap();
    for _ in 0..5 {
        world.step_agent_routine_tick(npc);
    }
    let after_morning_dress = world.agent_routine(npc).unwrap().clothing;
    assert_eq!(
        after_morning_dress, expected_work,
        "morning ChangeClothes should put agent in work_clothing ({expected_work:?}), not Sleepwear"
    );
}

#[test]
fn challenger_concurrent_media_and_tier_demotion_mid_action_conservation() {
    let mut world = Sandbox::new(42);
    let home = world.player();
    register_kitchen_affordances(&mut world, home, true);
    let npc = spawn_npc(&mut world, home, 60_001);

    world.agents.add_bag_item(npc, ItemKind::MokaPot, 1);
    world.agents.add_bag_item(npc, ItemKind::CoffeeGrounds, 2);
    world.agents.add_bag_item(npc, ItemKind::StonewareMug, 1);
    world
        .agents
        .add_bag_item(npc, ItemKind::PortableCdPlayer, 1);
    world.agents.add_bag_item(npc, ItemKind::MusicDisc, 1);
    world.agents.add_bag_item(npc, ItemKind::GamingHandheld, 1);

    let baseline = world.agents.conserved_item_totals();
    // Account for the portion eaten during the media check separately
    // from the durable items and coffee ingredients under test.
    world
        .agents
        .add_bag_item(npc, ItemKind::PreparedBreakfast, 1);

    // Concurrent WatchTv/ListenRadio during EatMeal; Headphones/HandheldGame during CommuteTravel.
    world.start_agent_procedure(
        npc,
        eat_meal_with_media_procedure(false, TelevisionChannel::Weather, RadioStation::LocalNews),
    );
    // The resident first has to walk to the chair. Let the meal finish
    // before checking conservation or switching to a commute.
    for _ in 0..24 {
        world.step_agent_routine_tick(npc);
        if world.agent_routine(npc).unwrap().active_procedure.is_none() {
            break;
        }
    }
    let meal = world.agent_routine(npc).unwrap();
    assert!(meal.active_procedure.is_none() && meal.active_atomic.is_none());
    assert_eq!(meal.media.ticks_engaged, 8);
    assert_eq!(world.agents.conserved_item_totals(), baseline);

    for (mode, pref, expect_engaged) in [
        (VehicleMode::Bus, TransitMediaPreference::Headphones, true),
        (
            VehicleMode::SurfaceRail,
            TransitMediaPreference::HandheldGame,
            true,
        ),
        (
            VehicleMode::Bicycle,
            TransitMediaPreference::Headphones,
            false,
        ),
        (
            VehicleMode::Car,
            TransitMediaPreference::HandheldGame,
            false,
        ),
    ] {
        world.start_agent_procedure(npc, commute_with_media_procedure(mode, pref));
        let mut saw_active_media = false;
        for _ in 0..8 {
            world.step_agent_routine_tick(npc);
            if world.agent_routine(npc).unwrap().media.channel != MediaChannel::None {
                saw_active_media = true;
            }
        }
        assert_eq!(
            saw_active_media, expect_engaged,
            "mode {mode:?} with {pref:?} media engaged mismatch"
        );
    }

    // Tier 0 -> Tier 2 -> Tier 0 demotion mid-brew followed by abort_agent_atomic MUST NOT double-refund!
    world
        .start_agent_atomic(npc, AtomicKind::MakeCoffeeMokaPot)
        .unwrap();
    assert_eq!(world.agents.conserved_item_totals(), baseline);

    world.demote_agent_with_routine_preservation(npc, Point::new(home.x + 1_500, home.y + 1_500));
    assert_eq!(world.agents.get_kinematic(npc).unwrap().tier, 2);
    for _ in 0..10 {
        world.advance_time(WORLD_TICK);
        assert_eq!(world.agents.conserved_item_totals(), baseline);
    }

    // Promote back to Tier 0, then abort before step_agent_routine_tick runs!
    if let Some(km) = world.agents.get_kinematic_mut(npc) {
        km.pos_x = home.x;
        km.pos_y = home.y;
    }
    let tick = world.inhabitant_tick();
    world.tiers.sync_tiers(&mut world.agents, home, tick);
    assert_eq!(world.agents.get_kinematic(npc).unwrap().tier, 0);

    world.abort_agent_atomic(npc, true);
    assert_eq!(
        world.agents.conserved_item_totals(),
        baseline,
        "abort_agent_atomic after Tier 2 WorkOrder settlement must NOT duplicate items!"
    );
}

#[test]
fn challenger_slsave01_exhaustive_bitflip_and_forged_header_corruption() {
    let mut world = Sandbox::new(42);
    let origin = world.player();

    // Populate Tier 0, Tier 1, and Tier 2 agents across multiple 16x16 blocks.
    for i in 0..12i32 {
        let (dx, dy, tier) = if i < 4 {
            (i * 4, 0, 0)
        } else if i < 8 {
            (250 + i * 8, 20, 1)
        } else {
            (900 + i * 16, -900, 2)
        };
        let mut warm = AgentWarm {
            stable_id: 70_000 + i as u64,
            ..Default::default()
        };
        warm.set_carrying(Some(ItemKind::Bread));
        let id = world
            .agents
            .spawn(
                AgentKinematic {
                    pos_x: origin.x + dx,
                    pos_y: origin.y + dy,
                    goal_x: origin.x + dx + 4,
                    goal_y: origin.y + dy,
                    level: 0,
                    tier,
                    flags: FLAG_ALIVE,
                    ..Default::default()
                },
                warm,
            )
            .unwrap();
        world.agents.add_bag_item(id, ItemKind::Apple, 1);
    }

    let bytes = world.to_binary().unwrap();
    // 1. Flip every single byte offset in the SLSAVE01 buffer -> must return Err(CorruptChecksum) cleanly.
    for idx in 0..bytes.len() {
        let mut flipped = bytes.clone();
        flipped[idx] ^= 0x01;
        assert!(
            matches!(
                Sandbox::from_binary(&flipped),
                Err(SaveError::CorruptChecksum)
            ),
            "bit-flip at byte offset {idx}/{} must fail checksum cleanly",
            bytes.len()
        );
    }

    // 2. Forge valid trailing BLAKE3 over corrupted headers -> must return Err(SaveError) with 0 panics.
    let rehash = |mut payload: Vec<u8>| -> Vec<u8> {
        let h = blake3::hash(&payload);
        payload.extend_from_slice(h.as_bytes());
        payload
    };

    let base_payload = &bytes[..bytes.len() - 32];
    // Bad format version
    let mut bad_fmt = base_payload.to_vec();
    bad_fmt[8..12].copy_from_slice(&99u32.to_le_bytes());
    assert!(Sandbox::from_binary(&rehash(bad_fmt)).is_err());

    // Bad schema version
    let mut bad_schema = base_payload.to_vec();
    bad_schema[12..16].copy_from_slice(&99u32.to_le_bytes());
    assert!(Sandbox::from_binary(&rehash(bad_schema)).is_err());

    // Oversized chunk_count (> MAX_BINARY_CHUNKS)
    let mut bad_chunks = base_payload.to_vec();
    bad_chunks[76..80].copy_from_slice(&(u32::MAX).to_le_bytes());
    assert!(Sandbox::from_binary(&rehash(bad_chunks)).is_err());
}

#[test]
fn challenger_worldgen_ron_malformed_injection() {
    // 1. Bad schema version
    let bad_schema = ARCHETYPES_RON.replace("schema_version: 1", "schema_version: 99");
    assert!(matches!(
        WorldgenSpecs::from_ron_strs(
            &bad_schema,
            BIOMES_RON,
            DENSITY_BUDGETS_RON,
            DESIGN_SCHOOLS_RON
        ),
        Err(WorldgenConfigError::InvalidSchemaVersion { .. })
    ));

    // 2. Unknown cross-reference era
    let bad_era = ARCHETYPES_RON.replace("Historic1920", "Victorian1890");
    assert!(matches!(
        WorldgenSpecs::from_ron_strs(
            &bad_era,
            BIOMES_RON,
            DENSITY_BUDGETS_RON,
            DESIGN_SCHOOLS_RON
        ),
        Err(WorldgenConfigError::ParseError { .. })
    ));

    // 3. Negative dimension
    let neg_dim = ARCHETYPES_RON.replace("width_m: 22", "width_m: -5");
    assert!(matches!(
        WorldgenSpecs::from_ron_strs(
            &neg_dim,
            BIOMES_RON,
            DENSITY_BUDGETS_RON,
            DESIGN_SCHOOLS_RON
        ),
        Err(WorldgenConfigError::NonPositiveDimension { .. })
    ));

    // 4. Infinite float in density budgets
    let inf_budget = DENSITY_BUDGETS_RON.replace("villages: 2.05", "villages: inf");
    assert!(matches!(
        WorldgenSpecs::from_ron_strs(ARCHETYPES_RON, BIOMES_RON, &inf_budget, DESIGN_SCHOOLS_RON),
        Err(WorldgenConfigError::NonFiniteFloat { .. })
    ));

    // 5. Inverted range in biomes
    let bad_range = BIOMES_RON.replace("min_temp: 0", "min_temp: 999");
    assert!(matches!(
        WorldgenSpecs::from_ron_strs(
            ARCHETYPES_RON,
            &bad_range,
            DENSITY_BUDGETS_RON,
            DESIGN_SCHOOLS_RON
        ),
        Err(WorldgenConfigError::InvalidRange { .. })
    ));

    // 6. Duplicate era in design_schools
    let dup_era = DESIGN_SCHOOLS_RON.replace("Postwar1955", "Historic1920");
    assert!(matches!(
        WorldgenSpecs::from_ron_strs(ARCHETYPES_RON, BIOMES_RON, DENSITY_BUDGETS_RON, &dup_era),
        Err(WorldgenConfigError::DuplicateId { .. })
    ));
}

#[test]
fn challenger_extreme_negative_coordinates_across_sandbox_and_regional_world() {
    // 1. Expedition (`WORLD_LIMIT = 1_000_000`) at (-250_000, -200_000)
    let exp = Sandbox::new(42);
    let far_neg = Point::new(-250_000, -200_000);
    assert!(far_neg.in_bounds());
    let json = exp.to_json().unwrap();
    let mut v: Value = serde_json::from_str(&json).unwrap();
    v["player"] = serde_json::json!(far_neg);
    let far_exp = exp.restore_json(&v.to_string()).unwrap();
    assert_eq!(far_exp.player(), far_neg);
    let _ = far_exp.tile(far_neg);
    let _ = far_exp.worldgen().chunk(far_neg.chunk());
    let bin = far_exp.to_binary().unwrap();
    let bin_loaded = Sandbox::from_binary(&bin).unwrap();
    assert_eq!(bin_loaded.player(), far_neg);

    // 2. RegionalWorld PCG v2 at (-250_000, -200_000) (out of regional bounds) and NW corner (-119_000, -299_000)
    let region = RegionalWorld::new_v2(42).expect("v300 world");
    let _ = region.tile(far_neg);
    let _ = region.chunk(far_neg.chunk());
    assert_eq!(region.height_cm(far_neg), 0);
    assert!(region.climate_at(far_neg, 0).is_none());

    let nw_corner = Point::new(REGION_MIN_X + 1_000, REGION_MIN_Y + 1_000);
    let nw_chunk_coord = nw_corner.chunk();
    let nw_chunk = region.chunk(nw_chunk_coord);
    let origin = nw_chunk_coord.origin();
    for dy in 0..CHUNK_SIZE {
        for dx in 0..CHUNK_SIZE {
            let p = Point::new(origin.x + dx, origin.y + dy);
            assert_eq!(nw_chunk.tile(p).unwrap(), region.tile(p));
            let h = region.height_cm(p);
            assert!((0..=12_000).contains(&h), "NW height out of bounds: {h}");
        }
    }
    assert!(region.terrain_surface(nw_chunk_coord).is_some());
}

#[test]
fn challenger_pcg_v2_rayon_1_thread_vs_n_thread_blake3_determinism() {
    let hash_region = |w: &RegionalWorld| -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        for p in [
            w.spawn(),
            w.first_outpost(),
            Point::new(-110_000, -280_000),
            Point::new(50_000, 200_000),
        ] {
            let c = p.chunk();
            let chunk = w.chunk(c);
            for t in &chunk.tiles {
                hasher.update(&[t.terrain as u8, t.elevation]);
            }
            for b in w.buildings_in_chunk(c) {
                hasher.update(&b.id.x.to_le_bytes());
                hasher.update(&b.id.y.to_le_bytes());
            }
            for u in w.utilities_in_chunk(c) {
                hasher.update(&u.point.x.to_le_bytes());
                hasher.update(&u.point.y.to_le_bytes());
            }
        }
        hasher.update(&(w.venues_v2().len() as u64).to_le_bytes());
        for v in w.venues_v2() {
            hasher.update(&v.plan.id.x.to_le_bytes());
            hasher.update(&v.plan.id.y.to_le_bytes());
        }
        *hasher.finalize().as_bytes()
    };

    let pool_1 = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .expect("1-thread rayon pool");
    let w1 = pool_1.install(|| RegionalWorld::new_v2(42).expect("1-thread v300"));
    let h1 = hash_region(&w1);
    drop(w1);

    let wn = RegionalWorld::new_v2(42).expect("N-thread v300");
    let hn = hash_region(&wn);
    assert_eq!(h1, hn, "PCG v2 1-thread vs N-thread rayon diverged!");
}

#[test]
fn challenger_slsave01_agent_id_and_tier_heap_consistency() {
    use sandbox_world::agents::WorkOrder;
    use sandbox_world::stock::ItemStack;
    use sandbox_world::tiers::SimEventKind;
    use smallvec::SmallVec;

    let mut world = Sandbox::new(42);
    let origin = world.player();

    // Spawn Tier 2 agent (stable_id 3333) at (-1200, 0) BEFORE a Tier 0 agent (stable_id 4444) at (+100, 0).
    // On cold load (`from_binary`), eager block (+100, 0) spawns before lazy block (-1200, 0),
    // shifting their AgentIds!
    let a0 = spawn_npc(&mut world, Point::new(origin.x - 100, origin.y), 2222);
    let a2 = spawn_npc(&mut world, Point::new(origin.x - 1200, origin.y), 3333);
    let a1 = spawn_npc(&mut world, Point::new(origin.x + 100, origin.y), 4444);
    if let Some(km) = world.agents.get_kinematic_mut(a2) {
        km.tier = 2;
    }
    world.agents.set_work_order(
        a2,
        Some(WorkOrder {
            target: StoreyPosition {
                point: Point::new(origin.x - 1200, origin.y),
                level: 0,
            },
            started_tick: 0,
            due_tick: 5,
            work_buffer: SmallVec::from_slice(&[ItemStack {
                item: ItemKind::Soap,
                quantity: 1,
            }]),
        }),
    );
    world
        .tiers
        .schedule_event(5, a2, SimEventKind::CompleteWorkOrder);
    world.tiers.tier2_since.insert(a2, 0);

    let baseline = world.agents.conserved_item_totals();
    let bin = world.to_binary().unwrap();
    let mut loaded = Sandbox::from_binary(&bin).unwrap();
    loaded.materialize_all_lazy_chunks().unwrap();

    // Step past due_tick=5 -> WorkOrder for stable_id=3333 must settle cleanly onto stable_id=3333,
    // NOT onto whichever agent landed in slot a2 after block-sorted spawning!
    for _ in 0..8 {
        loaded.advance_time(WORLD_TICK);
        loaded.step_crowd_tiers(false);
    }
    let slot_3333 = loaded.agents.slot_for_stable_id(3333).unwrap();
    let slot_2222 = loaded.agents.slot_for_stable_id(2222).unwrap();
    let slot_4444 = loaded.agents.slot_for_stable_id(4444).unwrap();
    let _ = (a0, a1);
    assert_eq!(loaded.agents.conserved_item_totals(), baseline);
    assert!(
        loaded.agents.work_order(slot_3333).is_none(),
        "WorkOrder for stable_id 3333 must be settled by TierSim CompleteWorkOrder"
    );
    assert!(
        loaded
            .agents
            .bag_of(slot_3333)
            .iter()
            .any(|s| s.item == ItemKind::Soap && s.quantity == 1),
        "Soap from WorkOrder must be refunded to stable_id 3333 (not misrouted by scrambled AgentId)"
    );
    assert!(loaded.agents.bag_of(slot_2222).is_empty());
    assert!(loaded.agents.bag_of(slot_4444).is_empty());
}
