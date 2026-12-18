//! Multi-frame scripted keyboard & mouse interactive E2E harness (`v51` Option 2 / `T7`).
//!
//! Drives real `ButtonInput<KeyCode>` and `ButtonInput<MouseButton>` events through a live
//! multi-frame Bevy `App` (`ClientPlugins` + `PrimaryWindow`) to verify end-to-end:
//! 1. `[V]` Isometric (`PZ`) <-> ArchViz perspective camera toggle.
//! 2. `[M]`, `[G]`, `[H]` Worldview Atlas slippy-map open/close, sites layer, and ATUS heatmap toggles.
//! 3. `[F12]` + `[Shift+F12]` + mouse LMB & `Alt+1..8` interactions across all 4 `Q-004` console tabs:
//!    - Tab `1/4` Housing: `StudioFlat` mortgage origination & principal prepayment.
//!    - Tab `2/4` Career & Civic-Crisis: weekly shift settlement, promotion check, and full 3-stage
//!      `CivicCrisisArc` mobilization -> resolution (`WinterGridBrownout` + `RiverLeveeReinforcement`).
//!    - Tab `3/4` Quests & Regional Freight: 64+ quest board accept/complete and conserved 4-stage
//!      `RegionalFreightContract` (`Farm -> GranaryWarehouse -> RegionalDepot -> RetailMerchant`).
//!    - Tab `4/4` Dialogue + 24-ch ARKit FACS Lip-Sync + 48 kHz Spatial Formant Voice + Continuous
//!      `InteriorTransitionDspBus` doorway sweep (`-12..-3 dBFS`, `0` clip, `r >= 0.85`).
//! 4. `[U]` `ShareBread` single-owner shortcut isolation (`0` cross-talk with `[F12]` or `[M]`).
//! 5. `[F5]` / `[F9]` `SLSAVE01` binary save/load round-trip preserving exact `GameplayLoopState`,
//!    `CivicCrisisArc`, `RegionalFreightContract`, cent/item conservation, and `view_restore_epoch`.

use std::fs;
use std::path::PathBuf;

use bevy::app::ScheduleRunnerPlugin;
use bevy::math::DVec2;
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, WindowResolution};
use bevy_client::{
    ClientPlugins, Expedition, ensure_headless_primitives,
    footfall_audio::LiveAcoustics3dState,
    gameplay_panel::{GameplayPanelState, GameplaySection},
    region_map_ui::RegionMapState,
};
use sandbox_world::{
    Sandbox,
    acoustics_3d::VenueAcousticClass,
    evaluate_dialogue_lipsync_facs_24,
    gameplay_loop::{CivicCrisisKind, FreightCustodyStage, HousingTenure, HousingTier},
};

fn build_interactive_e2e_app(seed: u64, save_path: PathBuf) -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins.set(ScheduleRunnerPlugin::run_once()));
    ensure_headless_primitives(&mut app);

    let mut world = Sandbox::new_region_v2(seed).expect("regional world v2");
    world.populate_regional_living_world(36);
    let mut expedition = Expedition::test_instance(world);
    expedition.ordinary_play = true;
    expedition.save_path = save_path;

    app.world_mut().spawn((
        Window {
            resolution: WindowResolution::new(1440, 900),
            ..default()
        },
        PrimaryWindow,
    ));

    app.insert_resource(expedition).add_plugins(ClientPlugins {
        open_inventory: false,
        hide_hud: false,
        enable_sound_bank: true,
    });
    app.finish();
    app.cleanup();
    // Initial warmup frame so `LoadingPlugin` transitions `world_ready` -> true.
    app.update();
    app
}

fn press_keys_for_one_frame(app: &mut App, chord: &[KeyCode]) {
    {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.clear();
        for &k in chord {
            keys.press(k);
        }
    }
    app.update();
    {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        for &k in chord {
            keys.release(k);
        }
        keys.clear();
    }
}

fn click_mouse_left_logical(app: &mut App, pos: Vec2) {
    {
        let world = app.world_mut();
        let mut win_q = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
        let mut win = win_q.single_mut(world).expect("PrimaryWindow exists");
        win.set_physical_cursor_position(Some(DVec2::new(f64::from(pos.x), f64::from(pos.y))));
    }
    {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.clear();
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.clear();
        mouse.press(MouseButton::Left);
    }
    app.update();
    {
        let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        mouse.release(MouseButton::Left);
        mouse.clear();
    }
}

/// Canonical logical coordinates inside `GameplayPanelRoot` (`left=368, width=568, bottom=124` on `1440x900`).
fn tab_chip_center_logical(tab_idx: usize) -> Vec2 {
    let x = 368.0 + 14.0 + (tab_idx as f32 + 0.5) * (540.0 / 4.0);
    // panel_bottom = 900 - 124 = 776, panel_top = 776 - 224 = 552; tabs row is panel_top + [29..62]
    Vec2::new(x, 552.0 + 45.0)
}

fn action_button_center_logical(slot_idx: usize) -> Vec2 {
    let x = 368.0 + 14.0 + (slot_idx as f32 + 0.5) * (540.0 / 4.0);
    // action buttons row is panel_bottom - [22..56] -> y = 776 - 38 = 738
    Vec2::new(x, 776.0 - 38.0)
}

#[test]
fn e2e_camera_v_toggle_and_worldview_map_m_g_h_keys() {
    let dir = std::env::temp_dir().join(format!("v51-e2e-cam-map-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir");
    let mut app = build_interactive_e2e_app(42, dir.join("slot.bin"));

    assert!(!app.world().resource::<Expedition>().is_archviz());

    // [V] switches Isometric -> ArchViz, second [V] switches ArchViz -> Isometric.
    press_keys_for_one_frame(&mut app, &[KeyCode::KeyV]);
    assert!(
        app.world().resource::<Expedition>().is_archviz(),
        "[V] must switch camera to ArchViz perspective"
    );
    press_keys_for_one_frame(&mut app, &[KeyCode::KeyV]);
    assert!(
        !app.world().resource::<Expedition>().is_archviz(),
        "second [V] must return camera to Isometric (PZ)"
    );

    // [M] opens Worldview Atlas; [G] toggles Sites layer; [H] toggles ATUS resident sample/heatmap; [M] closes.
    assert!(!app.world().resource::<RegionMapState>().open);
    press_keys_for_one_frame(&mut app, &[KeyCode::KeyM]);
    let (open_0, sites_0, heat_0) = {
        let map = app.world().resource::<RegionMapState>();
        (map.open, map.show_sites, map.show_heatmap)
    };
    assert!(open_0, "[M] must open Worldview Atlas");

    press_keys_for_one_frame(&mut app, &[KeyCode::KeyG]);
    assert_eq!(
        app.world().resource::<RegionMapState>().show_sites,
        !sites_0,
        "[G] must toggle Worldview Sites layer"
    );

    press_keys_for_one_frame(&mut app, &[KeyCode::KeyH]);
    assert_eq!(
        app.world().resource::<RegionMapState>().show_heatmap,
        !heat_0,
        "[H] must toggle Worldview ATUS heatmap layer"
    );

    press_keys_for_one_frame(&mut app, &[KeyCode::KeyM]);
    assert!(
        !app.world().resource::<RegionMapState>().open,
        "second [M] must close Worldview Atlas"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn e2e_f12_shift_f12_mouse_and_keys_drive_mortgage_crisis_freight_dialogue_facs_and_48k_voice() {
    let dir = std::env::temp_dir().join(format!("v51-e2e-q004-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir");
    let mut app = build_interactive_e2e_app(42, dir.join("slot.bin"));

    // 1. Open [F12] Q-004 interactive console; verify 64+ quests, Civic-Crisis, and Regional Freight seeded.
    assert!(!app.world().resource::<GameplayPanelState>().visible);
    press_keys_for_one_frame(&mut app, &[KeyCode::F12]);
    {
        let panel = app.world().resource::<GameplayPanelState>();
        assert!(panel.visible, "[F12] must open Q-004 console");
        assert_eq!(panel.section, GameplaySection::Housing);
        assert!(
            panel.snap.quests_total >= 64,
            "expected >= 64 quests seeded, got {}",
            panel.snap.quests_total
        );
        assert!(panel.snap.active_crisis_id.is_some());
        assert!(panel.snap.active_freight_id.is_some());
    }

    // 2. [Shift+F12] cycles all 4 sections cleanly (0 -> 1 -> 2 -> 3 -> 0).
    let expected_order = [
        GameplaySection::Career,
        GameplaySection::Quests,
        GameplaySection::Dialogue,
        GameplaySection::Housing,
    ];
    for expected in expected_order {
        press_keys_for_one_frame(&mut app, &[KeyCode::ShiftLeft, KeyCode::F12]);
        assert_eq!(
            app.world().resource::<GameplayPanelState>().section,
            expected,
            "[Shift+F12] must cycle through all 4 Q-004 console sections"
        );
    }

    // 3. Tab 1/4 (Housing): mouse-click button slot 1 (TakeMortgageNext -> StudioFlat) & slot 2 (Prepay -$20).
    click_mouse_left_logical(&mut app, action_button_center_logical(1));
    click_mouse_left_logical(&mut app, action_button_center_logical(2));
    {
        let panel = app.world().resource::<GameplayPanelState>();
        assert_eq!(panel.snap.housing_tier, HousingTier::StudioFlat);
        assert_eq!(panel.snap.housing_tenure, HousingTenure::Mortgaged);
        assert!(panel.snap.mortgage_principal_usd > 0.0);
    }

    // 4. Switch to Tab 2/4 (Career & Civic-Crisis) via mouse click on tab chip 1; settle week,
    //    evaluate promotion, and mobilize Civic-Crisis across all 3 stages to Resolved, then launch next crisis!
    click_mouse_left_logical(&mut app, tab_chip_center_logical(1));
    assert_eq!(
        app.world().resource::<GameplayPanelState>().section,
        GameplaySection::Career
    );
    click_mouse_left_logical(&mut app, action_button_center_logical(0)); // Work Shift / Wk
    click_mouse_left_logical(&mut app, action_button_center_logical(1)); // Check Promotion
    for _ in 0..3 {
        click_mouse_left_logical(&mut app, action_button_center_logical(2)); // Mobilize Crisis
    }
    assert_eq!(
        app.world()
            .resource::<GameplayPanelState>()
            .snap
            .crises_resolved,
        1,
        "3 crisis mobilization actions must resolve WinterGridBrownout"
    );
    // Clicking Mobilize Crisis again starts the 2nd crisis arc (RiverLeveeReinforcement).
    click_mouse_left_logical(&mut app, action_button_center_logical(2));
    assert_eq!(
        app.world()
            .resource::<GameplayPanelState>()
            .snap
            .active_crisis_kind,
        CivicCrisisKind::RiverLeveeReinforcement.label()
    );

    // 5. Switch to Tab 3/4 (Quests & Regional Freight) via mouse click on tab chip 2;
    //    accept & complete a quest, and haul all 3 freight legs (Farm -> Granary -> Depot -> Retail).
    click_mouse_left_logical(&mut app, tab_chip_center_logical(2));
    assert_eq!(
        app.world().resource::<GameplayPanelState>().section,
        GameplaySection::Quests
    );
    click_mouse_left_logical(&mut app, action_button_center_logical(1)); // Accept Quest
    click_mouse_left_logical(&mut app, action_button_center_logical(2)); // Complete Quest
    for expected_stage in [
        FreightCustodyStage::AtGranaryWarehouse,
        FreightCustodyStage::AtRegionalDepot,
        FreightCustodyStage::DeliveredToRetailMerchant,
    ] {
        click_mouse_left_logical(&mut app, action_button_center_logical(3)); // Haul Freight Leg
        let fc = app
            .world()
            .resource::<Expedition>()
            .world
            .gameplay_loop()
            .freight_contracts
            .last()
            .expect("active freight contract");
        assert_eq!(fc.stage, expected_stage);
        assert!(
            fc.conservation_holds(),
            "4-stage regional freight must conserve exact cargo units at every leg"
        );
    }
    {
        let snap = &app.world().resource::<GameplayPanelState>().snap;
        assert!(snap.quests_completed >= 1);
        assert_eq!(snap.freight_delivered, 1);
        assert!(snap.freight_conserved);
    }

    // 6. Switch to Tab 4/4 (Dialogue) via Alt+4; step multi-turn NPC replies and verify live
    //    24-ch ARKit FACS jaw/lip weights + 48 kHz spatialized formant voice synthesis + venue transition DSP!
    press_keys_for_one_frame(&mut app, &[KeyCode::AltLeft, KeyCode::Digit4]);
    assert_eq!(
        app.world().resource::<GameplayPanelState>().section,
        GameplaySection::Dialogue
    );
    click_mouse_left_logical(&mut app, action_button_center_logical(0)); // Reply choice 0 -> Turn 2
    click_mouse_left_logical(&mut app, action_button_center_logical(1)); // Reply choice 1 -> Turn 3

    {
        let panel = app.world().resource::<GameplayPanelState>();
        assert!(panel.snap.dialogue_turn >= 3);
        let (_, utterance, _) = panel
            .active_lipsync_utterance()
            .expect("active multi-turn dialogue utterance exposed for FACS");
        // Sample 24-ch ARKit FACS trajectory across the utterance and confirm live jawOpen modulation.
        let max_jaw_open = (0..16)
            .map(|k| evaluate_dialogue_lipsync_facs_24(utterance, k as f32 * 0.08)[12])
            .fold(0.0_f32, f32::max);
        assert!(
            max_jaw_open > 0.18,
            "expected live 24-ch FACS jawOpen > 0.18 during NPC utterance, got {max_jaw_open}"
        );
    }
    {
        let mut ac = app.world_mut().resource_mut::<LiveAcoustics3dState>();
        assert!(
            ac.dialogue_voices_synthesized >= 2,
            "PostUpdate audio dispatch must synthesize 48 kHz spatial dialogue voice on each turn (got {})",
            ac.dialogue_voices_synthesized
        );
        let clip = ac
            .latest_voice_clip
            .as_ref()
            .expect("latest_voice_clip present")
            .clone();
        assert_eq!(clip.sample_rate_hz, 48_000);
        assert_eq!(clip.clipped_samples, 0);
        assert_eq!(clip.nan_or_denormal_samples, 0);
        assert!(
            (-12.0..=-3.0).contains(&clip.peak_dbfs),
            "spatial dialogue voice peak_dbfs={} outside [-12, -3]",
            clip.peak_dbfs
        );
        assert!(
            clip.jaw_open_envelope_correlation >= 0.85,
            "jawOpen envelope correlation r={} < 0.85",
            clip.jaw_open_envelope_correlation
        );

        // Verify continuous doorway transition DSP across VenueAcousticClass changes (0 clicks, 0 clip).
        let _ = ac.evaluate_live_venue_acoustics_and_music(
            VenueAcousticClass::TavernPub,
            Vec3::new(0.0, 1.55, 0.0),
            Vec3::NEG_Z,
            Vec3::new(1.2, 1.45, -1.8),
            19.0,
            sandbox_world::WeatherKind::Rain,
            0.25,
        );
        assert!(ac.doorway_transitions_count >= 1);
        assert_eq!(ac.last_transition_stats.clipped_samples, 0);
        assert_eq!(ac.last_transition_stats.nan_or_denormal_samples, 0);
        assert!(ac.last_transition_stats.max_sample_step < 0.08);
    }

    // 7. Verify exact AccountLedger integer-cent & SpoilageLedger item conservation after full E2E session.
    {
        let world = &app.world().resource::<Expedition>().world;
        assert_eq!(
            world.economy().accounts.sum_all_balances(),
            world.economy().accounts.total_cents_issued,
            "interactive E2E session must preserve exact integer-cent conservation"
        );
        assert!(
            world.economy().spoilage.check_item_conservation().is_ok(),
            "interactive E2E session must preserve exact item conservation"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn e2e_key_u_share_bread_isolation_and_f5_f9_slsave01_round_trip() {
    let dir = std::env::temp_dir().join(format!("v51-e2e-save-u-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir");
    let save_path = dir.join("slsave01_roundtrip.bin");
    let mut app = build_interactive_e2e_app(42, save_path.clone());

    // Open [F12] console, execute mortgage + 1 crisis step + 1 freight leg so non-trivial state exists.
    press_keys_for_one_frame(&mut app, &[KeyCode::F12]);
    click_mouse_left_logical(&mut app, action_button_center_logical(1)); // Mortgage StudioFlat
    click_mouse_left_logical(&mut app, tab_chip_center_logical(1)); // Career & Crisis tab
    click_mouse_left_logical(&mut app, action_button_center_logical(2)); // Mobilize Crisis stage 1->2
    click_mouse_left_logical(&mut app, tab_chip_center_logical(2)); // Quests & Freight tab
    click_mouse_left_logical(&mut app, action_button_center_logical(3)); // Freight leg 1->2 (AtGranaryWarehouse)

    // Verify [U] routes strictly to Shortcut::ShareBread and NEVER triggers GameplayPanel or RegionMap actions.
    let actions_before_u = app
        .world()
        .resource::<GameplayPanelState>()
        .actions_executed;
    press_keys_for_one_frame(&mut app, &[KeyCode::KeyU]);
    assert_eq!(
        app.world()
            .resource::<GameplayPanelState>()
            .actions_executed,
        actions_before_u,
        "[U] ShareBread must remain 100% isolated from [F12] GameplayPanel actions"
    );
    assert!(!app.world().resource::<RegionMapState>().open);
    let status_after_u = app.world().resource::<Expedition>().status.clone();
    assert!(
        status_after_u.to_ascii_lowercase().contains("bread")
            || status_after_u.to_ascii_lowercase().contains("person")
            || status_after_u.to_ascii_lowercase().contains("offer"),
        "expected [U] ShareBread status feedback, got: {status_after_u}"
    );

    // Snapshot authoritative pre-save state, then press [F5] to write SLSAVE01 binary save.
    let (saved_cents, saved_rep, saved_loop, epoch_before) = {
        let exp = app.world().resource::<Expedition>();
        (
            exp.world.player_cents(),
            exp.world.player_reputation_at(None),
            exp.world.gameplay_loop().clone(),
            exp.view_restore_epoch,
        )
    };
    press_keys_for_one_frame(&mut app, &[KeyCode::F5]);
    assert!(
        save_path.exists(),
        "[F5] must write SLSAVE01 save file to disk"
    );
    let raw_bytes = fs::read(&save_path).expect("read SLSAVE01 file");
    assert_eq!(
        &raw_bytes[..8],
        b"SLSAVE01",
        "[F5] save must carry canonical SLSAVE01 magic header"
    );

    // Mutate live world after [F5] (advance another freight leg + settle week), confirming divergence.
    click_mouse_left_logical(&mut app, action_button_center_logical(3)); // Freight leg 2->3 (AtRegionalDepot)
    click_mouse_left_logical(&mut app, tab_chip_center_logical(0));
    click_mouse_left_logical(&mut app, action_button_center_logical(3)); // Settle Week
    assert_ne!(
        app.world()
            .resource::<Expedition>()
            .world
            .gameplay_loop()
            .current_week,
        saved_loop.current_week
    );

    // Press [F9] to restore from SLSAVE01 and verify bit-exact round-trip & view_restore_epoch increment!
    press_keys_for_one_frame(&mut app, &[KeyCode::F9]);
    {
        let exp = app.world().resource::<Expedition>();
        assert_eq!(exp.view_restore_epoch, epoch_before + 1);
        assert_eq!(exp.world.player_cents(), saved_cents);
        assert_eq!(exp.world.player_reputation_at(None), saved_rep);
        assert_eq!(exp.world.gameplay_loop(), &saved_loop);
        assert_eq!(
            exp.world
                .gameplay_loop()
                .freight_contracts
                .last()
                .map(|c| c.stage),
            Some(FreightCustodyStage::AtGranaryWarehouse)
        );
        assert_eq!(
            exp.world.economy().accounts.sum_all_balances(),
            exp.world.economy().accounts.total_cents_issued
        );
        assert!(
            exp.world
                .economy()
                .spoilage
                .check_item_conservation()
                .is_ok()
        );
    }

    let _ = fs::remove_dir_all(&dir);
}
