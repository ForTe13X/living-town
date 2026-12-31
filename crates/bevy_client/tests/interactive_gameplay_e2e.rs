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

mod support;

use bevy::math::Affine2;
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, WindowResolution};
use bevy_client::headless_minimal_plugins;
use bevy_client::{
    ClientPlugins, Expedition, ensure_headless_primitives,
    footfall_audio::LiveAcoustics3dState,
    gameplay_panel::{
        GameplayPanelLaunch, GameplayPanelRoot, GameplayPanelState, GameplaySection,
        PanelActionButton, PanelDiplomacyButton, PanelTabChip,
    },
    life_sim_hud::{LifeSimHudRoot, LifeSimHudState},
    region_map_ui::RegionMapState,
};
use sandbox_world::{
    EmbargoStatus, InterTownTradeTreatyKind,
    acoustics_3d::VenueAcousticClass,
    evaluate_dialogue_lipsync_facs_24,
    gameplay_loop::{
        CivicCrisisKind, CoOpGuildKind, FreightCustodyStage, HousingTenure, HousingTier,
    },
    multi_aspect_hidpi_layout_matrix,
};

// MinimalPlugins has no layout system. Give the real button entities test
// rectangles. Production must never invent hit boxes for invisible UI.
fn layout_fixture(app: &mut App, scale: f32) {
    let world = app.world_mut();
    let mut controls = world.query::<(
        &mut ComputedNode,
        &mut UiGlobalTransform,
        Option<&PanelTabChip>,
        Option<&PanelActionButton>,
        Option<&PanelDiplomacyButton>,
    )>();
    let mut tabs = 0;
    for (mut node, mut tf, tab, button, dip) in controls.iter_mut(world) {
        let (point, size) = if let Some(tab) = tab {
            tabs += 1;
            (
                tab_chip_center_logical(tab.0.index()),
                Vec2::new(98.0, 24.0),
            )
        } else if let Some(button) = button {
            (
                action_button_center_logical(button.0),
                Vec2::new(125.0, 24.0),
            )
        } else if dip.is_some() {
            (diplomacy_chip_center_logical(), Vec2::new(96.0, 22.0))
        } else {
            continue;
        };
        node.size = size * scale;
        *tf = Affine2::from_translation(point * scale).into();
    }
    assert_eq!(
        tabs,
        GameplaySection::ALL.len(),
        "mount the visible panel before a click"
    );
}

/// A distinct writable slot for each run, including concurrent tests. The
/// guard outlives the app and also removes its save on an assertion failure.
struct TestSlot(PathBuf);

impl TestSlot {
    fn new() -> Self {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("v51-e2e-{}-{nonce}", std::process::id()));
        fs::create_dir(&dir).expect("new private test directory");
        Self(dir)
    }

    fn path(&self) -> PathBuf {
        self.0.join("slot.bin")
    }
}

impl Drop for TestSlot {
    fn drop(&mut self) {
        let path = self.path();
        // The game deliberately keeps the lock beside each live slot.
        // This slot belongs only to this test and the app has been dropped.
        for file in [
            path.with_added_extension("lock"),
            path.with_added_extension("previous"),
            path,
        ] {
            let _ = fs::remove_file(file);
        }
        if let Err(err) = fs::remove_dir(&self.0)
            && !std::thread::panicking()
        {
            panic!("leftover test slot {}: {err}", self.0.display());
        }
    }
}

fn build_interactive_e2e_app(save_path: PathBuf, showcase: bool) -> App {
    let mut app = App::new();
    app.add_plugins(headless_minimal_plugins());
    ensure_headless_primitives(&mut app);

    let mut world = support::region_v2();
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

    app.insert_resource(GameplayPanelLaunch {
        seed_showcase_state: showcase,
        ..default()
    });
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
    // The journal mounts lazily after F12. Measure the existing controls at
    // the current DPI, leaving the unmeasured case independently exercisable.
    let world = app.world_mut();
    let scale = world
        .query_filtered::<&Window, With<PrimaryWindow>>()
        .single(world)
        .expect("PrimaryWindow exists")
        .scale_factor();
    layout_fixture(app, scale);
    click_at_current_layout(app, pos);
}

fn click_at_current_layout(app: &mut App, pos: Vec2) {
    let world = app.world_mut();
    world
        .query_filtered::<&mut Window, With<PrimaryWindow>>()
        .single_mut(world)
        .expect("PrimaryWindow exists")
        .set_cursor_position(Some(pos));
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
    let x = 368.0 + 14.0 + (tab_idx as f32 + 0.5) * (540.0 / GameplaySection::ALL.len() as f32);
    // panel_bottom = 900 - 124 = 776, panel_top = 776 - 224 = 552; tabs row is panel_top + [29..62]
    Vec2::new(x, 552.0 + 45.0)
}

fn action_button_center_logical(slot_idx: usize) -> Vec2 {
    let x = 368.0 + 14.0 + (slot_idx as f32 + 0.5) * (540.0 / 4.0);
    // action buttons row is panel_bottom - [22..56] -> y = 776 - 38 = 738
    Vec2::new(x, 776.0 - 38.0)
}

fn diplomacy_chip_center_logical() -> Vec2 {
    Vec2::new(368.0 + 422.0, 552.0 + 18.0)
}

#[test]
fn e2e_camera_v_toggle_and_worldview_map_m_g_h_keys() {
    let slot = TestSlot::new();
    let mut app = build_interactive_e2e_app(slot.path(), false);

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

    // Ordinary journal with unmeasured UI. A click at the old synthetic
    // mortgage location must not change any gameplay account or seed stock.
    let before = app
        .world()
        .resource::<Expedition>()
        .world
        .gameplay_loop()
        .clone();
    let cash = app.world().resource::<Expedition>().world.player_cents();
    press_keys_for_one_frame(&mut app, &[KeyCode::F12]);
    click_at_current_layout(&mut app, action_button_center_logical(1));
    press_keys_for_one_frame(&mut app, &[KeyCode::ShiftLeft, KeyCode::F12]);
    let journal = app.world().resource::<GameplayPanelState>();
    assert!(journal.visible && !journal.seeded_once);
    assert_eq!(journal.section, GameplaySection::Housing);
    assert_eq!(journal.actions_executed, 0);
    assert_eq!(
        app.world().resource::<Expedition>().world.gameplay_loop(),
        &before
    );
    assert_eq!(
        app.world().resource::<Expedition>().world.player_cents(),
        cash
    );
}

#[test]
fn e2e_f12_shift_f12_mouse_and_keys_drive_mortgage_crisis_freight_dialogue_facs_and_48k_voice() {
    let slot = TestSlot::new();
    let mut app = build_interactive_e2e_app(slot.path(), true);

    // Only an explicit showcase uses a fixture. Verify 64+ quests, Civic-Crisis, and Regional Freight seeded.
    assert!(!app.world().resource::<GameplayPanelState>().visible);
    press_keys_for_one_frame(&mut app, &[KeyCode::F12]);
    app.update();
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

    // 2. [Shift+F12] cycles all 5 sections cleanly (0 -> 1 -> 2 -> 3 -> 4 -> 0).
    let expected_order = [
        GameplaySection::Career,
        GameplaySection::Quests,
        GameplaySection::Dialogue,
        GameplaySection::CoOpCouncil,
        GameplaySection::Housing,
    ];
    for expected in expected_order {
        press_keys_for_one_frame(&mut app, &[KeyCode::ShiftLeft, KeyCode::F12]);
        assert_eq!(
            app.world().resource::<GameplayPanelState>().section,
            expected,
            "[Shift+F12] must cycle through all 5 Q-004 console sections"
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
        let stats =
            ac.transition_bus
                .render_frames_48k(24_000, true, &mut Vec::new(), &mut Vec::new());
        assert_eq!(stats.frames_rendered, 24_000);
        assert_eq!(stats.clipped_samples, 0);
        assert_eq!(stats.nan_or_denormal_samples, 0);
        assert!(stats.max_sample_step < 0.08);
        assert_eq!(ac.transition_bus.snapshot().hermite_blend_01, 1.);
    }

    // Reading an old page cannot restart the previous voice.
    let count = app
        .world()
        .resource::<LiveAcoustics3dState>()
        .dialogue_voices_synthesized;
    press_keys_for_one_frame(&mut app, &[KeyCode::F12]);
    assert!(
        app.world()
            .resource::<LiveAcoustics3dState>()
            .latest_voice_clip
            .is_none()
    );
    press_keys_for_one_frame(&mut app, &[KeyCode::F12]);
    assert_eq!(
        app.world()
            .resource::<LiveAcoustics3dState>()
            .dialogue_voices_synthesized,
        count
    );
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
}

#[test]
fn e2e_key_u_share_bread_isolation_and_f5_f9_slsave01_round_trip() {
    let slot = TestSlot::new();
    let save_path = slot.path();
    let mut app = build_interactive_e2e_app(save_path.clone(), true);

    // Open [F12] console, execute mortgage + 1 crisis step + 1 freight leg so non-trivial state exists.
    press_keys_for_one_frame(&mut app, &[KeyCode::F12]);
    app.update();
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
        let panel = app.world().resource::<GameplayPanelState>();
        assert!(!panel.visible && !panel.seeded_once && panel.active_dialogue.is_none());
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
}

#[test]
fn e2e_f12_coop_guild_enrollment_municipal_election_ballot_and_slsave01_round_trip() {
    let slot = TestSlot::new();
    let save_path = slot.path();
    let mut app = build_interactive_e2e_app(save_path.clone(), true);

    // 1. Open [F12] and select Tab 5/5 (CoOpCouncil) via Alt+5 and mouse click on tab chip 4.
    press_keys_for_one_frame(&mut app, &[KeyCode::F12]);
    app.update();
    press_keys_for_one_frame(&mut app, &[KeyCode::AltLeft, KeyCode::Digit5]);
    assert_eq!(
        app.world().resource::<GameplayPanelState>().section,
        GameplaySection::CoOpCouncil,
        "Alt+5 must select GameplaySection::CoOpCouncil"
    );
    click_mouse_left_logical(&mut app, tab_chip_center_logical(0));
    assert_eq!(
        app.world().resource::<GameplayPanelState>().section,
        GameplaySection::Housing
    );
    click_mouse_left_logical(&mut app, tab_chip_center_logical(4));
    assert_eq!(
        app.world().resource::<GameplayPanelState>().section,
        GameplaySection::CoOpCouncil,
        "Mouse click on 5th tab chip must select GameplaySection::CoOpCouncil"
    );

    // 2. Enroll in Farmers & Granary Co-Op (slot 1) + contribute conserved +$12 escrow (slot 1),
    //    then cycle to Artisans & Builders Guild (slot 0) and enroll (slot 1).
    assert!(
        !app.world()
            .resource::<GameplayPanelState>()
            .snap
            .guild_enrolled
    );
    click_mouse_left_logical(&mut app, action_button_center_logical(1)); // Enroll FarmersGranaryCoOp
    {
        let snap = &app.world().resource::<GameplayPanelState>().snap;
        assert_eq!(snap.selected_guild, CoOpGuildKind::FarmersGranaryCoOp);
        assert!(
            snap.guild_enrolled,
            "LMB on slot 1 must enroll player in guild"
        );
        assert!(snap.guild_households >= 4);
    }
    let escrow_before = app
        .world()
        .resource::<GameplayPanelState>()
        .snap
        .guild_escrow_usd;
    click_mouse_left_logical(&mut app, action_button_center_logical(1)); // Escrow +$12.00
    {
        let snap = &app.world().resource::<GameplayPanelState>().snap;
        assert!(
            (snap.guild_escrow_usd - (escrow_before + 12.0)).abs() < 0.02,
            "expected +$12.00 escrow increase, before={escrow_before}, after={}",
            snap.guild_escrow_usd
        );
    }
    click_mouse_left_logical(&mut app, action_button_center_logical(0)); // Cycle -> ArtisansBuildersGuild
    click_mouse_left_logical(&mut app, action_button_center_logical(1)); // Enroll ArtisansBuildersGuild
    assert_eq!(
        app.world()
            .resource::<GameplayPanelState>()
            .snap
            .guilds_enrolled_count,
        2
    );

    // 3. Cast/cycle municipal election ballot (slot 2) and tally & settle election (slot 3).
    click_mouse_left_logical(&mut app, action_button_center_logical(2)); // Cast / cycle ballot
    click_mouse_left_logical(&mut app, action_button_center_logical(3)); // Tally ballot #1
    {
        let snap = &app.world().resource::<GameplayPanelState>().snap;
        assert_eq!(snap.elections_concluded, 1);
        assert!(!snap.election_ballots_open);
        assert_ne!(snap.active_ordinance_label, "None enacted");
        assert!(
            (7_500..=12_500).contains(&snap.pacing_difficulty_bps)
                && (8_500..=13_000).contains(&snap.pacing_reward_bps),
            "adaptive pacing bounds must hold ({} / {})",
            snap.pacing_difficulty_bps,
            snap.pacing_reward_bps
        );
    }

    // 4. Drive 2nd municipal election cycle via keyboard hotkeys Alt+8 (Open ballot) & Alt+9 (Tally).
    press_keys_for_one_frame(&mut app, &[KeyCode::AltLeft, KeyCode::Digit8]);
    assert!(
        app.world()
            .resource::<GameplayPanelState>()
            .snap
            .election_ballots_open
    );
    press_keys_for_one_frame(&mut app, &[KeyCode::AltLeft, KeyCode::Digit9]);
    assert_eq!(
        app.world()
            .resource::<GameplayPanelState>()
            .snap
            .elections_concluded,
        2
    );

    // 5. Verify [U] ShareBread isolation while CoOpCouncil tab is active.
    let actions_before_u = app
        .world()
        .resource::<GameplayPanelState>()
        .actions_executed;
    press_keys_for_one_frame(&mut app, &[KeyCode::KeyU]);
    assert_eq!(
        app.world()
            .resource::<GameplayPanelState>()
            .actions_executed,
        actions_before_u
    );

    // 6. Verify [F5] / [F9] SLSAVE01 round-trip preserves exact Co-Op Guild, Election, Ordinance & Pacing state!
    let (saved_cents, saved_loop, epoch_before) = {
        let exp = app.world().resource::<Expedition>();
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
        (
            exp.world.player_cents(),
            exp.world.gameplay_loop().clone(),
            exp.view_restore_epoch,
        )
    };
    press_keys_for_one_frame(&mut app, &[KeyCode::F5]);
    assert!(save_path.exists());

    // Open a 3rd ballot post-save to confirm divergence, then press [F9] to restore bit-identically.
    click_mouse_left_logical(&mut app, action_button_center_logical(2));
    assert_eq!(
        app.world()
            .resource::<Expedition>()
            .world
            .gameplay_loop()
            .election_cycles
            .len(),
        saved_loop.election_cycles.len() + 1
    );

    press_keys_for_one_frame(&mut app, &[KeyCode::F9]);
    {
        let exp = app.world().resource::<Expedition>();
        assert_eq!(exp.view_restore_epoch, epoch_before + 1);
        assert_eq!(exp.world.player_cents(), saved_cents);
        assert_eq!(exp.world.gameplay_loop(), &saved_loop);
        assert_eq!(exp.world.gameplay_loop().elections_concluded, 2);
        assert!(exp.world.active_municipal_ordinance().is_some());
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
}

#[test]
fn e2e_f12_intertown_trade_treaties_rival_embargo_arbitration_hidpi_and_slsave01_round_trip() {
    let slot = TestSlot::new();
    let save_path = slot.path();
    let mut app = build_interactive_e2e_app(save_path.clone(), true);

    // 1. Open [F12] console + [F7] Tab 5/5 LifeSimHud, then toggle Inter-Town Treaties & Embargoes
    //    via both Alt+T keyboard chord and real LMB click on PanelDiplomacyButton.
    press_keys_for_one_frame(&mut app, &[KeyCode::F12]);
    press_keys_for_one_frame(&mut app, &[KeyCode::F7]);
    app.world_mut().resource_mut::<LifeSimHudState>().active_tab = 4;
    app.world_mut().resource_mut::<LifeSimHudState>().dirty = true;
    app.update();

    press_keys_for_one_frame(&mut app, &[KeyCode::AltLeft, KeyCode::KeyT]);
    {
        let panel = app.world().resource::<GameplayPanelState>();
        assert_eq!(panel.section, GameplaySection::CoOpCouncil);
        assert!(
            panel.diplomacy_subpage,
            "Alt+T must open Inter-Town Treaties & Embargoes subpage"
        );
    }
    // Toggle back to Guilds via LMB click on header diplomacy chip, then re-open Treaties via LMB click.
    click_mouse_left_logical(&mut app, diplomacy_chip_center_logical());
    assert!(
        !app.world()
            .resource::<GameplayPanelState>()
            .diplomacy_subpage
    );
    click_mouse_left_logical(&mut app, diplomacy_chip_center_logical());
    assert!(
        app.world()
            .resource::<GameplayPanelState>()
            .diplomacy_subpage
    );

    // 2. Sign MutualGrainCorridor (slot 1), cycle to ArtisanToolCompact (slot 0), and sign (slot 1).
    click_mouse_left_logical(&mut app, action_button_center_logical(1)); // Sign MutualGrainCorridor (0<->1)
    {
        let snap = &app.world().resource::<GameplayPanelState>().snap;
        assert_eq!(snap.active_treaties_count, 1);
        assert_eq!(
            snap.selected_treaty_kind,
            InterTownTradeTreatyKind::MutualGrainCorridor
        );
        assert!((snap.treaty_escrow_total_usd - 48.0).abs() < 0.02);
        assert!(
            snap.diplomacy_provenance
                .as_deref()
                .is_some_and(|p| p.starts_with("treaty#1:"))
        );
    }
    click_mouse_left_logical(&mut app, action_button_center_logical(0)); // Cycle -> ArtisanToolCompact
    click_mouse_left_logical(&mut app, action_button_center_logical(1)); // Sign ArtisanToolCompact (0<->2)
    {
        let snap = &app.world().resource::<GameplayPanelState>().snap;
        assert_eq!(snap.active_treaties_count, 2);
        assert!((snap.treaty_escrow_total_usd - 84.0).abs() < 0.02);
        assert_eq!(
            app.world()
                .resource::<LifeSimHudState>()
                .gameplay_snap
                .intertown_treaties_active,
            2,
            "LifeSimHud Tab 5/5 must mirror active inter-town treaties count"
        );
    }

    // 3. Declare Rival Guild Embargo (slot 2), table Counter-Offer (slot 2), and Arbitrate (slot 3).
    click_mouse_left_logical(&mut app, action_button_center_logical(2)); // Declare embargo (+18.0% spread)
    {
        let snap = &app.world().resource::<GameplayPanelState>().snap;
        assert_eq!(snap.active_embargo_id, Some(1));
        assert_eq!(snap.active_embargo_status, "Active");
        assert_eq!(snap.active_embargo_spread_bps, 1_800);
        assert!(
            snap.diplomacy_provenance
                .as_deref()
                .is_some_and(|p| p.contains("embargo#1:Active"))
        );
    }
    click_mouse_left_logical(&mut app, action_button_center_logical(2)); // Table counter-offer (9.0%)
    {
        let snap = &app.world().resource::<GameplayPanelState>().snap;
        assert_eq!(snap.active_embargo_status, "Counter Tabled");
        assert_eq!(snap.active_embargo_counter_bps, Some(900));
    }
    click_mouse_left_logical(&mut app, action_button_center_logical(3)); // Arbitrate settlement
    let actions_after_arbitration = app
        .world()
        .resource::<GameplayPanelState>()
        .actions_executed;
    {
        let snap = &app.world().resource::<GameplayPanelState>().snap;
        assert!(snap.active_embargo_id.is_none());
        assert_eq!(snap.active_embargo_status, "Arbitrated");
        assert_eq!(snap.embargoes_settled_count, 1);
        assert_eq!(
            app.world()
                .resource::<Expedition>()
                .world
                .rival_guild_embargoes()[0]
                .status,
            EmbargoStatus::ArbitratedSettled
        );
        assert_eq!(
            app.world()
                .resource::<LifeSimHudState>()
                .gameplay_snap
                .embargoes_settled,
            1
        );
    }
    // Re-clicking Arbitrate after settlement is a strict no-op (0 double-apply).
    click_mouse_left_logical(&mut app, action_button_center_logical(3));
    assert_eq!(
        app.world()
            .resource::<GameplayPanelState>()
            .actions_executed,
        actions_after_arbitration,
        "arbitrating an already-settled embargo must never double-apply"
    );

    // 4. Verify 40/40 Multi-Aspect HiDPI layout matrix & live window resize across 16:9, 16:10, 21:9, and 4K 2.0x
    //    with 0 HUD overlap between GameplayPanelRoot and LifeSimHudRoot!
    let matrix = multi_aspect_hidpi_layout_matrix();
    assert_eq!(matrix.len(), 40);
    assert!(matrix.iter().all(|l| l.fits_viewport && l.legible));

    for (phys_w, phys_h, scale) in [
        (1_440_u32, 900_u32, 1.0_f32),
        (1_920, 1_080, 1.0),
        (2_560, 1_600, 1.25),
        (3_440, 1_440, 1.0),
        (3_840, 2_160, 2.0),
    ] {
        {
            let world = app.world_mut();
            let mut win_q = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
            let mut win = win_q.single_mut(world).expect("PrimaryWindow");
            win.resolution.set_scale_factor_override(Some(scale));
            win.resolution.set_physical_resolution(phys_w, phys_h);
        }
        app.update();
        let layout = app.world().resource::<GameplayPanelState>().hidpi_layout;
        assert_eq!(layout.physical_px, [phys_w, phys_h]);
        assert!((layout.scale_factor - scale).abs() < 1e-3);
        assert!(layout.fits_viewport && layout.legible, "{layout:?}");

        // Verify 0 HUD AABB overlap between bottom-left/center GameplayPanelRoot and top-right LifeSimHudRoot.
        let lw = layout.logical_px[0];
        let lh = layout.logical_px[1];
        let (gp_left, gp_bottom, gp_w) = {
            let world = app.world_mut();
            let mut q = world.query_filtered::<&Node, With<GameplayPanelRoot>>();
            let n = q.single(world).expect("GameplayPanelRoot node");
            let val_px = |v: Val| match v {
                Val::Px(p) => p,
                _ => 0.0,
            };
            (val_px(n.left), val_px(n.bottom), val_px(n.width))
        };
        let (ls_right, ls_top, ls_w) = {
            let world = app.world_mut();
            let mut q = world.query_filtered::<&Node, With<LifeSimHudRoot>>();
            let n = q.single(world).expect("LifeSimHudRoot node");
            let val_px = |v: Val| match v {
                Val::Px(p) => p,
                _ => 0.0,
            };
            (val_px(n.right), val_px(n.top), val_px(n.width))
        };
        let gp_rect = [
            gp_left,
            lh - gp_bottom - 248.0,
            gp_left + gp_w,
            lh - gp_bottom,
        ];
        let ls_rect = [lw - ls_right - ls_w, ls_top, lw - ls_right, ls_top + 236.0];
        let x_overlap = (gp_rect[2].min(ls_rect[2]) - gp_rect[0].max(ls_rect[0])).max(0.0);
        let y_overlap = (gp_rect[3].min(ls_rect[3]) - gp_rect[1].max(ls_rect[1])).max(0.0);
        assert_eq!(
            x_overlap * y_overlap,
            0.0,
            "HUD overlap detected at {phys_w}x{phys_h}@{scale}x: gp={gp_rect:?} ls={ls_rect:?}"
        );
    }

    // 5. Verify [F5] / [F9] SLSAVE01 binary round-trip preserves exact InterTownTradeTreaty & RivalGuildEmbargoState
    //    and exact integer-cent & item conservation!
    let (saved_cents, saved_loop, epoch_before) = {
        let exp = app.world().resource::<Expedition>();
        assert_eq!(
            exp.world.economy().accounts.sum_all_balances(),
            exp.world.economy().accounts.total_cents_issued,
            "inter-town treaties & embargo arbitration must preserve exact integer-cent conservation"
        );
        assert!(
            exp.world
                .economy()
                .spoilage
                .check_item_conservation()
                .is_ok()
        );
        (
            exp.world.player_cents(),
            exp.world.gameplay_loop().clone(),
            exp.view_restore_epoch,
        )
    };
    press_keys_for_one_frame(&mut app, &[KeyCode::F5]);
    assert!(save_path.exists());

    // Dissolve treaty #2 post-save to confirm divergence, then press [F9] to restore bit-identically.
    click_mouse_left_logical(&mut app, action_button_center_logical(1));
    assert_eq!(
        app.world()
            .resource::<Expedition>()
            .world
            .active_intertown_treaties()
            .count(),
        1
    );

    press_keys_for_one_frame(&mut app, &[KeyCode::F9]);
    {
        let exp = app.world().resource::<Expedition>();
        assert_eq!(exp.view_restore_epoch, epoch_before + 1);
        assert_eq!(exp.world.player_cents(), saved_cents);
        assert_eq!(exp.world.gameplay_loop(), &saved_loop);
        assert_eq!(exp.world.active_intertown_treaties().count(), 2);
        assert_eq!(exp.world.rival_guild_embargoes().len(), 1);
        assert!(exp.world.rival_guild_embargoes()[0].settled);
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
}
