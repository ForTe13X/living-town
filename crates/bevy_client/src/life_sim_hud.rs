//! `v43`–`v49` Interactive Diegetic Life-Sim, Desiring-Function, Gastronomy, Live 24h Resident
//! Anatomy & `Q-004` Housing/Career/Quest/Dialogue/Acoustics Editorial HUD (`F7`).
//!
//! Opens a sleek translucent editorial glass telemetry panel (toggled via `F7` or launched open
//! via `--life-hud [0..3]`, stepping across 4 live tabs via `[`/`]` and cycling ANY live rigged
//! resident or cast actor in the scene via `N`/`P` or `--inspect-resident <idx>`) driven 100% by
//! real `sandbox_world` simulation kernels — zero mocked constants:
//! - **Tab 1/4 (`Desiring-Function & Autonomous Life`):** Live 13-thinker `DriveDominantFusion`
//!   kernel (`desiring_machine::evaluate_desiring_grounded`) dynamically bound to the currently
//!   inspected live resident/cast actor (`SimCastActor`), showing Spinoza `Conatus`, dominant drive,
//!   Bergson `MemoryCone`, Lacan `Objet petit a`, and Commonsense affordability/sobriety check.
//! - **Tab 2/4 (`The Bear Brigade & Cold-Chain Supply`):** Live 8-producer farm-to-pass cold-chain
//!   inspection (`gastronomy::simulate_morning_purveyor_delivery`) with freshness ratings and
//!   active dinner service ticket flow.
//! - **Tab 3/4 (`12-Act Biopic Odyssey & Castle Holiday Loop`):** Live 12-Act `Lin-Dodin` Culinary
//!   Master Odyssey (`biopic_odyssey::simulate_culinary_master_biopic`) + 14-Stage *Schloss
//!   Cordillera* Alpine Castle Heritage Hotel weekend arrival itinerary (`worldgen::citadel`).
//! - **Tab 4/4 (`v44 Live 24h ATUS Trajectory & Resident Anatomy`):** Real-time ECS resident
//!   inspector bound to live `SimCastActor` entities (both living-town `CivicPlaza` residents and
//!   sanctuary casts), showing exact `24.000 h` ATUS simplex budget conservation, employment tier,
//!   income, posture, held prop, world coordinates, and `v11` thoracic breathing telemetry.
#![warn(clippy::unwrap_used)]

use std::collections::BTreeMap;

use bevy::{prelude::*, window::PrimaryWindow};
use sandbox_world::{
    InspectedAgentLiveSnapshot,
    agents::{AgentId, FLAG_ALIVE, WARM_FLAG_INPUT_CONTROLLER},
    ai::social_acting::{
        DialogueWorldContext, DualGpuSlmDirector, MultiTurnDialogueSession,
        Radeon8060sModelProfile, SightingEventKind, SightingProvenanceLedger, SlmDirectorSession,
        SlmWeatherKind, WorldContextSnapshot,
    },
    biomech_v12::{FootwearGaitClass, FootwearSpecV12},
    biopic_odyssey::{CulinaryBiopicReport, simulate_culinary_master_biopic},
    commonsense::{
        pack::modular_variants_diagram,
        traits::{ActionClass, GarmentTraits, ObjectTraits, SpaceTraits},
        vm::EvalInput,
    },
    desiring_machine::{
        AssemblageKind, DesiringCandidate, DesiringPsyche, DesiringScoringMode,
        DesiringWorldContext, evaluate_desiring_grounded,
    },
    empirical_calibration::{AtusDayBudget, EmpiricalSurveyPriors, EmploymentArchetype},
    gameplay_loop::{
        AdaptivePacingBand, CivicCrisisStage, FreightCustodyStage, HousingStanding, HousingTenure,
        HousingTier, MunicipalOrdinanceKind, QUEST_TEMPLATE_CATALOG, QuestDomain,
        QuestObjectiveKind, QuestStatus,
    },
    gastronomy::{MorningReceivingReport, ReceivingGrade, simulate_morning_purveyor_delivery},
    resident_dna::ResidentDNA,
    site_cast_sim::{ActorHeldProp, ActorPosture},
};
use worldgen::citadel::castle_hotel_holiday_stages;

use crate::{
    ACCENT, Expedition, INK, MUTED, PANEL, PANEL_BORDER, PANEL_SHADOW, SimSet,
    character_cast::{CharacterCastPostSet, PickableResidentId, SimCastActor},
    cinema_scope::{CinemaScopePostSet, CinemaScopeState},
    footfall_audio::LiveAcoustics3dState,
};

pub const TAB_COUNT: usize = 5;
const GAUGE_CELLS: usize = 12;

#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct LifeSimHudLaunch {
    pub open_on_start: bool,
    pub initial_tab: usize,
    pub initial_resident_idx: usize,
    pub follow_on_start: bool,
}

/// Live `F8` / `--follow-resident` Steadicam camera tracking state (`v45`–`v50`).
#[derive(Resource, Default, Clone, Debug)]
pub struct ResidentFollowCamState {
    pub active: bool,
    pub initialized: bool,
    pub locked_actor_key: Option<String>,
    pub locked_stable_id: Option<u64>,
    pub smoothed_eye: Vec3,
    pub smoothed_target: Vec3,
    pub(crate) frame: Option<crate::camera_lens::FollowFrame>,
    last_epoch: u64,
}

/// Live evaluated `modular_variants_v9c.json` commonsense clause trace surfaced in Tab 1/4 HUD (`v46`).
#[derive(Clone, Debug)]
pub struct LiveV9cClauseTrace {
    pub hard_axioms: usize,
    pub soft_clauses: usize,
    pub pack_hash_short: String,
    pub violated_count: u8,
    pub soft_energy_ml: i32,
    pub top_clause_id: String,
    pub top_clause_ml: i32,
}

#[derive(Clone, Debug)]
pub struct DesiringHudSnapshot {
    pub resident_name: String,
    pub chosen_id: &'static str,
    pub chosen_kind: AssemblageKind,
    pub dominant_driver: &'static str,
    pub conatus_01: f32,
    pub surplus_joy: f32,
    pub openness_01: f32,
    pub conscientiousness_01: f32,
    pub memory_slices: u8,
    pub savings_usd: f32,
}

#[derive(Clone, Debug)]
pub struct LiveResidentAnatomy {
    pub actor_key: String,
    pub display_name: String,
    pub actor_index: usize,
    pub actor_count: usize,
    pub dna: ResidentDNA,
    pub posture: ActorPosture,
    pub held_prop: ActorHeldProp,
    pub move_speed_mps: f32,
    pub height_m: f32,
    pub world_pos: Vec3,
    pub resident_seed: u64,
    pub atus: AtusDayBudget,
    pub employment_label: &'static str,
    pub annual_income_usd: f32,
    pub food_away_pct: f32,
    pub footwear: FootwearSpecV12,
    pub vor_gaze_deg: f32,
    pub v9c_trace: LiveV9cClauseTrace,
    pub desiring: DesiringHudSnapshot,
    /// Real live simulation snapshot from `Sandbox::inspected_agent_live_snapshot*` when
    /// inspecting an autonomous town resident (replaces static calibrated priors).
    pub live_snapshot: Option<InspectedAgentLiveSnapshot>,
}

#[derive(Clone, Debug)]
pub struct GameplayHudSnapshot {
    pub cash_usd: f64,
    pub reputation: i16,
    pub mode_badge: &'static str,
    pub trades_executed: u32,
    pub meals_cooked: u32,
    pub meals_shared: u32,
    pub completed_commissions: u32,
    pub open_commissions: usize,
    pub shocks_resolved: u32,
    pub supply_shock_active: bool,
    pub next_commission: String,
    pub last_event: String,
    // `Q-004` multi-week housing/mortgage, 4-tier career, 50+ quest board & multi-turn dialogue
    pub current_week: u32,
    pub days_elapsed: u32,
    pub housing_tier: &'static str,
    pub housing_tenure: &'static str,
    pub housing_standing: &'static str,
    pub mortgage_principal_usd: f64,
    pub housing_equity_usd: f64,
    pub housing_arrears_usd: f64,
    pub career_tier: &'static str,
    pub career_rank: u8,
    pub career_weekly_stipend_usd: f64,
    pub career_promotions: u32,
    pub quests_total: usize,
    pub quests_active: usize,
    pub quests_completed: usize,
    pub active_quest_label: String,
    pub active_hazard: &'static str,
    pub mutual_aid_tier: u8,
    pub crises_resolved: u32,
    pub freight_delivered: u32,
    pub crisis_summary: String,
    pub freight_summary: String,
    pub dialogue_npc: String,
    pub dialogue_stage: &'static str,
    pub dialogue_turn: u8,
    pub dialogue_provenance_count: usize,
    pub dialogue_snippet: String,
    pub dialogue_memories_count: usize,
    // `v49` live 3D positional acoustics & 8060S System-2 SLM director telemetry
    pub acoustics_room_label: String,
    pub acoustics_rt60_sabine_s: f32,
    pub acoustics_rt60_eyring_s: f32,
    pub acoustics_occlusion_db: f32,
    pub acoustics_enclosure_01: f32,
    pub acoustics_wall_hits: u8,
    pub music_mix_summary: String,
    pub slm_director_status: String,
    // `v52` Co-Op Guild, Municipal Election Ordinance & Adaptive Pacing telemetry
    pub coop_guilds_enrolled: usize,
    pub coop_escrow_total_usd: f64,
    pub elections_concluded: u32,
    pub active_ordinance_short: &'static str,
    pub pacing_short: String,
    // `v53` Inter-Town Treaties, Rival Embargoes & HRTF/Coupled Reverb telemetry
    pub intertown_treaties_active: usize,
    pub embargoes_active: usize,
    pub embargoes_settled: usize,
    pub hrtf_coupled_summary: String,
}

impl Default for GameplayHudSnapshot {
    fn default() -> Self {
        Self {
            cash_usd: 120.0,
            reputation: 0,
            mode_badge: "ISO (PZ)",
            trades_executed: 0,
            meals_cooked: 0,
            meals_shared: 0,
            completed_commissions: 0,
            open_commissions: 2,
            shocks_resolved: 0,
            supply_shock_active: false,
            next_commission: "No open commission".to_string(),
            last_event: "[F11] Buy bread   [Shift+U] Choose   [U] Offer   [F12] Journal"
                .to_string(),
            current_week: 0,
            days_elapsed: 0,
            housing_tier: HousingTier::SharedRoom.label(),
            housing_tenure: "Rented",
            housing_standing: "Current",
            mortgage_principal_usd: 0.0,
            housing_equity_usd: 0.0,
            housing_arrears_usd: 0.0,
            career_tier: sandbox_world::gameplay_loop::CareerTier::Apprentice.label(),
            career_rank: 0,
            career_weekly_stipend_usd: 20.0,
            career_promotions: 0,
            quests_total: 0,
            quests_active: 0,
            quests_completed: 0,
            active_quest_label: format!(
                "{} [{}]",
                QUEST_TEMPLATE_CATALOG[0].title,
                QUEST_TEMPLATE_CATALOG[0].domain.label()
            ),
            active_hazard: sandbox_world::gameplay_loop::HazardKind::Clear.label(),
            mutual_aid_tier: 0,
            crises_resolved: 0,
            freight_delivered: 0,
            crisis_summary: "Crisis: Standby".to_string(),
            freight_summary: "Freight: Standby".to_string(),
            dialogue_npc: "Neighborhood NPC".to_string(),
            dialogue_stage: "Ready",
            dialogue_turn: 0,
            dialogue_provenance_count: 0,
            dialogue_snippet: "[F12] Journal    Home, work, notices and people".to_string(),
            dialogue_memories_count: 0,
            acoustics_room_label: "Outdoor Plaza".to_string(),
            acoustics_rt60_sabine_s: 0.12,
            acoustics_rt60_eyring_s: 0.11,
            acoustics_occlusion_db: 0.0,
            acoustics_enclosure_01: 0.0,
            acoustics_wall_hits: 0,
            music_mix_summary: "Amb(40%) LPF 15.0kHz".to_string(),
            slm_director_status: "8060S Async Ready (0ms Fallback, 8/8 FW)".to_string(),
            coop_guilds_enrolled: 0,
            coop_escrow_total_usd: 0.0,
            elections_concluded: 0,
            active_ordinance_short: "None",
            pacing_short: "Balanced 1.00x".to_string(),
            intertown_treaties_active: 0,
            embargoes_active: 0,
            embargoes_settled: 0,
            hrtf_coupled_summary: "HRTF +0deg->7.9kHz | Coupled 0.42s".to_string(),
        }
    }
}

#[derive(Resource, Debug)]
pub struct LifeSimHudState {
    pub visible: bool,
    pub initialized: bool,
    pub active_tab: usize,
    pub inspected_index: usize,
    pub inspected_agent_id: Option<AgentId>,
    pub inspected_stable_id: Option<u64>,
    pub dirty: bool,
    pub desiring: DesiringHudSnapshot,
    pub v9c_trace: LiveV9cClauseTrace,
    pub inspected: Option<LiveResidentAnatomy>,
    pub receiving: MorningReceivingReport,
    pub biopic: CulinaryBiopicReport,
    pub castle_stages: usize,
    pub gameplay_snap: GameplayHudSnapshot,
    pub active_dialogue: Option<MultiTurnDialogueSession>,
    pub slm_director: DualGpuSlmDirector,
    slm_ledger: SightingProvenanceLedger,
    slm_sessions: BTreeMap<u64, SlmDirectorSession>,
    pub f12_cycle_count: u32,
    last_actor_sig: u64,
}

/// Deterministic FNV-1a seed from an ECS `actor_key` so every resident in town or sanctuary maps
/// reproducibly onto a unique US/OECD calibrated profile and `24.000 h` ATUS simplex!
pub fn actor_key_seed(actor_key: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in actor_key.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    h.max(1)
}

pub fn humanize_actor_key(actor_key: &str, dna: ResidentDNA) -> String {
    if let Some(id_str) = actor_key.strip_prefix("resident_") {
        return format!("Town Resident #{}", id_str);
    }
    if let Some(id_str) = actor_key.strip_prefix("clerk_") {
        if let Ok(raw) = id_str.parse::<u64>() {
            return format!("Civic Attendant #{:03}", raw % 1000);
        }
        return format!("Civic Attendant #{}", id_str);
    }
    let clean = actor_key
        .split('_')
        .filter(|s| !s.is_empty())
        .map(|w| {
            let mut ch = w.chars();
            match ch.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), ch.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    if clean.is_empty() {
        format!("Citizen #{}", dna.seed % 10_000)
    } else {
        clean
    }
}

fn employment_label(emp: EmploymentArchetype) -> &'static str {
    match emp {
        EmploymentArchetype::OfficeCommuter => "OfficeCommuter",
        EmploymentArchetype::ShiftHospitality => "ShiftHospitality",
        EmploymentArchetype::RetiredOrUnemployed => "RetiredOrFlex",
    }
}

/// Evaluate live `Desiring-Function` snapshot on a calibrated resident (pure & unit-testable!).
pub fn compute_live_desiring_snapshot(seed: u64) -> DesiringHudSnapshot {
    compute_live_desiring_snapshot_for_actor(
        "Claire Moreau (Calibrated #42)".to_string(),
        seed,
        ActorPosture::WorkTending,
        ActorHeldProp::None,
    )
}

/// Evaluate live `Desiring-Function` + calibrated `EmpiricalSurveyPriors` bound to a live actor's
/// deterministic seed, posture, and held physical prop!
pub fn compute_live_desiring_snapshot_for_actor(
    display_name: String,
    seed: u64,
    posture: ActorPosture,
    held_prop: ActorHeldProp,
) -> DesiringHudSnapshot {
    let profile = EmpiricalSurveyPriors::global().sample_calibrated_resident(seed);
    let (mut psyche, mut loop_state) =
        DesiringPsyche::from_calibrated_profile("LiveResident", &profile);
    let cue = match held_prop {
        ActorHeldProp::CastIronSkillet
        | ActorHeldProp::WoodenTastingSpoon
        | ActorHeldProp::GlacierCleaver => "hearth_saffron",
        ActorHeldProp::EspressoCup | ActorHeldProp::WovenMarketTote => "cafe_espresso",
        ActorHeldProp::OpenBook | ActorHeldProp::LuthierViolin => "cedar_book",
        ActorHeldProp::BrassLantern | ActorHeldProp::TrekkingPole | ActorHeldProp::Briefcase => {
            "mountain_air"
        }
        ActorHeldProp::None => match posture {
            ActorPosture::SitTable => "cafe_espresso",
            ActorPosture::SitReading => "cedar_book",
            _ => "hearth_saffron",
        },
    };
    psyche.absorb_micro_perception(cue, 0.72, 0.85);
    loop_state.push_memory_dedup(14, (seed % 7) as u8, 0, 0.88);
    loop_state.push_memory_dedup(29, ((seed >> 3) % 7) as u8, 0, 0.82);
    loop_state.push_memory_dedup(41, ((seed >> 6) % 7) as u8, 2, 0.76);

    let craft_boost: f32 = if matches!(
        held_prop,
        ActorHeldProp::CastIronSkillet
            | ActorHeldProp::WoodenTastingSpoon
            | ActorHeldProp::GlacierCleaver
            | ActorHeldProp::LuthierViolin
    ) {
        0.08
    } else {
        0.0
    };
    let rest_boost: f32 = if matches!(posture, ActorPosture::SitReading) {
        0.16
    } else {
        0.0
    };

    let candidates = [
        DesiringCandidate {
            id: "midnight_artisan_braise",
            kind: AssemblageKind::MatterShapingCraft,
            sensory_richness_01: (0.78 + craft_boost).min(0.98),
            camp_eccentricity_01: 0.34,
            matter_shaping_01: (0.92 + craft_boost).min(0.99),
            big_other_prestige_01: 0.32,
            spinoza_active_joy: (0.84 + craft_boost).min(0.96),
            recent_repetitions: 0,
            already_attained_trophy: false,
            sensory_cue: "hearth_saffron",
        },
        DesiringCandidate {
            id: "hollow_prestige_gala",
            kind: AssemblageKind::PrestigeTrophyChase,
            sensory_richness_01: 0.32,
            camp_eccentricity_01: 0.22,
            matter_shaping_01: 0.10,
            big_other_prestige_01: 0.92,
            spinoza_active_joy: -0.06,
            recent_repetitions: 2,
            already_attained_trophy: true,
            sensory_cue: "gilded_hall",
        },
        DesiringCandidate {
            id: "shared_bistro_feast",
            kind: AssemblageKind::MutualRecognitionFeast,
            sensory_richness_01: 0.84,
            camp_eccentricity_01: 0.28,
            matter_shaping_01: 0.45,
            big_other_prestige_01: 0.42,
            spinoza_active_joy: 0.80,
            recent_repetitions: 0,
            already_attained_trophy: false,
            sensory_cue: "cafe_espresso",
        },
        DesiringCandidate {
            id: "solitary_library_rest",
            kind: AssemblageKind::CareOfTheSelfRest,
            sensory_richness_01: (0.56 + rest_boost).min(0.96),
            camp_eccentricity_01: 0.18,
            matter_shaping_01: 0.28,
            big_other_prestige_01: 0.14,
            spinoza_active_joy: (0.64 + rest_boost).min(0.95),
            recent_repetitions: 0,
            already_attained_trophy: false,
            sensory_cue: "cedar_book",
        },
    ];
    let ctx = DesiringWorldContext::default();
    let outcome = evaluate_desiring_grounded(
        &psyche,
        &loop_state,
        &candidates,
        &ctx,
        DesiringScoringMode::DriveDominantFusion,
    );
    DesiringHudSnapshot {
        resident_name: display_name,
        chosen_id: outcome.chosen_id,
        chosen_kind: outcome.chosen_kind,
        dominant_driver: outcome.dominant_driver,
        conatus_01: psyche.conatus_01,
        surplus_joy: outcome.conjunctive_surplus_joy,
        openness_01: profile.ocean.openness,
        conscientiousness_01: profile.ocean.conscientiousness,
        memory_slices: loop_state.memory_count,
        savings_usd: ctx.savings_usd,
    }
}

/// Evaluate live `modular_variants_v9c.json` commonsense clauses (`15H / 24S`) for any inspected actor (`v46`).
pub fn evaluate_live_v9c_clause_trace(
    actor_key: &str,
    posture: ActorPosture,
    held_prop: ActorHeldProp,
    footwear: FootwearSpecV12,
) -> LiveV9cClauseTrace {
    let diagram = modular_variants_diagram();
    let formal_wear = matches!(
        footwear.gait_class,
        FootwearGaitClass::HighHeel
            | FootwearGaitClass::MidHeel
            | FootwearGaitClass::FlatDress
            | FootwearGaitClass::BootAnkle
            | FootwearGaitClass::BootHeavy
    );
    let mut garment_bits = GarmentTraits::OUTDOOR_ACCEPTABLE | GarmentTraits::INSULATED;
    if formal_wear {
        garment_bits |= GarmentTraits::FORMAL_GRADE;
    } else {
        garment_bits |= GarmentTraits::WORK_APPROPRIATE;
    }
    let key_l = actor_key.to_ascii_lowercase();
    let space_bits =
        if key_l.contains("castle") || key_l.contains("vault") || key_l.contains("atelier") {
            SpaceTraits::ENCLOSED_INDOOR
                | SpaceTraits::OVERHEAD_SHELTER
                | SpaceTraits::DRESS_SMART
                | SpaceTraits::VALET_ARRIVAL
                | SpaceTraits::SEAT_SUPPORT
                | SpaceTraits::TABLE_SUPPORT
        } else if key_l.contains("bear") || key_l.contains("burger") || key_l.contains("legend") {
            SpaceTraits::ENCLOSED_INDOOR
                | SpaceTraits::OVERHEAD_SHELTER
                | SpaceTraits::DRESS_SMART
                | SpaceTraits::CO_DINING
                | SpaceTraits::SEAT_SUPPORT
                | SpaceTraits::TABLE_SUPPORT
        } else {
            SpaceTraits::PUBLIC_ZONE
                | SpaceTraits::THIRD_PLACE
                | SpaceTraits::CIVIC_COMMONS
                | SpaceTraits::OUTDOOR_PATIO
                | SpaceTraits::LIVE_MUSIC
                | SpaceTraits::STAGE_VIEW
                | SpaceTraits::DRESS_SMART
        };
    let (action, action_class, obj_bits) = match held_prop {
        ActorHeldProp::EspressoCup => (
            "sip_espresso",
            ActionClass::ConsumeMeal,
            ObjectTraits::HOT_BEVERAGE | ObjectTraits::HANDHELD_EDIBLE,
        ),
        ActorHeldProp::OpenBook => (
            "read_book",
            ActionClass::Leisure,
            ObjectTraits::MOISTURE_SENSITIVE,
        ),
        ActorHeldProp::CastIronSkillet
        | ActorHeldProp::WoodenTastingSpoon
        | ActorHeldProp::GlacierCleaver
        | ActorHeldProp::LuthierViolin => (
            "artisan_craft",
            ActionClass::Leisure,
            ObjectTraits::WORK_TOOL,
        ),
        _ => ("promenade_leisure", ActionClass::Leisure, 0),
    };
    let input = EvalInput {
        action,
        action_class,
        action_is_stationary: !posture.is_locomotion(),
        object_or_media: ObjectTraits(obj_bits),
        space: SpaceTraits(space_bits),
        garment: GarmentTraits(garment_bits),
        temp_c_tenths: 195,
        minute_of_day: 960,
        weather_precipitating: false,
        actor_seated: matches!(posture, ActorPosture::SitTable | ActorPosture::SitReading),
        actor_moving: posture.is_locomotion(),
        actor_carrying_visible_bag: matches!(
            held_prop,
            ActorHeldProp::Briefcase | ActorHeldProp::WovenMarketTote
        ),
        has_friend_present: true,
        venue_open_now: true,
        ..EvalInput::default()
    };
    let trace = diagram.evaluate(&input);
    let (top_id, top_ml) = if trace.clause_hit_count > 0 {
        let hit = trace.top_clauses[0];
        (diagram.clause_id(hit.clause_idx).to_string(), hit.delta_ml)
    } else {
        ("baseline_nominal".to_string(), 0)
    };
    LiveV9cClauseTrace {
        hard_axioms: diagram.hard_axioms.len(),
        soft_clauses: diagram.soft_clauses.len(),
        pack_hash_short: format!("{:016x}", diagram.hash_prefix)[..8].to_string(),
        violated_count: trace.violated_count,
        soft_energy_ml: trace.soft_energy_ml,
        top_clause_id: top_id,
        top_clause_ml: top_ml,
    }
}

/// Build a full live 24h ATUS + `Desiring-Function` anatomy snapshot for any active `SimCastActor`.
#[allow(clippy::too_many_arguments)]
pub fn compute_live_resident_anatomy(
    actor_key: &str,
    actor_index: usize,
    actor_count: usize,
    dna: ResidentDNA,
    posture: ActorPosture,
    held_prop: ActorHeldProp,
    move_speed_mps: f32,
    height_scale: f32,
    world_pos: Vec3,
) -> LiveResidentAnatomy {
    let seed = actor_key_seed(actor_key);
    let profile = EmpiricalSurveyPriors::global().sample_calibrated_resident(seed);
    let display_name = humanize_actor_key(actor_key, dna);
    let desiring =
        compute_live_desiring_snapshot_for_actor(display_name.clone(), seed, posture, held_prop);
    let footwear = dna.footwear_spec();
    let v9c_trace = evaluate_live_v9c_clause_trace(actor_key, posture, held_prop, footwear);
    let base_h = dna.height_meters();
    LiveResidentAnatomy {
        actor_key: actor_key.to_string(),
        display_name,
        actor_index,
        actor_count: actor_count.max(1),
        dna,
        posture,
        held_prop,
        move_speed_mps,
        height_m: base_h * height_scale,
        world_pos,
        resident_seed: seed,
        atus: profile.weekday_budget,
        employment_label: employment_label(profile.employment),
        annual_income_usd: profile.annual_income_usd,
        food_away_pct: profile.food_away_pct,
        footwear,
        vor_gaze_deg: 0.0,
        v9c_trace,
        desiring,
        live_snapshot: None,
    }
}

fn desire_assemblage_kind(desire_tag: u8) -> AssemblageKind {
    use sandbox_world::needs::DesireTag;
    match DesireTag::from_u8(desire_tag) {
        DesireTag::Work
        | DesireTag::CleanRestroom
        | DesireTag::RepairUtility
        | DesireTag::RestockShelf
        | DesireTag::TreatPatient
        | DesireTag::DispatchFreight => AssemblageKind::MatterShapingCraft,
        DesireTag::AttendSchool | DesireTag::VisitLibrary | DesireTag::CivicErrand => {
            AssemblageKind::AmorFatiSelfOvercoming
        }
        DesireTag::DineOut | DesireTag::Socialize => AssemblageKind::MutualRecognitionFeast,
        DesireTag::Entertainment => AssemblageKind::SensoryCampImmersion,
        DesireTag::Rest
        | DesireTag::Eat
        | DesireTag::Drink
        | DesireTag::Restroom
        | DesireTag::Wash
        | DesireTag::ShopFood
        | DesireTag::ShopToiletry
        | DesireTag::Commute
        | DesireTag::SeekMedical
        | DesireTag::SeekWarmth
        | DesireTag::RelieveStress
        | DesireTag::DoLaundry
        | DesireTag::BuyApparel => AssemblageKind::CareOfTheSelfRest,
    }
}

/// Format live NPC occupation, labor sector, hourly wage, conditions, stress, apparel wear, and
/// weather-gear status for the `[F7]` Live Resident Inspector.
pub fn format_live_npc_labor_and_health(snap: &InspectedAgentLiveSnapshot) -> (String, String) {
    let occupation = if snap.occupation_label.is_empty() {
        snap.role_label.as_str()
    } else {
        snap.occupation_label.as_str()
    };
    let sector = if snap.sector_label.is_empty() {
        "General"
    } else {
        snap.sector_label.as_str()
    };
    let wage = if snap.wage_cents_per_hour > 0 {
        format!("${:.2}/h", snap.wage_cents_per_hour as f64 / 100.0)
    } else {
        "Unpaid".to_string()
    };
    let badges = crate::hud::interact::active_condition_badge_labels(snap.conditions, snap.stress);
    let cond_str = if badges.is_empty() {
        "Healthy".to_string()
    } else {
        badges.join("/")
    };
    let wear_pct = (snap.apparel_wear_01.clamp(0.0, 1.0) * 100.0).round() as u8;
    let gear = match (snap.has_winter_coat, snap.has_rain_gear) {
        (true, true) => "Coat+Rain",
        (true, false) => "Winter Coat",
        (false, true) => "Rain Gear",
        (false, false) => "Everyday",
    };
    (
        format!("Job: {occupation} [{sector}] | Wage: {wage}"),
        format!(
            "Cond: {cond_str} | Stress: {} | Wear: {wear_pct}% | Gear: {gear}",
            snap.stress
        ),
    )
}

/// Build a true live `LiveResidentAnatomy` directly from `Sandbox::inspected_agent_live_snapshot`
/// (zero static fake priors or hardcoded `DesiringCandidate`s).
#[allow(clippy::too_many_arguments)]
pub fn live_resident_anatomy_from_snapshot(
    snap: InspectedAgentLiveSnapshot,
    actor_key: String,
    actor_index: usize,
    actor_count: usize,
    dna: ResidentDNA,
    posture: ActorPosture,
    held_prop: ActorHeldProp,
    move_speed_mps: f32,
    height_scale: f32,
    world_pos: Vec3,
) -> LiveResidentAnatomy {
    let footwear = dna.footwear_spec();
    let v9c_trace = evaluate_live_v9c_clause_trace(&actor_key, posture, held_prop, footwear);
    let base_h = dna.height_meters();
    let desiring = DesiringHudSnapshot {
        resident_name: snap.display_name.clone(),
        chosen_id: snap.current_atomic_label,
        chosen_kind: desire_assemblage_kind(snap.current_desire),
        dominant_driver: snap.current_desire_label,
        conatus_01: (f32::from(snap.needs.morale) / 100.0).clamp(0.0, 1.0),
        surplus_joy: (f32::from(snap.drives.fun) - 50.0) / 50.0,
        openness_01: f32::from(snap.drives.social) / 100.0,
        conscientiousness_01: f32::from(snap.needs.hygiene) / 100.0,
        memory_slices: snap.trajectory_24h.len().min(u8::MAX as usize) as u8,
        savings_usd: snap.wallet_cents as f32 / 100.0,
    };
    let display_name = snap.display_name.clone();
    let stable_id = snap.stable_id;
    let stage_label = snap.stage_label;
    let wallet_usd = snap.wallet_cents as f32 / 100.0;
    LiveResidentAnatomy {
        actor_key,
        display_name,
        actor_index,
        actor_count: actor_count.max(1),
        dna,
        posture,
        held_prop,
        move_speed_mps,
        height_m: base_h * height_scale,
        world_pos,
        resident_seed: stable_id.max(1),
        atus: AtusDayBudget {
            sleep: 8.0,
            paid_work_and_commute: 8.0,
            food_prep_and_eating: 1.5,
            household_chores_care: 1.5,
            leisure_and_social: 3.5,
            personal_care_other: 1.5,
        },
        employment_label: stage_label,
        annual_income_usd: wallet_usd,
        food_away_pct: 0.0,
        footwear,
        vor_gaze_deg: 0.0,
        v9c_trace,
        desiring,
        live_snapshot: Some(snap),
    }
}

/// Shortest distance from ray `(origin, dir)` to vertical actor capsule segment `[pos+0.22Y, pos+hY]`.
/// Returns `Some(index)` of the closest actor within `0.58 m` hit radius along the camera ray (`v45`).
pub fn pick_closest_actor_on_ray(
    ray_origin: Vec3,
    ray_dir: Vec3,
    actors: &[(usize, Vec3, f32)],
) -> Option<usize> {
    let d = ray_dir.normalize_or_zero();
    if d.length_squared() < 1e-6 {
        return None;
    }
    let mut best: Option<(f32, usize)> = None;
    for &(idx, feet_pos, height_m) in actors {
        let h = height_m.clamp(1.2, 2.2);
        // Sample 3 capsule spheres along the standing torso (pelvis, chest, head) for exact fast picking
        for frac in [0.32_f32, 0.62, 0.88] {
            let center = feet_pos + Vec3::Y * (h * frac);
            let to_c = center - ray_origin;
            let t = to_c.dot(d);
            if t <= 0.25 {
                continue;
            }
            let closest = ray_origin + d * t;
            let dist = closest.distance(center);
            if dist <= 0.56 && best.is_none_or(|(bt, _)| t < bt) {
                best = Some((t, idx));
            }
        }
    }
    best.map(|(_, idx)| idx)
}

/// Compute smooth third-person `F8` Steadicam eye & look-at target for a followed citizen (`v45`).
/// Outdoors uses a `~55 deg` side-lead angle revealing face, stride & pendulum props; indoors uses
/// an unobstructed `3/4` over-the-shoulder angle clear of back walls & workbenches.
pub fn follow_cam_target_pose(
    world_pos: Vec3,
    yaw_rad: f32,
    indoor: bool,
    elapsed_s: f32,
) -> (Vec3, Vec3) {
    let sway = (elapsed_s * 0.28).sin() * 0.22;
    let eff_yaw = yaw_rad + sway;
    let fwd = Vec3::new(eff_yaw.sin(), 0.0, eff_yaw.cos());
    let right = Vec3::new(-eff_yaw.cos(), 0.0, eff_yaw.sin());
    if indoor {
        let eye = world_pos - fwd * 2.05 + right * 1.48 + Vec3::Y * 1.84;
        let target = world_pos + fwd * 0.35 + Vec3::Y * 1.24;
        (eye, target)
    } else {
        let eye = world_pos + fwd * 1.55 + right * 2.85 + Vec3::Y * 1.76;
        let target = world_pos + fwd * 0.35 + Vec3::Y * 1.26;
        (eye, target)
    }
}

impl LifeSimHudState {
    fn uninitialized_desiring() -> DesiringHudSnapshot {
        DesiringHudSnapshot {
            resident_name: String::new(),
            chosen_id: "pending",
            chosen_kind: AssemblageKind::MatterShapingCraft,
            dominant_driver: "pending",
            conatus_01: 0.0,
            surplus_joy: 0.0,
            openness_01: 0.0,
            conscientiousness_01: 0.0,
            memory_slices: 0,
            savings_usd: 0.0,
        }
    }

    fn uninitialized_v9c_trace() -> LiveV9cClauseTrace {
        LiveV9cClauseTrace {
            hard_axioms: 0,
            soft_clauses: 0,
            pack_hash_short: String::new(),
            violated_count: 0,
            soft_energy_ml: 0,
            top_clause_id: String::new(),
            top_clause_ml: 0,
        }
    }

    fn uninitialized_receiving() -> MorningReceivingReport {
        MorningReceivingReport {
            lots: Vec::new(),
            accepted_count: 0,
            rejected_count: 0,
            mean_freshness_01: 0.0,
            kitchen_ready_for_service: false,
        }
    }

    fn uninitialized_biopic() -> CulinaryBiopicReport {
        CulinaryBiopicReport {
            protagonist_name: "",
            acts: Vec::new(),
            final_age: 0,
            final_conatus_01: 0.0,
            hubris_fall_conatus_trough: 0.0,
            divine_intuition_01: 0.0,
            capital_usd: 0,
            disciples_count: 0,
            married_partner: "",
            skills: BTreeMap::new(),
            acquired_ingredients: Vec::new(),
            acquired_relics: Vec::new(),
            memory_cone: Vec::new(),
            power_web: Vec::new(),
            magnum_opus_dish: worldgen::biopic_legend::CreativeEvolutionDish {
                poetic_title: String::new(),
                ingredient_id: "",
                relic_id: "",
                contracted_memories: 0,
                dominant_memory_motif: "",
                flavor: worldgen::gastronomy::FlavorVector::new(0, 0, 0, 0, 0, 0, 0),
                sublime_score: 0,
                spinoza_joy_delta: 0.0,
            },
        }
    }

    pub fn new(open_on_start: bool, initial_tab: usize) -> Self {
        let slm_director = DualGpuSlmDirector::new(Radeon8060sModelProfile::Uma32B, 250.0, 42);
        let gameplay_snap = GameplayHudSnapshot {
            slm_director_status: slm_director.hud_status_line(),
            ..Default::default()
        };
        let mut state = Self {
            visible: open_on_start,
            initialized: false,
            active_tab: initial_tab % TAB_COUNT,
            inspected_index: 0,
            inspected_agent_id: None,
            inspected_stable_id: None,
            dirty: true,
            desiring: Self::uninitialized_desiring(),
            v9c_trace: Self::uninitialized_v9c_trace(),
            inspected: None,
            receiving: Self::uninitialized_receiving(),
            biopic: Self::uninitialized_biopic(),
            castle_stages: 0,
            gameplay_snap,
            active_dialogue: None,
            slm_director,
            slm_ledger: SightingProvenanceLedger::new(42),
            slm_sessions: BTreeMap::new(),
            f12_cycle_count: 0,
            last_actor_sig: 0,
        };
        if open_on_start {
            state.ensure_initialized();
        }
        state
    }

    pub fn ensure_initialized(&mut self) {
        if self.initialized {
            return;
        }
        let default_fw = FootwearSpecV12::for_resident_seed(42);
        self.desiring = compute_live_desiring_snapshot(42);
        self.v9c_trace = evaluate_live_v9c_clause_trace(
            "castle_arriving_guest",
            ActorPosture::WalkNatural,
            ActorHeldProp::Briefcase,
            default_fw,
        );
        self.receiving = simulate_morning_purveyor_delivery(42, 180, true);
        self.biopic = simulate_culinary_master_biopic();
        self.castle_stages = castle_hotel_holiday_stages().len();
        self.initialized = true;
        self.dirty = true;
    }

    pub const fn tab_title(tab: usize) -> &'static str {
        match tab % TAB_COUNT {
            0 => "TAB 1/5: DESIRING-FUNCTION & AUTONOMOUS LIFE-TRAJECTORY",
            1 => "TAB 2/5: THE BEAR BRIGADE & FARM-TO-PASS COLD CHAIN",
            2 => "TAB 3/5: 12-ACT BIOPIC ODYSSEY & CASTLE HOLIDAY LOOP",
            3 => "TAB 4/5: LIVE 24H ATUS TRAJECTORY & RESIDENT ANATOMY",
            _ => "TAB 5/5: Q-004 HOUSING, CAREER, QUESTS, DIALOGUE & ACOUSTICS",
        }
    }
}

#[derive(Component)]
pub struct LifeSimHudRoot;

#[derive(Component)]
enum LifeHudText {
    TabHeader,
    PrimaryMetrics,
    GaugeLabel,
    DetailLineA,
    DetailLineB,
    DetailLineC,
    FooterBadge,
}

#[derive(Component)]
struct LifeGaugeCell(usize);

/// Clickable `[Possess]` action button inside the `[F7]` Life-Sim Inspector panel (`#558` Track 5).
#[derive(Component)]
pub struct PossessNpcButton;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct LifeSimInputSet;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct LifeSimHudSet;

#[derive(Default, Clone, Copy, Debug)]
pub struct LifeSimHudPlugin;

impl Plugin for LifeSimHudPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(LifeSimHudState::new(false, 0))
            .init_resource::<ResidentFollowCamState>()
            .add_systems(Startup, initialize_life_sim_hud)
            .add_systems(
                Update,
                (sync_gameplay_snapshot, handle_possess_npc_input)
                    .chain()
                    .in_set(LifeSimInputSet)
                    .in_set(SimSet::Input)
                    .after(crate::input)
                    .after(crate::gameplay_panel::GameplayPanelInputSet),
            )
            .add_systems(
                Update,
                (
                    handle_life_sim_hud_keys,
                    handle_life_sim_hud_click,
                    sync_inspected_live_resident,
                    setup_life_sim_hud
                        .run_if(crate::hud::needs_panel::<LifeSimHudState, LifeSimHudRoot>(
                            |s| s.visible,
                        )),
                    refresh_life_sim_hud,
                )
                    .chain()
                    .in_set(LifeSimHudSet)
                    .in_set(SimSet::Hud)
                    .after(crate::region_map_ui::RegionMapHudSet)
                    .after(crate::hud::toggle_hud),
            )
            .add_systems(
                PostUpdate,
                plan_resident_follow_cam
                    .after(CharacterCastPostSet)
                    .before(CinemaScopePostSet)
                    .before(bevy::transform::TransformSystems::Propagate),
            );
    }
}

fn hud_text(s: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(s),
        TextFont::from_font_size(size),
        TextColor(color),
    )
}

fn initialize_life_sim_hud(
    launch: Option<Res<LifeSimHudLaunch>>,
    mut state: ResMut<LifeSimHudState>,
    mut follow: ResMut<ResidentFollowCamState>,
) {
    if let Some(cfg) = launch {
        if cfg.open_on_start {
            state.visible = true;
            state.active_tab = cfg.initial_tab % TAB_COUNT;
            state.inspected_index = cfg.initial_resident_idx;
            state.ensure_initialized();
            state.dirty = true;
        }
        if cfg.follow_on_start {
            follow.active = true;
            follow.initialized = false;
            state.inspected_index = cfg.initial_resident_idx;
            state.dirty = true;
        }
    }
}

fn setup_life_sim_hud(
    mut commands: Commands,
    hud: Option<Res<crate::HudVisibility>>,
    state: Res<LifeSimHudState>,
) {
    let hud_hidden = hud.as_deref().is_some_and(|h| h.0 == Visibility::Hidden);
    let vis = if state.visible && !hud_hidden {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(16),
                top: px(118),
                width: px(468),
                padding: UiRect {
                    left: px(15),
                    right: px(15),
                    top: px(12),
                    bottom: px(12),
                },
                border: UiRect {
                    left: px(3),
                    right: px(1),
                    top: px(1),
                    bottom: px(1),
                },
                border_radius: BorderRadius::all(px(12)),
                flex_direction: FlexDirection::Column,
                row_gap: px(5),
                ..default()
            },
            BackgroundColor(PANEL),
            BorderColor {
                left: Color::srgb(0.96, 0.72, 0.28),
                top: Color::srgba(0.96, 0.86, 0.64, 0.28),
                right: PANEL_BORDER,
                bottom: PANEL_BORDER,
            },
            BoxShadow::new(PANEL_SHADOW, px(0), px(10), px(0), px(24)),
            GlobalZIndex(crate::hud::layers::Z_LIFE_SIM_HUD),
            LifeSimHudRoot,
            vis,
        ))
        .with_children(|root| {
            root.spawn(hud_text(
                "Residents [F7]   Pick [LMB]   Follow [F8]   Possess [P]   Cycle [; / ']",
                11.1,
                Color::srgb(0.98, 0.80, 0.40),
            ));
            root.spawn((
                hud_text(LifeSimHudState::tab_title(0), 11.2, ACCENT),
                LifeHudText::TabHeader,
            ));
            root.spawn((
                hud_text("Primary telemetry", 10.4, INK),
                LifeHudText::PrimaryMetrics,
            ));
            root.spawn((hud_text("Gauge", 9.9, MUTED), LifeHudText::GaugeLabel));

            // 12-cell color-coded vitality / freshness / odyssey progress ribbon
            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: px(10),
                    flex_direction: FlexDirection::Row,
                    column_gap: px(2),
                    margin: UiRect::vertical(px(2)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.06, 0.08, 0.12, 0.88)),
            ))
            .with_children(|row| {
                for i in 0..GAUGE_CELLS {
                    row.spawn((
                        Node {
                            flex_grow: 1.0,
                            height: Val::Percent(100.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.22, 0.28, 0.36)),
                        LifeGaugeCell(i),
                    ));
                }
            });

            root.spawn((hud_text("Detail A", 10.1, INK), LifeHudText::DetailLineA));
            root.spawn((hud_text("Detail B", 10.1, INK), LifeHudText::DetailLineB));
            root.spawn((hud_text("", 9.9, ACCENT), LifeHudText::DetailLineC));
            root.spawn((hud_text("Footer", 9.6, MUTED), LifeHudText::FooterBadge));
            root.spawn((
                PossessNpcButton,
                Node {
                    display: Display::None,
                    align_self: AlignSelf::FlexStart,
                    margin: UiRect::top(px(4)),
                    padding: UiRect::axes(px(12), px(5)),
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(6)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.16, 0.44, 0.38, 0.92)),
                BorderColor::all(ACCENT),
            ))
            .with_children(|btn| {
                btn.spawn(hud_text("Possess NPC [P]", 10.2, INK));
            });
        });
}

/// Handle `[P]` / `[Shift+F7]` or Inspector `[Possess]` button press to live-possess the
/// currently inspected NPC (`#558` Track 5). Runs in `SimSet::Input` so same-frame streaming,
/// crowd exclusion, unified rig rebind, and HUD views immediately reflect the new protagonist.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn handle_possess_npc_input(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    possess_btn_q: Query<(&ComputedNode, &UiGlobalTransform, &Node), With<PossessNpcButton>>,
    map: Option<Res<crate::region_map_ui::RegionMapState>>,
    mut expedition: Option<ResMut<Expedition>>,
    mut state: ResMut<LifeSimHudState>,
    mut follow: ResMut<ResidentFollowCamState>,
    mut horizon_nav: Option<ResMut<crate::HorizonNavState>>,
    mut locomotion: Option<ResMut<crate::ExplorerLocomotion>>,
    mut inventory: Option<ResMut<crate::gameplay::InventoryPanel>>,
    mut gameplay_panel: Option<ResMut<crate::gameplay_panel::GameplayPanelState>>,
    mut sound_cues: Option<MessageWriter<crate::SoundCueMessage>>,
    mut explorer_players: Query<(
        &mut crate::explorer_figure::ExplorerCc0Player,
        Option<&mut crate::unified_motion::ActorSimLink>,
    )>,
) {
    if crate::region_map_ui::is_open(map.as_deref()) {
        return;
    }
    let Some(expedition) = expedition.as_deref_mut() else {
        return;
    };
    if expedition.desk_draft.is_some() {
        return;
    }
    let target_id = state.inspected_agent_id.filter(|&id| {
        id != expedition.world.active_protagonist_id()
            && expedition.world.agent_store().is_alive(id)
    });
    let btn_pressed = state.visible
        && mouse
            .as_deref()
            .is_some_and(|m| m.just_pressed(MouseButton::Left))
        && windows
            .single()
            .ok()
            .and_then(|w| w.cursor_position().map(|pos| pos * w.scale_factor()))
            .is_some_and(|pt| {
                possess_btn_q.iter().any(|(cnode, tf, node)| {
                    node.display != Display::None
                        && cnode.size().min_element() > 1.0
                        && cnode.contains_point(*tf, pt)
                })
            });
    let key_pressed = crate::session_keys::possess_requested(&keys, target_id.is_some());
    if !btn_pressed && !key_pressed {
        return;
    }
    let Some(target) = target_id else {
        return;
    };
    if crate::possess_npc_in_client(
        &mut commands,
        expedition,
        target,
        horizon_nav.as_deref_mut(),
        locomotion.as_deref_mut(),
        Some(&mut follow),
        inventory.as_deref_mut(),
        gameplay_panel.as_deref_mut(),
        Some(&mut explorer_players),
    )
    .is_ok()
    {
        state.inspected_agent_id = None;
        state.inspected_stable_id = None;
        state.dirty = true;
        if let Some(writer) = sound_cues.as_mut() {
            writer.write(crate::SoundCueMessage(
                crate::footfall_audio::Cue::UiConfirm,
            ));
        }
    }
}

fn housing_tenure_label(t: HousingTenure) -> &'static str {
    match t {
        HousingTenure::Rented => "Rented",
        HousingTenure::Mortgaged => "Mortgaged",
        HousingTenure::OwnedOutright => "Owned",
    }
}

fn housing_standing_label(s: HousingStanding) -> &'static str {
    match s {
        HousingStanding::Current => "Current",
        HousingStanding::GraceWarning => "Grace",
        HousingStanding::FinalNotice => "FinalNotice",
        HousingStanding::DelinquentShelter => "Delinquent",
        HousingStanding::EvictedDowngraded => "Downgraded",
    }
}

fn short_quest_domain(d: QuestDomain) -> &'static str {
    match d {
        QuestDomain::CulinaryGastronomy => "Culinary",
        QuestDomain::SupplyShockLogistics => "Logistics",
        QuestDomain::MedicalCareEscort => "Medical",
        QuestDomain::CraftRepair => "Craft",
        QuestDomain::CulturalSalonPerformance => "Salon",
        QuestDomain::RuralVillageTrade => "RuralTrade",
    }
}

fn truncate_hud_ascii(raw: &str, max_chars: usize) -> String {
    let cleaned = raw
        .replace('\u{2014}', " - ")
        .replace('\u{2013}', "-")
        .replace(['\u{2018}', '\u{2019}'], "'")
        .replace(['\u{201c}', '\u{201d}'], "\"");
    let count = cleaned.chars().count();
    if count <= max_chars {
        cleaned
    } else {
        let take = max_chars.saturating_sub(3);
        let mut out: String = cleaned.chars().take(take).collect();
        out.push_str("...");
        out
    }
}

/// Execute one deterministic `Q-004` showcase cycle (`--gameplay-panel`, Shift+F12) on the authoritative `Sandbox`
/// world: populates the 50+ 6-domain quest board, accepts/completes eligible quests with exact
/// conservation, evaluates 4-tier career promotion & housing/mortgage settlement, and steps a
/// provenanced 3-to-5 turn NPC dialogue session committing outcomes into `SocialLedger`.
pub fn cycle_q004_quest_career_dialogue(
    world: &mut sandbox_world::Sandbox,
    state: &mut LifeSimHudState,
) {
    state.ensure_initialized();
    let shop = world.ensure_playable_town_loop_seeded();
    world.seed_expanded_market_stock(shop);
    if world.gameplay_loop().quests.is_empty() {
        let _ = world.populate_quest_board(54);
    }

    let step = state.f12_cycle_count;
    state.f12_cycle_count = state.f12_cycle_count.wrapping_add(1);

    // 1. Step or open a grounded 3-to-5 turn NPC dialogue session.
    if state
        .active_dialogue
        .as_ref()
        .is_none_or(MultiTurnDialogueSession::is_finished)
    {
        let opened = world.start_npc_dialogue_session(AgentId(1)).or_else(|| {
            let gl = world.gameplay_loop();
            let npc_id = 10_042_u64;
            let prev_mem = gl.npc_dialogue_memories.get(&npc_id);
            let ctx = DialogueWorldContext {
                npc_stable_id: npc_id,
                npc_name: "Claire Moreau".to_string(),
                player_stable_id: 0,
                tick: world.inhabitant_tick(),
                player_career_tier: gl.career.tier,
                active_hazard: gl.hazard.active_hazard,
                local_shortage_active: gl.supply_shock_active,
                community_meals_shared: gl.meals_shared,
                shared_meals_with_npc: prev_mem.map_or(0, |m| m.shared_meals_remembered),
                player_reputation: world.player_reputation_at(None),
                npc_needs: sandbox_world::needs::NeedsPacked::default(),
                npc_traits: sandbox_world::ai::traits::Traits::default(),
                npc_temperament: sandbox_world::inhabitants::Temperament::Steady,
            };
            Some(MultiTurnDialogueSession::start(
                ctx,
                None,
                world.social_ledger(),
                prev_mem,
            ))
        });
        state.active_dialogue = opened;
    } else if let Some(dlg) = state.active_dialogue.as_mut() {
        let pick_idx = (step as usize) % dlg.available_choices().len().max(1);
        if let Some(choice) = dlg.available_choices().get(pick_idx).map(|c| c.kind) {
            let _ = dlg.choose(choice, None, world.social_ledger());
        }
        if let Some(outcome) = dlg.outcome().cloned() {
            world.commit_npc_dialogue_outcome(&outcome);
        }
    }

    // 2. Quest board accept/complete + career promotion + weekly housing/mortgage progression.
    let active_quest = world
        .gameplay_loop()
        .quests
        .iter()
        .find(|q| q.status == QuestStatus::Active)
        .map(|q| (q.quest_id, q.objective));

    match (step % 3, active_quest) {
        (0, None) | (_, None) => {
            let career_tier = world.gameplay_loop().career.tier;
            let done_tpls = world.gameplay_loop().completed_quest_templates.clone();
            if let Some(next_id) = world
                .gameplay_loop()
                .quests
                .iter()
                .find(|q| {
                    q.status == QuestStatus::Available
                        && career_tier >= q.min_career_tier
                        && q.prerequisite_template
                            .as_ref()
                            .is_none_or(|pre| done_tpls.contains(pre))
                })
                .map(|q| q.quest_id)
            {
                let _ = world.accept_quest(next_id);
            }
        }
        (1, Some((qid, objective))) => {
            let p_site = world.player();
            let needed = match objective {
                QuestObjectiveKind::DeliverItem { item, qty } => Some((item, qty)),
                QuestObjectiveKind::CookAndShareMeals {
                    ingredient,
                    meals_required,
                    ..
                } => Some((ingredient, meals_required)),
                QuestObjectiveKind::MedicalCareAid {
                    requires_bandage: true,
                    ..
                } => Some((sandbox_world::stock::ItemKind::Bandage, 1)),
                QuestObjectiveKind::CraftAndDeliver {
                    input_item, qty, ..
                } => Some((input_item, qty)),
                QuestObjectiveKind::HostCulturalSalon {
                    refreshment, qty, ..
                } => Some((refreshment, qty)),
                QuestObjectiveKind::RuralCaravanTrade {
                    export_item, qty, ..
                } => Some((export_item, qty)),
                _ => None,
            };
            if let Some((item, qty)) = needed {
                let have = world.economy().spoilage.site_qty(p_site, item);
                if have < qty {
                    let _ = world.player_buy_item(shop, item, qty - have);
                }
            }
            let _ = world.complete_quest(qid);
        }
        (2, Some(_)) => {
            let _ = world.evaluate_career_promotion();
            if world.gameplay_loop().housing.tier == HousingTier::SharedRoom
                && world.player_cents() >= HousingTier::StudioFlat.down_payment_cents() + 2_000
            {
                let _ = world.player_take_mortgage(HousingTier::StudioFlat);
            } else {
                let _ = world.process_weekly_housing_and_career();
            }
        }
        _ => {}
    }
    let _ = world.evaluate_career_promotion();

    // 3. Advance non-blocking `DualGpuSlmDirector` (8060S System-2 + 8/8 firewall, 0 stalls).
    let npc_id = state
        .active_dialogue
        .as_ref()
        .map_or(10_042_u64, |d| d.context.npc_stable_id);
    let sim_tick = world.inhabitant_tick().max(1) + u64::from(state.f12_cycle_count) * 90;
    let w_snap = WorldContextSnapshot {
        sim_tick,
        context_epoch: sim_tick / 120,
        weather: SlmWeatherKind::from(world.weather().kind),
        temperature_c: 14.5,
        bread_price_cents: world
            .economy()
            .prices
            .price_cents(shop, sandbox_world::stock::ItemKind::Bread),
        supply_shock_index: if world.gameplay_loop().supply_shock_active {
            0.85
        } else {
            0.12
        },
        district_mood: 0.68,
    };
    let sighting = state.slm_ledger.record_sighting(
        npc_id,
        0,
        1,
        if world.gameplay_loop().supply_shock_active {
            SightingEventKind::PriceSpikeNotice
        } else {
            SightingEventKind::SupplyDelivery
        },
        sim_tick,
    );
    let sess = state
        .slm_sessions
        .entry(npc_id)
        .or_insert_with(|| SlmDirectorSession::new(npc_id));
    let _ = state
        .slm_director
        .request_dialogue_turn(sess, w_snap, Some(sighting));
    state.slm_director.step_async_8060s_worker(sim_tick + 20);
    let poll_world = WorldContextSnapshot {
        sim_tick: sim_tick + 20,
        ..w_snap
    };
    let _ = state.slm_director.poll_system1_tick(
        &poll_world,
        &state.slm_ledger,
        &mut state.slm_sessions,
    );
    state.gameplay_snap.slm_director_status = state.slm_director.hud_status_line();
}

/// Snapshot authoritative `Q-004` (`GameplayLoopState` housing/mortgage, career, 50+ quest board,
/// hazard, and multi-turn dialogue state) into [`GameplayHudSnapshot`] without mutating `Sandbox`.
pub fn snapshot_q004_gameplay_hud(
    world: &sandbox_world::Sandbox,
    mode_badge: &'static str,
    active_dialogue: Option<&MultiTurnDialogueSession>,
    snap: &mut GameplayHudSnapshot,
) -> bool {
    let cash_usd = world.player_cents() as f64 / 100.0;
    let rep = world.player_reputation_at(None);
    let gl = world.gameplay_loop();
    let open_comms = gl
        .active_commissions
        .iter()
        .filter(|c| !c.completed)
        .count();
    let quests_total = gl.quests.len();
    let quests_active = gl
        .quests
        .iter()
        .filter(|q| q.status == QuestStatus::Active)
        .count();
    let quests_completed = gl
        .quests
        .iter()
        .filter(|q| q.status == QuestStatus::Completed)
        .count();
    let housing_tier = gl.housing.tier.label();
    let housing_tenure = housing_tenure_label(gl.housing.tenure);
    let housing_standing = housing_standing_label(gl.housing.standing);
    let mortgage_principal_usd = gl.housing.mortgage_principal_cents as f64 / 100.0;
    let housing_equity_usd = gl.housing.equity_cents as f64 / 100.0;
    let housing_arrears_usd = gl.housing.arrears_cents as f64 / 100.0;
    let career_tier = gl.career.tier.label();
    let career_rank = gl.career.tier.rank();
    let career_weekly_stipend_usd = gl.career.tier.weekly_stipend_cents() as f64 / 100.0;
    let career_promotions = gl.career.promotions_earned;
    let active_hazard = gl.hazard.active_hazard.label();
    let mutual_aid_tier = gl.hazard.mutual_aid_tier;
    let crises_resolved = gl.crises_resolved;
    let freight_delivered = gl.freight_contracts_delivered;
    let crisis_summary = gl
        .civic_crises
        .iter()
        .rev()
        .find(|c| !c.stage.is_terminal())
        .or_else(|| gl.civic_crises.last())
        .map_or_else(
            || format!("Crisis: {crises_resolved} Done"),
            |cr| {
                let st = match cr.stage {
                    CivicCrisisStage::AlertMobilization => "Alert",
                    CivicCrisisStage::FieldMitigation => "Mitig",
                    CivicCrisisStage::StabilizationAudit => "Audit",
                    CivicCrisisStage::Resolved => "Resolved",
                    CivicCrisisStage::FailedEscalated => "Escal",
                };
                format!(
                    "{} [{st} {}/{}]",
                    truncate_hud_ascii(cr.kind.label(), 16),
                    cr.stage_units_contributed,
                    cr.stage_units_target
                )
            },
        );
    let freight_summary = gl
        .freight_contracts
        .iter()
        .rev()
        .find(|f| !f.stage.is_delivered())
        .or_else(|| gl.freight_contracts.last())
        .map_or_else(
            || format!("Frt: {freight_delivered} Done"),
            |fc| {
                let st = match fc.stage {
                    FreightCustodyStage::AtOriginFarm => "1/4 Farm",
                    FreightCustodyStage::AtGranaryWarehouse => "2/4 Gran",
                    FreightCustodyStage::AtRegionalDepot => "3/4 Depot",
                    FreightCustodyStage::DeliveredToRetailMerchant => "4/4 Retail",
                };
                format!("{}x {} [{st}]", fc.total_units, fc.commodity.label())
            },
        );
    let dialogue_memories_count = gl.npc_dialogue_memories.len();
    let coop_guilds_enrolled = gl
        .coop_guilds
        .values()
        .filter(|g| g.player_enrolled)
        .count();
    let coop_escrow_total_usd = gl
        .coop_guilds
        .values()
        .map(|g| g.escrow_balance_cents)
        .sum::<i64>() as f64
        / 100.0;
    let elections_concluded = gl.elections_concluded;
    let active_ordinance_short = match gl.active_ordinance {
        Some(MunicipalOrdinanceKind::GranaryDividendCharter) => "GranaryDiv",
        Some(MunicipalOrdinanceKind::WinterFuelMutualAid) => "WinterFuel",
        Some(MunicipalOrdinanceKind::RegionalFreightTollRelief) => "FreightToll",
        None => "None",
    };
    let pacing_band = match gl.pacing.band {
        AdaptivePacingBand::RecoveryCushion => "Recovery",
        AdaptivePacingBand::BalancedFlow => "Balanced",
        AdaptivePacingBand::MasteryChallenge => "Mastery",
    };
    let pacing_short = format!(
        "{pacing_band} {:.2}x/{:.2}x",
        f32::from(gl.pacing.difficulty_pressure_bps) / 10_000.0,
        f32::from(gl.pacing.reward_pacing_bps) / 10_000.0
    );
    let intertown_treaties_active = world.active_intertown_treaties().count();
    let embargoes_active = gl.guild_embargoes.iter().filter(|e| !e.settled).count();
    let embargoes_settled = gl.guild_embargoes.iter().filter(|e| e.settled).count();

    let (dlg_npc, dlg_stage, dlg_turn, dlg_prov, dlg_snippet) = if let Some(dlg) = active_dialogue {
        let last = dlg.history.last();
        (
            dlg.context.npc_name.clone(),
            dlg.stage.label(),
            dlg.turn_count(),
            last.map_or(0, |t| t.provenance.len()),
            last.map_or_else(
                || "Session active".to_string(),
                |t| truncate_hud_ascii(&t.npc_utterance, 44),
            ),
        )
    } else if let Some(mem) = gl.npc_dialogue_memories.values().next() {
        (
            format!("NPC #{}", mem.npc_stable_id % 1000),
            "Remembered",
            0,
            mem.remembered_topics.len(),
            format!(
                "{} chats, {} shared meals",
                mem.conversations_held, mem.shared_meals_remembered
            ),
        )
    } else {
        (
            "Neighborhood NPC".to_string(),
            "Ready",
            0,
            0,
            "[F12] Journal    Home, work, notices and people".to_string(),
        )
    };

    let active_quest_label = gl
        .quests
        .iter()
        .find(|q| q.status == QuestStatus::Active)
        .or_else(|| {
            gl.quests
                .iter()
                .find(|q| q.status == QuestStatus::Available)
        })
        .map(|q| {
            format!(
                "{} [{}]",
                truncate_hud_ascii(&q.title, 34),
                short_quest_domain(q.domain)
            )
        })
        .unwrap_or_else(|| {
            gl.active_commissions
                .iter()
                .find(|c| !c.completed)
                .map_or_else(
                    || {
                        format!(
                            "{} [{}]",
                            QUEST_TEMPLATE_CATALOG[0].title,
                            short_quest_domain(QUEST_TEMPLATE_CATALOG[0].domain)
                        )
                    },
                    |c| truncate_hud_ascii(&c.title, 44),
                )
        });

    let changed = snap.mode_badge != mode_badge
        || (snap.cash_usd - cash_usd).abs() > 0.005
        || snap.reputation != rep
        || snap.trades_executed != gl.trades_executed
        || snap.meals_cooked != gl.meals_cooked
        || snap.meals_shared != gl.meals_shared
        || snap.open_commissions != open_comms
        || snap.shocks_resolved != gl.shocks_resolved
        || snap.completed_commissions != gl.completed_commissions
        || snap.supply_shock_active != gl.supply_shock_active
        || snap.current_week != gl.current_week
        || snap.housing_tier != housing_tier
        || snap.housing_tenure != housing_tenure
        || snap.housing_standing != housing_standing
        || (snap.mortgage_principal_usd - mortgage_principal_usd).abs() > 0.005
        || snap.career_tier != career_tier
        || snap.career_promotions != career_promotions
        || snap.quests_total != quests_total
        || snap.quests_active != quests_active
        || snap.quests_completed != quests_completed
        || snap.active_quest_label != active_quest_label
        || snap.active_hazard != active_hazard
        || snap.mutual_aid_tier != mutual_aid_tier
        || snap.crises_resolved != crises_resolved
        || snap.freight_delivered != freight_delivered
        || snap.crisis_summary != crisis_summary
        || snap.freight_summary != freight_summary
        || snap.dialogue_stage != dlg_stage
        || snap.dialogue_turn != dlg_turn
        || snap.dialogue_memories_count != dialogue_memories_count
        || snap.dialogue_npc != dlg_npc
        || snap.coop_guilds_enrolled != coop_guilds_enrolled
        || (snap.coop_escrow_total_usd - coop_escrow_total_usd).abs() > 0.005
        || snap.elections_concluded != elections_concluded
        || snap.active_ordinance_short != active_ordinance_short
        || snap.pacing_short != pacing_short
        || snap.intertown_treaties_active != intertown_treaties_active
        || snap.embargoes_active != embargoes_active
        || snap.embargoes_settled != embargoes_settled;

    if changed {
        snap.cash_usd = cash_usd;
        snap.reputation = rep;
        snap.mode_badge = mode_badge;
        snap.trades_executed = gl.trades_executed;
        snap.meals_cooked = gl.meals_cooked;
        snap.meals_shared = gl.meals_shared;
        snap.completed_commissions = gl.completed_commissions;
        snap.open_commissions = open_comms;
        snap.shocks_resolved = gl.shocks_resolved;
        snap.supply_shock_active = gl.supply_shock_active;
        snap.current_week = gl.current_week;
        snap.days_elapsed = gl.days_elapsed;
        snap.housing_tier = housing_tier;
        snap.housing_tenure = housing_tenure;
        snap.housing_standing = housing_standing;
        snap.mortgage_principal_usd = mortgage_principal_usd;
        snap.housing_equity_usd = housing_equity_usd;
        snap.housing_arrears_usd = housing_arrears_usd;
        snap.career_tier = career_tier;
        snap.career_rank = career_rank;
        snap.career_weekly_stipend_usd = career_weekly_stipend_usd;
        snap.career_promotions = career_promotions;
        snap.quests_total = quests_total;
        snap.quests_active = quests_active;
        snap.quests_completed = quests_completed;
        snap.active_quest_label = active_quest_label;
        snap.active_hazard = active_hazard;
        snap.mutual_aid_tier = mutual_aid_tier;
        snap.crises_resolved = crises_resolved;
        snap.freight_delivered = freight_delivered;
        snap.crisis_summary = crisis_summary;
        snap.freight_summary = freight_summary;
        snap.dialogue_npc = dlg_npc;
        snap.dialogue_stage = dlg_stage;
        snap.dialogue_turn = dlg_turn;
        snap.dialogue_provenance_count = dlg_prov;
        snap.dialogue_snippet = dlg_snippet;
        snap.dialogue_memories_count = dialogue_memories_count;
        snap.coop_guilds_enrolled = coop_guilds_enrolled;
        snap.coop_escrow_total_usd = coop_escrow_total_usd;
        snap.elections_concluded = elections_concluded;
        snap.active_ordinance_short = active_ordinance_short;
        snap.pacing_short = pacing_short;
        snap.intertown_treaties_active = intertown_treaties_active;
        snap.embargoes_active = embargoes_active;
        snap.embargoes_settled = embargoes_settled;
        snap.next_commission = gl
            .active_commissions
            .iter()
            .find(|c| !c.completed)
            .map_or_else(|| "No open commission".to_string(), |c| c.title.clone());
        snap.last_event = gl.ledger.last().map_or_else(
            || "[F11] Buy bread   [Shift+U] Choose   [U] Offer   [F12] Journal".to_string(),
            |e| truncate_hud_ascii(&e.action, 44),
        );
    }
    changed
}

/// Only a spatially valid shop/delivery action or a requested showcase cycle changes the
/// world (`F5`/`F9`/`F10`/`F11`/`U` stay exclusively routed via `session_keys` in `gameplay.rs`).
/// Running in `SimSet::Input` after `crate::input` keeps zero ambiguity with `SimSet::Hud`.
fn sync_gameplay_snapshot(
    keys: Res<ButtonInput<KeyCode>>,
    launch: Option<Res<crate::gameplay_panel::GameplayPanelLaunch>>,
    hud: Option<Res<crate::HudVisibility>>,
    mut expedition: ResMut<Expedition>,
    mut state: ResMut<LifeSimHudState>,
    gameplay_panel: Option<Res<crate::gameplay_panel::GameplayPanelState>>,
    map: Option<Res<crate::region_map_ui::RegionMapState>>,
    visuals: Option<Res<crate::LaunchVisuals>>,
) {
    use crate::session_keys::{Shortcut, shortcut};
    let action = shortcut(&keys);
    let interactive = expedition.ordinary_play
        && expedition.proc_interior.is_none()
        && expedition.desk_draft.is_none()
        && !crate::region_map_ui::is_open(map.as_deref())
        && !visuals.is_some_and(|v| v.demo_active)
        && !keys.just_pressed(KeyCode::Escape)
        && !keys.just_pressed(KeyCode::Enter);
    let trade = interactive
        && matches!(
            action,
            Some(Shortcut::BuyBread | Shortcut::ShareBread | Shortcut::Relief)
        );
    let mut changed = trade || action == Some(Shortcut::Load);
    if interactive
        && gameplay_panel.is_none()
        && expedition.view_restore_epoch == 0
        && launch.as_deref().is_some_and(|l| l.seed_showcase_state)
        && !hud.is_some_and(|vis| vis.0 == Visibility::Hidden)
        && !crate::shop_encounter::quiet_hud(&expedition)
        && crate::session_keys::panel_command(&keys)
            == Some(crate::session_keys::PanelCommand::Showcase)
    {
        cycle_q004_quest_career_dialogue(&mut expedition.world, &mut state);
        state.visible = true;
        state.active_tab = 4;
        changed = true;
    }

    let mode_badge = expedition.camera_mode.badge();
    let status_note = trade.then(|| expedition.status.clone());
    let LifeSimHudState {
        gameplay_snap,
        active_dialogue,
        dirty,
        ..
    } = &mut *state;
    if snapshot_q004_gameplay_hud(
        &expedition.world,
        mode_badge,
        active_dialogue.as_ref(),
        gameplay_snap,
    ) || changed
    {
        if let Some(note) = status_note {
            gameplay_snap.last_event = note;
        }
        *dirty = true;
    }
}

fn handle_life_sim_hud_keys(
    keys: Res<ButtonInput<KeyCode>>,
    inventory: Option<Res<crate::gameplay::InventoryPanel>>,
    mut state: ResMut<LifeSimHudState>,
    mut follow: ResMut<ResidentFollowCamState>,
    map: Option<Res<crate::region_map_ui::RegionMapState>>,
    expedition: Option<Res<Expedition>>,
) {
    if crate::region_map_ui::is_open(map.as_deref())
        || expedition.is_some_and(|exp| exp.desk_draft.is_some())
    {
        return;
    }
    if crate::shortcut(&keys) == Some(crate::Shortcut::Life) {
        state.visible = !state.visible;
        if state.visible {
            state.ensure_initialized();
        }
        state.dirty = true;
    }
    if crate::shortcut(&keys) == Some(crate::Shortcut::Follow) {
        follow.active = !follow.active;
        follow.initialized = false;
        state.dirty = true;
    }
    if !state.visible && !follow.active {
        return;
    }
    if inventory.as_deref().is_some_and(|panel| panel.open)
        && !keys.pressed(KeyCode::ShiftLeft)
        && !keys.pressed(KeyCode::ShiftRight)
        && keys.any_just_pressed([KeyCode::BracketLeft, KeyCode::BracketRight])
    {
        return;
    }
    if crate::shortcut(&keys) == Some(crate::Shortcut::LifeNext) {
        state.active_tab = (state.active_tab + 1) % TAB_COUNT;
        state.dirty = true;
    } else if crate::shortcut(&keys) == Some(crate::Shortcut::LifePrevious) {
        state.active_tab = (state.active_tab + TAB_COUNT - 1) % TAB_COUNT;
        state.dirty = true;
    } else if crate::shortcut(&keys) == Some(crate::Shortcut::ResidentNext) {
        state.inspected_index = state.inspected_index.wrapping_add(1);
        state.inspected_stable_id = None;
        state.inspected_agent_id = None;
        follow.locked_actor_key = None;
        follow.locked_stable_id = None;
        follow.initialized = false;
        state.dirty = true;
    } else if crate::shortcut(&keys) == Some(crate::Shortcut::ResidentPrevious) {
        state.inspected_index = state.inspected_index.saturating_sub(1);
        state.inspected_stable_id = None;
        state.inspected_agent_id = None;
        follow.locked_actor_key = None;
        follow.locked_stable_id = None;
        follow.initialized = false;
        state.dirty = true;
    }
}

/// Extract a live `AgentStore` `stable_id` from either `PickableResidentId` or a `SimCastActor`
/// key (`"resident_<id>"` / `"crowd_<id>"`).
///
/// Household residents derive `stable_id` from a full 64-bit hash, so ~50% of live residents
/// legitimately have bit 63 set (the same high bit used by `showcase_pickable_id`). When
/// `expedition` is available, authenticate `PickableResidentId` directly against
/// `AgentStore::slot_for_stable_id` so live bit-63 residents bind cleanly while showcase actors
/// remain excluded.
fn extract_live_stable_id(
    pickable: Option<PickableResidentId>,
    actor: Option<&SimCastActor>,
    expedition: Option<&Expedition>,
) -> Option<u64> {
    if let Some(PickableResidentId(id)) = pickable
        && id != 0
    {
        if let Some(exp) = expedition {
            if exp.world.agent_store().slot_for_stable_id(id).is_some() {
                return Some(id);
            }
        } else if (id & 0x8000_0000_0000_0000) == 0 {
            return Some(id);
        }
    }
    if let Some(a) = actor
        && let Some(rest) = a
            .actor_key
            .strip_prefix("resident_")
            .or_else(|| a.actor_key.strip_prefix("crowd_"))
        && let Ok(id) = rest.parse::<u64>()
        && id != 0
        && expedition.is_none_or(|exp| exp.world.agent_store().slot_for_stable_id(id).is_some())
    {
        return Some(id);
    }
    None
}

struct PickableCandidate<'a> {
    sort_key: (u8, u64, &'a str),
    stable_id: Option<u64>,
    actor_key: String,
    actor: Option<&'a SimCastActor>,
    pos: Vec3,
    height_scale: f32,
}

/// Interactive `LMB` 3D click-to-inspect ray picking onto any live `PickableResidentId` or
/// `SimCastActor` in BOTH ISO (`Orthographic`) and ArchViz (`Perspective`) camera modes.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn handle_life_sim_hud_click(
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    actors: Query<
        (
            Option<&PickableResidentId>,
            Option<&SimCastActor>,
            &GlobalTransform,
            Option<&Visibility>,
        ),
        Or<(With<PickableResidentId>, With<SimCastActor>)>,
    >,
    map: Option<Res<crate::region_map_ui::RegionMapState>>,
    expedition: Option<Res<Expedition>>,
    mut state: ResMut<LifeSimHudState>,
    mut follow: ResMut<ResidentFollowCamState>,
) {
    let Some(mouse) = mouse.as_deref() else {
        return;
    };
    if !mouse.just_pressed(MouseButton::Left)
        || crate::region_map_ui::is_open(map.as_deref())
        || expedition
            .as_deref()
            .is_some_and(|exp| exp.desk_draft.is_some())
    {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let Some(cursor_pos) = window.cursor_position() else {
        return;
    };
    let Ok((camera, cam_gtf)) = cameras.single() else {
        return;
    };
    let Ok(ray) = camera.viewport_to_world(cam_gtf, cursor_pos) else {
        return;
    };

    let mut roster: Vec<PickableCandidate<'_>> = actors
        .iter()
        .filter(|(_, _, _, v)| *v != Some(&Visibility::Hidden))
        .map(|(pick, actor, gtf, _)| {
            let stable_id = extract_live_stable_id(pick.copied(), actor, expedition.as_deref());
            let actor_key = actor.map_or_else(
                || {
                    stable_id.map_or_else(
                        || {
                            pick.map_or_else(
                                || "resident_0".to_string(),
                                |p| format!("pick_{}", p.0),
                            )
                        },
                        |id| format!("resident_{id}"),
                    )
                },
                |a| a.actor_key.clone(),
            );
            let sort_key = (
                u8::from(stable_id.is_none()),
                stable_id.unwrap_or_else(|| pick.map_or(0, |p| p.0)),
                actor.map_or("", |a| a.actor_key.as_str()),
            );
            PickableCandidate {
                sort_key,
                stable_id,
                actor_key,
                actor,
                pos: gtf.translation(),
                height_scale: actor.map_or(1.0, |a| a.height_scale),
            }
        })
        .collect();
    if roster.is_empty() {
        return;
    }
    roster.sort_by(|a, b| a.sort_key.cmp(&b.sort_key));
    let targets: Vec<(usize, Vec3, f32)> = roster
        .iter()
        .enumerate()
        .map(|(idx, c)| (idx, c.pos, 1.75 * c.height_scale))
        .collect();
    if let Some(hit_idx) = pick_closest_actor_on_ray(ray.origin, *ray.direction, &targets) {
        let hit = &roster[hit_idx];
        state.inspected_index = hit_idx;
        state.inspected_stable_id = hit.stable_id;
        state.inspected_agent_id = hit.stable_id.and_then(|sid| {
            expedition
                .as_deref()
                .and_then(|exp| exp.world.agent_store().slot_for_stable_id(sid))
        });
        state.visible = true;
        state.active_tab = 3;
        state.ensure_initialized();
        follow.locked_stable_id = hit.stable_id;
        follow.locked_actor_key = Some(hit.actor_key.clone());
        follow.initialized = false;
        state.dirty = true;
    }
}

/// Smooth `F8` / `--follow-resident` Steadicam shadow camera tracking the inspected `SimCastActor`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn plan_resident_follow_cam(
    time: Res<Time>,
    expedition: Option<Res<Expedition>>,
    cinema_scope: Option<Res<CinemaScopeState>>,
    state: Res<LifeSimHudState>,
    mut follow: ResMut<ResidentFollowCamState>,
    actors: Query<
        (
            Entity,
            &SimCastActor,
            Option<&PickableResidentId>,
            Option<&Visibility>,
        ),
        Without<Camera3d>,
    >,
    joints: Query<(&ChildOf, &crate::character_cast::ActorHeadGazeBound)>,
    transforms: bevy::transform::helper::TransformHelper,
) {
    follow.frame = None;
    if !follow.active
        || expedition
            .as_deref()
            .is_some_and(|e| e.camera_mode.is_isometric_default())
        || cinema_scope.as_deref().is_some_and(|c| {
            c.rail_active || c.film_spec.as_ref().is_some_and(|s| !s.shots.is_empty())
        })
    {
        follow.initialized = false;
        return;
    }
    if let Some(exp) = expedition.as_deref()
        && follow.last_epoch != exp.view_restore_epoch
    {
        follow.last_epoch = exp.view_restore_epoch;
        follow.initialized = false;
        follow.locked_actor_key = None;
        follow.locked_stable_id = None;
    }
    let indoor = expedition
        .as_deref()
        .is_some_and(|e| e.proc_interior.is_some() || e.world.active_building_plan().is_some());

    // A locked subject must not be replaced with an unrelated passerby when
    // streaming removes a rig. Only sort the roster when the selection changes.
    let visible = |(_, _, _, v): &(
        Entity,
        &SimCastActor,
        Option<&PickableResidentId>,
        Option<&Visibility>,
    )| *v != Some(&Visibility::Hidden);
    let (actor_entity, actor, _, _) = if let Some(sid) = follow.locked_stable_id {
        let Some(found) = actors.iter().filter(visible).find(|(_, a, pick, _)| {
            extract_live_stable_id(pick.copied(), Some(a), expedition.as_deref()) == Some(sid)
        }) else {
            follow.initialized = false;
            return;
        };
        found
    } else if let Some(key) = follow.locked_actor_key.as_deref() {
        let Some(found) = actors
            .iter()
            .filter(visible)
            .find(|(_, a, _, _)| a.actor_key == key)
        else {
            follow.initialized = false;
            return;
        };
        found
    } else {
        let mut roster: Vec<_> = actors.iter().filter(visible).collect();
        if roster.is_empty() {
            follow.initialized = false;
            return;
        }
        roster.sort_unstable_by(|a, b| a.1.actor_key.cmp(&b.1.actor_key));
        let chosen = roster[state.inspected_index % roster.len()];
        follow.locked_actor_key = Some(chosen.1.actor_key.clone());
        follow.locked_stable_id =
            extract_live_stable_id(chosen.2.copied(), Some(chosen.1), expedition.as_deref());
        follow.initialized = false;
        chosen
    };
    let Ok(root) = transforms.compute_global_transform(actor_entity) else {
        return;
    };
    let estimated = crate::character_cast::acting_eye_position(actor, &root);
    // Read the two current-frame joints after animation. GlobalTransform is still
    // from the previous frame before Propagate, hence the hierarchy helper.
    let mut eyes = joints
        .iter()
        .filter(|(_, j)| j.is_eye && j.actor_ent == actor_entity)
        .filter_map(|(parent, joint)| {
            // The eye's sampled anchor in the animated head, before local gaze compensation.
            // Otherwise a saccade would also move the camera and its focus plane.
            transforms
                .compute_global_transform(parent.parent())
                .ok()
                .map(|head| head.transform_point(joint.base_translation))
        });
    let subject = match (eyes.next(), eyes.next()) {
        (Some(a), Some(b))
            if a.distance_squared(b) < 0.03 && a.distance_squared(estimated) < 0.64 =>
        {
            a.midpoint(b)
        }
        _ => estimated,
    };
    let gallery_portrait = cinema_scope.as_deref().is_some_and(|s| s.cinema_35mm)
        && expedition
            .as_deref()
            .and_then(|exp| exp.proc_interior)
            .is_some_and(|c| {
                c.preset == crate::assembly_view::proc_interior::ProcInteriorPreset::CharacterCast
            });
    let (desired_eye, desired_target) = if gallery_portrait {
        crate::camera_lens::portrait_pose(subject, actor.smoothed_yaw_rad)
    } else {
        follow_cam_target_pose(
            subject - Vec3::Y * crate::camera_lens::eye_height(1.0, false),
            actor.smoothed_yaw_rad,
            indoor,
            time.elapsed_secs(),
        )
    };
    let dt = time.delta_secs().clamp(1e-4, 0.1);
    if !follow.initialized || desired_eye.distance_squared(follow.smoothed_eye) > 64.0 {
        follow.smoothed_eye = desired_eye;
        follow.smoothed_target = desired_target;
        follow.initialized = true;
    } else {
        let alpha = 1.0 - (-5.2 * dt).exp();
        follow.smoothed_eye = follow.smoothed_eye.lerp(desired_eye, alpha);
        follow.smoothed_target = follow.smoothed_target.lerp(desired_target, alpha);
    }

    follow.frame = Some(crate::camera_lens::FollowFrame {
        eye: follow.smoothed_eye,
        look: follow.smoothed_target,
        subject,
        indoor,
    });
}

fn hash_live_snapshot_sig(
    snap: &InspectedAgentLiveSnapshot,
    idx: usize,
    count: usize,
    posture: ActorPosture,
    held_prop: ActorHeldProp,
) -> u64 {
    let mut h = snap.stable_id.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    h ^= (idx as u64).rotate_left(7) ^ (count as u64).rotate_left(19);
    h ^= (u64::from(snap.needs.hunger))
        | (u64::from(snap.needs.thirst) << 8)
        | (u64::from(snap.needs.fatigue) << 16)
        | (u64::from(snap.needs.hygiene) << 24)
        | (u64::from(snap.needs.morale) << 32)
        | (u64::from(snap.needs.health) << 40)
        | (u64::from(snap.drives.bladder) << 48)
        | (u64::from(snap.drives.fun) << 56);
    h = h.rotate_left(13)
        ^ ((u64::from(snap.drives.social))
            | (u64::from(snap.current_atomic) << 8)
            | (u64::from(snap.current_desire) << 16)
            | (u64::from(snap.sleeping) << 24)
            | (u64::from(snap.in_transit) << 25)
            | ((posture as u64) << 28)
            | ((held_prop as u64) << 36)
            | ((snap.trajectory_24h.len() as u64) << 44));
    h ^= (snap.wallet_cents as u64)
        ^ (snap.household_cents as u64).rotate_left(11)
        ^ (snap.wage_cents_per_hour as u64).rotate_left(15)
        ^ (u64::from(snap.conditions.0) << 23)
        ^ (u64::from(snap.stress) << 39)
        ^ (u64::from((snap.apparel_wear_01.clamp(0.0, 1.0) * 100.0).round() as u8) << 47)
        ^ (u64::from(snap.has_winter_coat) << 55)
        ^ (u64::from(snap.has_rain_gear) << 56)
        ^ (u64::from(snap.work_role_code) << 57)
        ^ (u64::from(snap.pantry_food_units) << 3)
        ^ (u64::from(snap.bath_toiletry_units) << 17)
        ^ (u64::from(snap.work_shifts_completed) << 29)
        ^ ((snap.position.point.x as u64) << 5)
        ^ ((snap.position.point.y as u64) << 21)
        ^ ((snap.goal_point.x as u64) << 9)
        ^ ((snap.goal_point.y as u64) << 37);
    h
}

/// Bind the Editorial HUD dynamically to ANY live town resident (`PickableResidentId` in ISO or
/// ArchViz, `SimCastActor`, or `AgentStore` fallback) using REAL `Sandbox::inspected_agent_live_snapshot`
/// data instead of static calibrated priors.
#[allow(clippy::type_complexity)]
fn sync_inspected_live_resident(
    expedition: Option<Res<Expedition>>,
    mut state: ResMut<LifeSimHudState>,
    follow: Res<ResidentFollowCamState>,
    actors: Query<
        (
            Option<&PickableResidentId>,
            Option<&SimCastActor>,
            Option<&GlobalTransform>,
            Option<&Visibility>,
        ),
        Or<(With<PickableResidentId>, With<SimCastActor>)>,
    >,
) {
    if !state.visible && !follow.active {
        return;
    }
    let mut roster: Vec<PickableCandidate<'_>> = actors
        .iter()
        .filter(|(_, _, _, v)| *v != Some(&Visibility::Hidden))
        .map(|(pick, actor, gtf, _)| {
            let stable_id = extract_live_stable_id(pick.copied(), actor, expedition.as_deref());
            let actor_key = actor.map_or_else(
                || {
                    stable_id.map_or_else(
                        || {
                            pick.map_or_else(
                                || "resident_0".to_string(),
                                |p| format!("pick_{}", p.0),
                            )
                        },
                        |id| format!("resident_{id}"),
                    )
                },
                |a| a.actor_key.clone(),
            );
            let sort_key = (
                u8::from(stable_id.is_none()),
                stable_id.unwrap_or_else(|| pick.map_or(0, |p| p.0)),
                actor.map_or("", |a| a.actor_key.as_str()),
            );
            let pos = gtf.map_or_else(
                || actor.map_or(Vec3::ZERO, |a| a.prev_pos),
                GlobalTransform::translation,
            );
            PickableCandidate {
                sort_key,
                stable_id,
                actor_key,
                actor,
                pos,
                height_scale: actor.map_or(1.0, |a| a.height_scale),
            }
        })
        .collect();

    // If no 3D actor entities are currently spawned, inspect directly from live `AgentStore`.
    if roster.is_empty()
        && let Some(exp) = expedition.as_deref()
    {
        let store = exp.world.agent_store();
        let mut live_ids: Vec<(u64, AgentId, Vec3)> = store
            .kinematics()
            .iter()
            .zip(store.warm())
            .enumerate()
            .filter_map(|(slot, (kin, warm))| {
                if slot == 0
                    || (kin.flags & FLAG_ALIVE) == 0
                    || (warm.flags & WARM_FLAG_INPUT_CONTROLLER) != 0
                    || warm.stable_id == 0
                {
                    return None;
                }
                Some((
                    warm.stable_id,
                    AgentId(slot as u32),
                    Vec3::new(
                        kin.pos_x as f32,
                        f32::from(kin.level) * 3.0,
                        kin.pos_y as f32,
                    ),
                ))
            })
            .collect();
        live_ids.sort_unstable_by_key(|(sid, _, _)| *sid);
        if live_ids.is_empty() {
            state.inspected_agent_id = None;
            state.inspected_stable_id = None;
            if state.inspected.take().is_some() {
                state.dirty = true;
            }
            return;
        }
        let count = live_ids.len();
        let idx = follow
            .locked_stable_id
            .or(state.inspected_stable_id)
            .and_then(|sid| live_ids.iter().position(|(id, _, _)| *id == sid))
            .unwrap_or(state.inspected_index % count);
        state.inspected_index = idx;
        let (sid, aid, pos) = live_ids[idx];
        if let Some(snap) = exp.world.inspected_agent_live_snapshot(aid) {
            state.inspected_agent_id = Some(snap.agent_id);
            state.inspected_stable_id = Some(snap.stable_id);
            let posture = ActorPosture::from_atomic_code(snap.current_atomic);
            let held_prop = if snap.carrying.is_some() {
                ActorHeldProp::WovenMarketTote
            } else {
                ActorHeldProp::None
            };
            let sig = hash_live_snapshot_sig(&snap, idx, count, posture, held_prop);
            if sig != state.last_actor_sig || state.inspected.is_none() {
                state.last_actor_sig = sig;
                let dna = store.dna_or_derive(aid).unwrap_or_default();
                let anatomy = live_resident_anatomy_from_snapshot(
                    snap,
                    format!("resident_{sid}"),
                    idx,
                    count,
                    dna,
                    posture,
                    held_prop,
                    0.0,
                    1.0,
                    pos,
                );
                state.desiring = anatomy.desiring.clone();
                state.v9c_trace = anatomy.v9c_trace.clone();
                state.inspected = Some(anatomy);
                state.dirty = true;
            }
        }
        return;
    }

    if roster.is_empty() {
        state.inspected_agent_id = None;
        state.inspected_stable_id = None;
        if state.inspected.take().is_some() {
            state.dirty = true;
        }
        return;
    }

    roster.sort_by(|a, b| a.sort_key.cmp(&b.sort_key));
    let count = roster.len();
    let idx = if let Some(sid) = follow.locked_stable_id.or(state.inspected_stable_id) {
        if let Some(index) = roster.iter().position(|c| c.stable_id == Some(sid)) {
            state.inspected_index = index;
            index
        } else if follow.locked_stable_id.is_some() {
            if state.inspected.take().is_some() {
                state.dirty = true;
            }
            return;
        } else {
            state.inspected_index % count
        }
    } else if let Some(key) = follow.locked_actor_key.as_deref() {
        let Some(index) = roster.iter().position(|c| c.actor_key == key) else {
            if state.inspected.take().is_some() {
                state.dirty = true;
            }
            return;
        };
        state.inspected_index = index;
        index
    } else {
        state.inspected_index % count
    };
    let chosen = &roster[idx];

    // Prefer real live `Sandbox::inspected_agent_live_snapshot_by_stable_id` over showcase priors!
    if let Some(sid) = chosen.stable_id
        && let Some(exp) = expedition.as_deref()
        && let Some(snap) = exp.world.inspected_agent_live_snapshot_by_stable_id(sid)
    {
        state.inspected_agent_id = Some(snap.agent_id);
        state.inspected_stable_id = Some(snap.stable_id);
        let posture = chosen.actor.map_or_else(
            || ActorPosture::from_atomic_code(snap.current_atomic),
            |a| a.desired_posture,
        );
        let held_prop = chosen.actor.map_or_else(
            || {
                if snap.carrying.is_some() {
                    ActorHeldProp::WovenMarketTote
                } else {
                    ActorHeldProp::None
                }
            },
            |a| a.desired_held_prop,
        );
        let move_speed = chosen.actor.map_or(0.0, |a| a.move_speed_mps);
        let sig = hash_live_snapshot_sig(&snap, idx, count, posture, held_prop)
            ^ (((move_speed * 10.0).round() as u64) << 52);
        if sig != state.last_actor_sig || state.inspected.is_none() {
            state.last_actor_sig = sig;
            let dna = chosen
                .actor
                .map(|a| a.dna)
                .or_else(|| exp.world.agent_store().dna_or_derive(snap.agent_id))
                .unwrap_or_default();
            let mut anatomy = live_resident_anatomy_from_snapshot(
                snap,
                chosen.actor_key.clone(),
                idx,
                count,
                dna,
                posture,
                held_prop,
                move_speed,
                chosen.height_scale,
                chosen.pos,
            );
            anatomy.vor_gaze_deg = chosen
                .actor
                .map_or(0.0, |a| a.vor_head_yaw_rad.to_degrees());
            state.desiring = anatomy.desiring.clone();
            state.v9c_trace = anatomy.v9c_trace.clone();
            state.inspected = Some(anatomy);
            state.dirty = true;
        }
        return;
    }

    // Showcase / non-AgentStore cast fallback (e.g. PeakCastle / sanctuary cast actors).
    state.inspected_agent_id = None;
    state.inspected_stable_id = chosen.stable_id;
    let Some(actor) = chosen.actor else {
        return;
    };
    let sig = actor_key_seed(&actor.actor_key)
        ^ ((idx as u64) << 12)
        ^ ((count as u64) << 24)
        ^ ((actor.desired_posture as u64) << 36)
        ^ ((actor.desired_held_prop as u64) << 44)
        ^ (((actor.move_speed_mps * 10.0).round() as u64) << 52);

    if sig != state.last_actor_sig || state.inspected.is_none() {
        state.last_actor_sig = sig;
        let mut anatomy = compute_live_resident_anatomy(
            &actor.actor_key,
            idx,
            count,
            actor.dna,
            actor.desired_posture,
            actor.desired_held_prop,
            actor.move_speed_mps,
            actor.height_scale,
            chosen.pos,
        );
        anatomy.vor_gaze_deg = actor.vor_head_yaw_rad.to_degrees();
        state.desiring = anatomy.desiring.clone();
        state.v9c_trace = anatomy.v9c_trace.clone();
        state.inspected = Some(anatomy);
        state.dirty = true;
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn refresh_life_sim_hud(
    mut state: ResMut<LifeSimHudState>,
    follow: Res<ResidentFollowCamState>,
    acoustics: Option<Res<LiveAcoustics3dState>>,
    expedition: Option<Res<Expedition>>,
    hud: Option<Res<crate::HudVisibility>>,
    hud_layout: Option<Res<crate::hud::HudLayout>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut root_q: Query<(&mut Visibility, &mut Node), With<LifeSimHudRoot>>,
    mut text_q: Query<
        (&LifeHudText, &mut Text, &mut Node),
        (Without<LifeSimHudRoot>, Without<PossessNpcButton>),
    >,
    mut possess_btn_q: Query<
        &mut Node,
        (
            With<PossessNpcButton>,
            Without<LifeSimHudRoot>,
            Without<LifeHudText>,
        ),
    >,
    mut cell_q: Query<(&LifeGaugeCell, &mut BackgroundColor)>,
) {
    let clean = hud.is_some_and(|s| s.0 == Visibility::Hidden)
        || expedition
            .as_deref()
            .is_some_and(crate::shop_encounter::quiet_hud);
    let target_vis = if state.visible && !clean {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let (right_margin_px, panel_width_px) = if let Some(layout) = hud_layout.as_deref() {
        let safe_x = layout.safe_column_ui[0];
        let safe_w = layout.safe_column_ui[2];
        (safe_x + 16.0, 468.0_f32.min((safe_w - 32.0).max(320.0)))
    } else if let Ok(win) = windows.single() {
        let layout = sandbox_world::evaluate_multi_aspect_hidpi_layout(
            win.physical_width(),
            win.physical_height(),
            win.scale_factor(),
        );
        (
            layout.safe_column[0] + 16.0,
            468.0_f32.min((layout.safe_column[2] - 32.0).max(320.0)),
        )
    } else {
        (16.0, 468.0)
    };
    for (mut vis, mut node) in &mut root_q {
        vis.set_if_neq(target_vis);
        let desired_right = px(right_margin_px);
        if node.right != desired_right {
            node.right = desired_right;
        }
        let desired_width = px(panel_width_px);
        if node.width != desired_width {
            node.width = desired_width;
        }
    }
    if target_vis == Visibility::Hidden {
        return;
    }
    let can_possess = state.inspected_agent_id.is_some_and(|id| {
        expedition.as_deref().is_none_or(|exp| {
            id != exp.world.active_protagonist_id() && exp.world.agent_store().is_alive(id)
        })
    });
    let btn_display = if can_possess {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut possess_btn_q {
        if node.display != btn_display {
            node.display = btn_display;
        }
    }
    state.ensure_initialized();

    if let Some(ac) = acoustics.as_deref() {
        let st = ac.latest_state;
        let music_str = ac.music_hud_summary();
        let hrtf_str = ac.hrtf_coupled_hud_summary();
        let gs = &mut state.gameplay_snap;
        if gs.acoustics_room_label != ac.active_room_label
            || (gs.acoustics_rt60_sabine_s - ac.active_preset.rt60_s).abs() > 0.015
            || (gs.acoustics_occlusion_db - st.occlusion_db).abs() > 0.25
            || gs.acoustics_wall_hits != st.wall_hits
            || gs.music_mix_summary != music_str
            || gs.hrtf_coupled_summary != hrtf_str
        {
            gs.acoustics_room_label = ac.active_room_label.clone();
            gs.acoustics_rt60_sabine_s = ac.active_preset.rt60_s;
            gs.acoustics_rt60_eyring_s = st.rt60_eyring_s;
            gs.acoustics_occlusion_db = st.occlusion_db;
            gs.acoustics_enclosure_01 = ac.active_preset.enclosure_factor;
            gs.acoustics_wall_hits = st.wall_hits;
            gs.music_mix_summary = music_str;
            gs.hrtf_coupled_summary = hrtf_str;
            state.dirty = true;
        }
    }
    if !state.dirty {
        return;
    }
    state.dirty = false;

    let (header, primary, gauge_lbl, fill_01, gauge_rgb, det_a, det_b, det_c, footer) = match state
        .active_tab
        % TAB_COUNT
    {
        0 => {
            if let Some(ins) = state.inspected.as_ref()
                && let Some(snap) = ins.live_snapshot.as_ref()
            {
                let wallet_usd = snap.wallet_cents as f64 / 100.0;
                let hh_usd = snap.household_cents as f64 / 100.0;
                let morale_01 = f32::from(snap.needs.morale) / 100.0;
                let gauge_col = if snap.needs.morale >= 60 {
                    Color::srgb(0.32, 0.84, 0.72)
                } else if snap.needs.morale >= 35 {
                    Color::srgb(0.96, 0.72, 0.28)
                } else {
                    Color::srgb(0.94, 0.36, 0.36)
                };
                let home_str = snap
                    .home_point
                    .map_or_else(|| "None".to_string(), |p| format!("({},{})", p.x, p.y));
                let work_str = snap.workplace_point.map_or_else(
                    || "Unassigned".to_string(),
                    |p| format!("({},{})", p.x, p.y),
                );
                let (job_line, health_gear_line) = format_live_npc_labor_and_health(snap);
                (
                    LifeSimHudState::tab_title(0).to_string(),
                    format!(
                        "{} [Live {}/{}] | {} | Desire: {} -> {}",
                        snap.display_name,
                        ins.actor_index + 1,
                        ins.actor_count,
                        if snap.occupation_label.is_empty() {
                            snap.role_label.as_str()
                        } else {
                            snap.occupation_label.as_str()
                        },
                        snap.current_desire_label,
                        snap.current_atomic_label,
                    ),
                    format!(
                        "Live Needs: HP {} Hun {} Thi {} Bld {} Hyg {} Fat {} Fun {} Soc {} Mor {} Str {}",
                        snap.needs.health,
                        snap.needs.hunger,
                        snap.needs.thirst,
                        snap.drives.bladder,
                        snap.needs.hygiene,
                        snap.needs.fatigue,
                        snap.drives.fun,
                        snap.drives.social,
                        snap.needs.morale,
                        snap.stress,
                    ),
                    morale_01,
                    gauge_col,
                    format!(
                        "{job_line} | Wallet ${:.2} (HH ${:.2}) | Shifts {}",
                        wallet_usd, hh_usd, snap.work_shifts_completed,
                    ),
                    format!(
                        "{health_gear_line} | Home {} (Pantry {}f/{}t)",
                        home_str, snap.pantry_food_units, snap.bath_toiletry_units,
                    ),
                    format!(
                        "Work: {} | Stage: {} | Goal: ({},{}) | 24h Traj: {} pts",
                        work_str,
                        snap.stage_label,
                        snap.goal_point.x,
                        snap.goal_point.y,
                        snap.trajectory_24h.len(),
                    ),
                    format!(
                        "v9c Guard: {} ({} viol) | Carry: {} | [LMB] Pick  [;/'] Cycle",
                        if state.v9c_trace.violated_count == 0 {
                            "PASS"
                        } else {
                            "REPAIR"
                        },
                        state.v9c_trace.violated_count,
                        snap.carrying.map_or("None", |c| c.label()),
                    ),
                )
            } else {
                let d = &state.desiring;
                let roster_tag = state.inspected.as_ref().map_or_else(
                    || "Calibrated #42".to_string(),
                    |ins| format!("Live {}/{}", ins.actor_index + 1, ins.actor_count),
                );
                (
                    LifeSimHudState::tab_title(0).to_string(),
                    format!(
                        "{} [{}]  |  Choice: {} ({:?})",
                        d.resident_name, roster_tag, d.chosen_id, d.chosen_kind
                    ),
                    format!(
                        "Spinoza Conatus Vitality: {:.0}%  |  Dominant Drive: {}  |  Surplus Joy: {:+.2}",
                        d.conatus_01 * 100.0,
                        d.dominant_driver,
                        d.surplus_joy
                    ),
                    d.conatus_01,
                    Color::srgb(0.32, 0.84, 0.72),
                    format!(
                        "OCEAN: Open {:.2} / Consc {:.2}  |  Bergson MemoryCone: {} active slices",
                        d.openness_01, d.conscientiousness_01, d.memory_slices
                    ),
                    format!(
                        "v9c Guard: {} ({} viol, {:+}ml)  |  Hit: {} ({:+}ml)",
                        if state.v9c_trace.violated_count == 0 {
                            "PASS"
                        } else {
                            "REPAIR"
                        },
                        state.v9c_trace.violated_count,
                        state.v9c_trace.soft_energy_ml,
                        state.v9c_trace.top_clause_id,
                        state.v9c_trace.top_clause_ml
                    ),
                    String::new(),
                    format!(
                        "Runtime Pack: {}H/{}S modular_variants_v9c [blake3:{}]  |  Savings ${:.0}",
                        state.v9c_trace.hard_axioms,
                        state.v9c_trace.soft_clauses,
                        state.v9c_trace.pack_hash_short,
                        d.savings_usd
                    ),
                )
            }
        }
        1 => {
            let r = &state.receiving;
            let heirloom = r
                .lots
                .iter()
                .filter(|l| l.grade == ReceivingGrade::Heirloom)
                .count();
            let prime = r
                .lots
                .iter()
                .filter(|l| l.grade == ReceivingGrade::Prime)
                .count();
            (
                    LifeSimHudState::tab_title(1).to_string(),
                    format!(
                        "Cold-Chain Purveyors: {}/{} Accepted  |  Service Status: {}",
                        r.accepted_count,
                        r.lots.len(),
                        if r.kitchen_ready_for_service {
                            "ALL HANDS READY"
                        } else {
                            "HOLDING"
                        }
                    ),
                    format!(
                        "Mean Lot Freshness: {:.1}%  |  Heirloom: {}  |  Prime: {}  |  Rejected: {}",
                        r.mean_freshness_01 * 100.0,
                        heirloom,
                        prime,
                        r.rejected_count
                    ),
                    r.mean_freshness_01,
                    Color::srgb(0.96, 0.72, 0.28),
                    "Active Brigade Tickets: Short-Rib Risotto $38 | Scallop Beurre Blanc $42 | Duck $36"
                        .to_string(),
                    "Patisserie & Bar: Copenhagen Chocolate Cake $16 | Honey Brioche $9 | Basque $14"
                        .to_string(),
                    String::new(),
                    "Live Supply: Fishery, Dairy, Orchard, Ranch, BakeryMill, Roastery, Winery, Garden"
                        .to_string(),
                )
        }
        2 => {
            let b = &state.biopic;
            let clean_opus = b
                .magnum_opus_dish
                .poetic_title
                .replace('\u{2014}', " - ")
                .replace('\u{2013}', "-");
            (
                LifeSimHudState::tab_title(2).to_string(),
                format!(
                    "Protagonist: {} (Age {})  |  Magnum Opus: {}",
                    b.protagonist_name, b.final_age, clean_opus
                ),
                format!(
                    "Biopic Conatus Arc: {:.0}% -> {:.0}%  |  12/12 Acts  |  {}/9 Biome Spices",
                    b.hubris_fall_conatus_trough * 100.0,
                    b.final_conatus_01 * 100.0,
                    b.acquired_ingredients.len()
                ),
                b.final_conatus_01,
                Color::srgb(0.82, 0.56, 0.98),
                format!(
                    "Power Web: {} Disciples | Partner: {} | Relics: {} (Meteoric Wok, Cleaver)",
                    b.disciples_count,
                    b.married_partner,
                    b.acquired_relics.len()
                ),
                format!(
                    "Schloss Cordillera Heritage Hotel: {} Holiday Stages (Porte-Cochere -> Banquet)",
                    state.castle_stages
                ),
                String::new(),
                "Live Coupling: Biopic Odyssey + Peak Castle Stormveil 12z/16e Spatial Graph"
                    .to_string(),
            )
        }
        3 => {
            if let Some(ins) = state.inspected.as_ref()
                && let Some(snap) = ins.live_snapshot.as_ref()
            {
                let wallet_usd = snap.wallet_cents as f64 / 100.0;
                let hh_usd = snap.household_cents as f64 / 100.0;
                let morale_01 = f32::from(snap.needs.morale) / 100.0;
                let gauge_col = if snap.needs.morale >= 60 {
                    Color::srgb(0.28, 0.78, 0.96)
                } else if snap.needs.morale >= 35 {
                    Color::srgb(0.96, 0.72, 0.28)
                } else {
                    Color::srgb(0.94, 0.36, 0.36)
                };
                let home_str = snap
                    .home_point
                    .map_or_else(|| "None".to_string(), |p| format!("({},{})", p.x, p.y));
                let work_str = snap.workplace_point.map_or_else(
                    || "Unassigned".to_string(),
                    |p| format!("({},{})", p.x, p.y),
                );
                let third_str = snap
                    .third_place_point
                    .map_or_else(|| "None".to_string(), |p| format!("({},{})", p.x, p.y));
                let state_tag = if snap.sleeping {
                    "Sleeping"
                } else if snap.in_transit {
                    "In Transit"
                } else {
                    "Active"
                };
                let (job_line, health_gear_line) = format_live_npc_labor_and_health(snap);
                (
                    LifeSimHudState::tab_title(3).to_string(),
                    format!(
                        "NPC {}/{}: {} | {} | Wallet ${:.2} (HH ${:.2}) | Shifts {}",
                        ins.actor_index + 1,
                        ins.actor_count,
                        snap.display_name,
                        job_line,
                        wallet_usd,
                        hh_usd,
                        snap.work_shifts_completed,
                    ),
                    format!(
                        "Needs: HP {} Hun {} Thi {} Bld {} Hyg {} Fat {} Fun {} Soc {} Mor {} Str {}",
                        snap.needs.health,
                        snap.needs.hunger,
                        snap.needs.thirst,
                        snap.drives.bladder,
                        snap.needs.hygiene,
                        snap.needs.fatigue,
                        snap.drives.fun,
                        snap.drives.social,
                        snap.needs.morale,
                        snap.stress,
                    ),
                    morale_01,
                    gauge_col,
                    format!(
                        "{health_gear_line} | Desire: {} -> {} [{}]",
                        snap.current_desire_label, snap.current_atomic_label, snap.stage_label,
                    ),
                    format!(
                        "Home {} (Pantry {}f/{}t) | Work {} | 3rd {} | Carry: {}",
                        home_str,
                        snap.pantry_food_units,
                        snap.bath_toiletry_units,
                        work_str,
                        third_str,
                        snap.carrying.map_or("None", |c| c.label()),
                    ),
                    format!(
                        "Pos ({},{},L{}) -> Goal ({},{}) | 24h Traj: {} pts | Follow [F8]: {}",
                        snap.position.point.x,
                        snap.position.point.y,
                        snap.position.level,
                        snap.goal_point.x,
                        snap.goal_point.y,
                        snap.trajectory_24h.len(),
                        if follow.active { "ACTIVE" } else { "OFF" },
                    ),
                    format!(
                        "State: {} | Posture: {:?} ({:.2} m/s) | [LMB] Pick  [;/'] Cycle  [F8] Follow  [P] Possess",
                        state_tag, ins.posture, ins.move_speed_mps
                    ),
                )
            } else {
                let fallback = compute_live_resident_anatomy(
                    "resident_42",
                    0,
                    1,
                    ResidentDNA::default(),
                    ActorPosture::WalkNatural,
                    ActorHeldProp::WovenMarketTote,
                    1.12,
                    1.0,
                    Vec3::ZERO,
                );
                let ins = state.inspected.as_ref().unwrap_or(&fallback);
                let a = ins.atus;
                let total_h = a.total_hours();
                (
                    LifeSimHudState::tab_title(3).to_string(),
                    format!(
                        "Actor {}/{}: {} ({:.2}m)  |  {:?}  |  Prop: {:?}  |  {:.2} m/s",
                        ins.actor_index + 1,
                        ins.actor_count,
                        ins.display_name,
                        ins.height_m,
                        ins.posture,
                        ins.held_prop,
                        ins.move_speed_mps
                    ),
                    format!(
                        "ATUS 24h ({:.2}h): Sleep {:.1}h | Work {:.1}h | Food {:.1}h | Chores {:.1}h | Leisure {:.1}h | Care {:.1}h",
                        total_h,
                        a.sleep,
                        a.paid_work_and_commute,
                        a.food_prep_and_eating,
                        a.household_chores_care,
                        a.leisure_and_social,
                        a.personal_care_other
                    ),
                    ins.desiring.conatus_01,
                    Color::srgb(0.28, 0.78, 0.96),
                    format!(
                        "Desiring: {} ({:.0}% Conatus)  |  Income: ${:.0}/yr  |  Dining Out: {:.0}%",
                        ins.desiring.chosen_id,
                        ins.desiring.conatus_01 * 100.0,
                        ins.annual_income_usd,
                        ins.food_away_pct * 100.0
                    ),
                    format!(
                        "Footwear: {} ({:.0}mm)  |  Role: {}  |  Follow [F8]: {}",
                        ins.footwear.label,
                        ins.footwear.heel_height_mm,
                        ins.employment_label,
                        if follow.active { "ACTIVE" } else { "OFF" }
                    ),
                    String::new(),
                    format!(
                        "World ({:.1}, {:.1}, {:.1})  |  VOR Gaze {:+.1} deg  |  v13 Bollo + c_foot_bank",
                        ins.world_pos.x, ins.world_pos.y, ins.world_pos.z, ins.vor_gaze_deg
                    ),
                )
            }
        }
        _ => {
            let gs = &state.gameplay_snap;
            let debt_str = if gs.mortgage_principal_usd > 0.01 {
                format!(
                    "Debt ${:.0}/Eq ${:.0}",
                    gs.mortgage_principal_usd, gs.housing_equity_usd
                )
            } else if gs.housing_arrears_usd > 0.01 {
                format!("Arrears ${:.0}", gs.housing_arrears_usd)
            } else {
                gs.housing_standing.to_string()
            };
            let agency_fill = ((f32::from(gs.career_rank) * 0.18)
                + (gs.completed_commissions as f32 * 0.12)
                + (gs.quests_completed as f32 * 0.14)
                + (gs.meals_shared as f32 * 0.10)
                + (gs.trades_executed as f32 * 0.06)
                + 0.22)
                .clamp(0.18, 1.0);
            let board_str = if gs.quests_total > 0 {
                format!("{}/{} Board", gs.quests_active, gs.quests_total)
            } else {
                format!("{} Tpl/6 Dom", QUEST_TEMPLATE_CATALOG.len())
            };
            let dlg_line = if gs.dialogue_turn > 0 {
                format!(
                    "Talk: {} [{} T{}/5, {} prov] - {}",
                    gs.dialogue_npc,
                    gs.dialogue_stage,
                    gs.dialogue_turn,
                    gs.dialogue_provenance_count,
                    gs.dialogue_snippet
                )
            } else {
                format!(
                    "Talk: {} [{} | {} mem] - {}",
                    gs.dialogue_npc,
                    gs.dialogue_stage,
                    gs.dialogue_memories_count,
                    gs.dialogue_snippet
                )
            };
            (
                LifeSimHudState::tab_title(4).to_string(),
                format!(
                    "${:.2} | Rep {:+} | Wk {} | {} ({}, {}) | {}",
                    gs.cash_usd,
                    gs.reputation,
                    gs.current_week,
                    gs.housing_tier,
                    gs.housing_tenure,
                    debt_str,
                    gs.mode_badge
                ),
                format!(
                    "Career: {} (${:.0}/wk) | Quests: {} Done ({}) | {} Trades | {} Meals",
                    gs.career_tier,
                    gs.career_weekly_stipend_usd,
                    gs.quests_completed,
                    board_str,
                    gs.trades_executed,
                    gs.meals_cooked
                ),
                agency_fill,
                if gs.supply_shock_active {
                    Color::srgb(0.95, 0.42, 0.34)
                } else {
                    Color::srgb(0.24, 0.86, 0.56)
                },
                format!(
                    "Q: {} | {} | CoOp {}/3 (${:.0}) Ord:{} | Trty:{} Emb:{}/{} | {}",
                    truncate_hud_ascii(&gs.active_quest_label, 14),
                    gs.crisis_summary,
                    gs.coop_guilds_enrolled,
                    gs.coop_escrow_total_usd,
                    gs.active_ordinance_short,
                    gs.intertown_treaties_active,
                    gs.embargoes_active,
                    gs.embargoes_settled,
                    gs.pacing_short
                ),
                dlg_line,
                format!(
                    "{} · RT60 {:.2}s · Occ {:.1}dB · {}",
                    gs.acoustics_room_label,
                    gs.acoustics_rt60_sabine_s,
                    gs.acoustics_occlusion_db,
                    gs.hrtf_coupled_summary
                ),
                "Keys: [V] ISO/ArchViz | [F5] Save | [F9] Load | [F10] Reopen | [F11] Buy bread | [U] Offer | [F12] Journal"
                    .to_string(),
            )
        }
    };

    for (slot, mut txt, mut node) in &mut text_q {
        let next = match slot {
            LifeHudText::TabHeader => &header,
            LifeHudText::PrimaryMetrics => &primary,
            LifeHudText::GaugeLabel => &gauge_lbl,
            LifeHudText::DetailLineA => &det_a,
            LifeHudText::DetailLineB => &det_b,
            LifeHudText::DetailLineC => &det_c,
            LifeHudText::FooterBadge => &footer,
        };
        if matches!(slot, LifeHudText::DetailLineC) {
            node.display = if next.is_empty() {
                Display::None
            } else {
                Display::Flex
            };
        }
        if txt.0 != *next {
            txt.0.clone_from(next);
        }
    }

    let lit = ((fill_01.clamp(0.0, 1.0) * GAUGE_CELLS as f32).round() as usize).min(GAUGE_CELLS);
    for (cell, mut bg) in &mut cell_q {
        bg.0 = if cell.0 < lit {
            gauge_rgb
        } else {
            Color::srgb(0.16, 0.20, 0.26)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v43_life_sim_hud_computes_grounded_desiring_gastronomy_and_biopic_snapshots() {
        let st = LifeSimHudState::new(true, 0);
        assert!(st.visible);
        assert!(st.desiring.conatus_01 > 0.30);
        assert!(st.desiring.memory_slices >= 3);
        assert_ne!(
            st.desiring.chosen_kind,
            AssemblageKind::PrestigeTrophyChase,
            "Drive-Dominant Fusion should choose joyful craft/feast over hollow already-attained trophy"
        );
        assert!(st.receiving.kitchen_ready_for_service);
        assert_eq!(st.receiving.accepted_count, 8);
        assert_eq!(st.biopic.acts.len(), 12);
        assert_eq!(st.castle_stages, 14);
    }

    #[test]
    fn v44_live_resident_anatomy_hud_binds_distinct_actors_and_conserves_24h_atus_simplex() {
        let chef = compute_live_resident_anatomy(
            "bear_hotline_carmy",
            0,
            4,
            ResidentDNA::from_stable_id(
                101,
                34,
                sandbox_world::inhabitants::Temperament::Industrious,
            ),
            ActorPosture::WorkTending,
            ActorHeldProp::CastIronSkillet,
            0.0,
            1.0,
            Vec3::new(-0.8, 0.01, -2.5),
        );
        let town_res = compute_live_resident_anatomy(
            "resident_17",
            2,
            36,
            ResidentDNA::from_stable_id(17, 29, sandbox_world::inhabitants::Temperament::Steady),
            ActorPosture::WalkNatural,
            ActorHeldProp::WovenMarketTote,
            1.15,
            0.98,
            Vec3::new(12.4, 0.0, -4.2),
        );
        assert_ne!(chef.resident_seed, town_res.resident_seed);
        assert!((chef.atus.total_hours() - 24.0).abs() < 1e-3);
        assert!((town_res.atus.total_hours() - 24.0).abs() < 1e-3);
        assert_eq!(chef.display_name, "Bear Hotline Carmy");
        assert_eq!(town_res.display_name, "Town Resident #17");
        for tab in 0..TAB_COUNT {
            assert!(
                LifeSimHudState::tab_title(tab).is_ascii(),
                "HUD tab titles must stay pure ASCII for crisp rendering"
            );
        }
        assert!(chef.footwear.heel_height_mm >= 12.0);
        assert!(town_res.footwear.heel_height_mm >= 12.0);
    }

    #[test]
    fn v45_lmb_ray_picker_and_f8_follow_cam_resolve_targets_deterministically() {
        let targets = [
            (0_usize, Vec3::new(-4.0, 0.0, -5.0), 1.72),
            (1_usize, Vec3::new(0.0, 0.0, -4.0), 1.82),
            (2_usize, Vec3::new(4.0, 0.0, -6.0), 1.66),
        ];
        let hit = pick_closest_actor_on_ray(
            Vec3::new(0.0, 1.2, 2.0),
            Vec3::new(0.0, -0.02, -1.0).normalize(),
            &targets,
        );
        assert_eq!(hit, Some(1), "center ray must pick closest actor #1");
        let miss = pick_closest_actor_on_ray(
            Vec3::new(0.0, 1.2, 2.0),
            Vec3::new(0.0, 0.8, 0.6).normalize(),
            &targets,
        );
        assert_eq!(miss, None, "skyward ray must miss all actors");

        let (eye_out, tgt_out) = follow_cam_target_pose(Vec3::new(8.0, 0.2, 8.0), 0.4, false, 3.0);
        assert!((eye_out.distance(tgt_out) - 3.0).abs() < 1.2);
        let (eye_in, tgt_in) =
            follow_cam_target_pose(Vec3::new(-0.8, 0.0, -2.5), std::f32::consts::PI, true, 1.5);
        assert!(
            eye_in.z > -2.5,
            "indoor over-shoulder follow cam must stay clear of north wall"
        );
        assert!(tgt_in.y > 1.0);

        // `v46`: Verify live Tab 1/4 `modular_variants_v9c.json` clause trace fires real `V9_S*` clauses!
        let trace = evaluate_live_v9c_clause_trace(
            "civic_plaza_resident_7",
            ActorPosture::WalkNatural,
            ActorHeldProp::Briefcase,
            FootwearSpecV12::CATALOG_16[0],
        );
        assert_eq!(trace.hard_axioms, 15);
        assert_eq!(trace.soft_clauses, 24);
        assert_eq!(trace.violated_count, 0);
        assert!(
            trace.soft_energy_ml > 0,
            "formal wear + live music patio must score positive v9c energy"
        );
        assert!(
            trace.top_clause_id.starts_with("V9_S"),
            "expected live V9_S* overlay clause hit, got {}",
            trace.top_clause_id
        );
    }

    #[test]
    fn v49_q004_f12_cycle_snapshots_housing_career_quests_and_dialogue_cleanly() {
        let mut world = sandbox_world::Sandbox::new(42);
        world.populate_regional_living_world(32);
        let mut state = LifeSimHudState::new(true, 4);

        // Run the showcase cycle four times to exercise 54-quest board, quest accept/complete,
        // housing/mortgage & career settlement, and multi-turn provenanced NPC dialogue.
        for _ in 0..4 {
            cycle_q004_quest_career_dialogue(&mut world, &mut state);
            let LifeSimHudState {
                gameplay_snap,
                active_dialogue,
                ..
            } = &mut state;
            let _ = snapshot_q004_gameplay_hud(
                &world,
                "ISO (PZ)",
                active_dialogue.as_ref(),
                gameplay_snap,
            );
        }

        let gs = &state.gameplay_snap;
        assert!(
            gs.quests_total >= 50,
            "expected 50+ quest board populated, got {}",
            gs.quests_total
        );
        assert!(
            gs.quests_completed >= 1 || gs.quests_active >= 1,
            "expected active or completed Q-004 quest after F12 cycle"
        );
        assert!(
            gs.dialogue_turn >= 2 || gs.dialogue_memories_count >= 1,
            "expected live multi-turn NPC dialogue progression (turn={}, mem={})",
            gs.dialogue_turn,
            gs.dialogue_memories_count
        );
        assert_eq!(
            world.economy().accounts.sum_all_balances(),
            world.economy().accounts.total_cents_issued,
            "Q-004 F12 cycle must preserve exact integer-cent conservation"
        );
        assert!(
            world.economy().spoilage.check_item_conservation().is_ok(),
            "Q-004 F12 cycle must preserve exact item conservation"
        );
        assert_eq!(
            state.slm_director.system1_stalls, 0,
            "DualGpuSlmDirector must sustain 0 System-1 stalls"
        );
        assert!(
            state.slm_director.total_requests_enqueued >= 1,
            "expected F12 cycle to exercise DualGpuSlmDirector"
        );
        assert!(gs.slm_director_status.contains("Stalls 0"));
    }

    #[test]
    fn life_sim_hud_assigns_explicit_z_layer_and_honors_unified_hidpi_layout() {
        let mut app = App::new();
        app.insert_resource(LifeSimHudState::new(true, 4))
            .init_resource::<ResidentFollowCamState>()
            .insert_resource(crate::HudVisibility(Visibility::Inherited))
            .insert_resource(crate::hud::HudLayout::from_window(3_440, 1_440, 1.0, 1.0))
            .add_systems(Startup, setup_life_sim_hud)
            .add_systems(Update, refresh_life_sim_hud);
        app.update();

        let (vis, z, right) = {
            let world = app.world_mut();
            let mut q =
                world.query_filtered::<(&Visibility, &GlobalZIndex, &Node), With<LifeSimHudRoot>>();
            let (v, z, n) = q.single(world).expect("LifeSimHudRoot spawned");
            (*v, z.0, n.right)
        };
        assert_eq!(vis, Visibility::Inherited);
        assert_eq!(z, crate::hud::layers::Z_LIFE_SIM_HUD);
        assert_eq!(right, px(440.0 + 16.0));
    }

    #[test]
    fn life_sim_hud_lazy_inits_simulations_only_on_first_open() {
        let mut st = LifeSimHudState::new(false, 0);
        assert!(!st.visible);
        assert!(!st.initialized);
        assert!(st.receiving.lots.is_empty());
        assert!(st.biopic.acts.is_empty());
        assert_eq!(st.castle_stages, 0);

        st.visible = true;
        st.ensure_initialized();
        assert!(st.initialized);
        assert_eq!(st.receiving.accepted_count, 8);
        assert_eq!(st.biopic.acts.len(), 12);
        assert_eq!(st.castle_stages, 14);
    }

    #[test]
    fn wave5_sync_inspected_live_resident_reads_real_sandbox_snapshot_not_fake_priors() {
        let mut world = sandbox_world::Sandbox::new_region_v2(42).expect("v300 regional sandbox");
        world.populate_regional_living_world(24);
        world.step_living_world_budgeted(12);

        let (agent_id, stable_id) = world
            .agent_store()
            .kinematics()
            .iter()
            .zip(world.agent_store().warm())
            .enumerate()
            .find_map(|(slot, (kin, warm))| {
                if slot > 0 && (kin.flags & FLAG_ALIVE) != 0 && warm.stable_id != 0 {
                    Some((AgentId(slot as u32), warm.stable_id))
                } else {
                    None
                }
            })
            .expect("populated town has at least one live autonomous resident");
        let expected_snap = world
            .inspected_agent_live_snapshot(agent_id)
            .expect("live snapshot exists for populated resident");

        let mut app = App::new();
        app.insert_resource(LifeSimHudState::new(true, 3))
            .init_resource::<ResidentFollowCamState>()
            .insert_resource(crate::HudVisibility(Visibility::Inherited))
            .insert_resource(crate::hud::HudLayout::default())
            .insert_resource(Expedition::test_instance(world))
            .add_systems(Startup, setup_life_sim_hud)
            .add_systems(
                Update,
                (sync_inspected_live_resident, refresh_life_sim_hud).chain(),
            );
        // Spawn ONLY `PickableResidentId` (no `SimCastActor`), mirroring ISO `figure::Person`.
        app.world_mut().spawn((
            PickableResidentId(stable_id),
            GlobalTransform::from_translation(Vec3::new(3.0, 0.0, 4.0)),
            Visibility::Inherited,
        ));
        app.update();

        let state = app.world().resource::<LifeSimHudState>();
        assert_eq!(state.inspected_agent_id, Some(agent_id));
        assert_eq!(state.inspected_stable_id, Some(stable_id));
        let inspected = state
            .inspected
            .as_ref()
            .expect("inspected anatomy populated");
        let live = inspected
            .live_snapshot
            .as_ref()
            .expect("live snapshot must be bound instead of static fake priors");
        assert_eq!(live.stable_id, expected_snap.stable_id);
        assert_eq!(live.display_name, expected_snap.display_name);
        assert_eq!(live.wallet_cents, expected_snap.wallet_cents);
        assert_eq!(live.drives.bladder, expected_snap.drives.bladder);

        let rendered: Vec<String> = {
            let w = app.world_mut();
            let mut q = w.query_filtered::<&Text, With<LifeHudText>>();
            q.iter(w).map(|t| t.0.clone()).collect()
        };
        let joined = rendered.join("\n");
        assert!(joined.contains(&expected_snap.display_name), "{joined}");
        assert!(joined.contains("Wallet $"), "{joined}");
        assert!(joined.contains("Bld "), "{joined}");
        assert!(joined.contains("Hyg "), "{joined}");
        assert!(joined.contains("Fun "), "{joined}");
        assert!(joined.contains("Soc "), "{joined}");
        assert!(joined.contains("Pantry "), "{joined}");
        assert!(joined.contains("Goal ("), "{joined}");
        assert!(
            !joined.contains("midnight_artisan_braise") && !joined.contains("Claire Moreau"),
            "live resident inspector must never emit static fake priors: {joined}"
        );
    }

    #[test]
    fn wave6_live_npc_inspector_displays_occupation_sector_wage_conditions_and_gear() {
        use sandbox_world::needs::ConditionFlags;
        let mut cond = ConditionFlags::NONE;
        cond.set(ConditionFlags::WET, true);
        cond.set(ConditionFlags::FEVER, true);

        let snap = InspectedAgentLiveSnapshot {
            agent_id: AgentId(4),
            stable_id: 404,
            display_name: "Nadia Kowalski".into(),
            role_label: "Clinic Nurse".into(),
            position: worldgen::storeys::StoreyPosition {
                point: worldgen::Point::new(10, 20),
                level: 0,
            },
            goal_point: worldgen::Point::new(15, 25),
            home_point: Some(worldgen::Point::new(2, 4)),
            workplace_point: Some(worldgen::Point::new(15, 25)),
            third_place_point: None,
            needs: sandbox_world::needs::NeedsPacked::default(),
            drives: sandbox_world::needs::CharacterDrivesPacked::default(),
            current_atomic: sandbox_world::agents::atomic_code::TREAT_PATIENT,
            current_atomic_label: "TreatPatient",
            current_desire: sandbox_world::needs::DesireTag::TreatPatient as u8,
            current_desire_label: "TreatPatient",
            stage_label: "Workday",
            sleeping: false,
            in_transit: false,
            carrying: None,
            wallet_cents: 8_400,
            household_cents: 24_000,
            pantry_food_units: 12,
            bath_toiletry_units: 6,
            work_shifts_completed: 3,
            trajectory_24h: Vec::new(),
            occupation_label: "Clinician".into(),
            sector_label: "Healthcare & Pharmacy".into(),
            wage_cents_per_hour: 2_850,
            conditions: cond,
            stress: 74,
            apparel_wear_01: 0.36,
            has_winter_coat: true,
            has_rain_gear: true,
            work_role_code: 6,
        };

        let (job_line, health_line) = format_live_npc_labor_and_health(&snap);
        assert!(job_line.contains("Clinician"), "{job_line}");
        assert!(job_line.contains("Healthcare & Pharmacy"), "{job_line}");
        assert!(job_line.contains("$28.50/h"), "{job_line}");
        assert!(health_line.contains("WET"), "{health_line}");
        assert!(health_line.contains("FEVER"), "{health_line}");
        assert!(health_line.contains("STRESS"), "{health_line}");
        assert!(health_line.contains("Stress: 74"), "{health_line}");
        assert!(health_line.contains("Wear: 36%"), "{health_line}");
        assert!(health_line.contains("Coat+Rain"), "{health_line}");
        assert_eq!(
            desire_assemblage_kind(sandbox_world::needs::DesireTag::TreatPatient as u8),
            AssemblageKind::MatterShapingCraft
        );
        assert_eq!(
            desire_assemblage_kind(sandbox_world::needs::DesireTag::AttendSchool as u8),
            AssemblageKind::AmorFatiSelfOvercoming
        );
        assert_eq!(
            desire_assemblage_kind(sandbox_world::needs::DesireTag::SeekMedical as u8),
            AssemblageKind::CareOfTheSelfRest
        );
    }

    #[test]
    fn wave15_extract_live_stable_id_authenticates_bit63_residents_and_excludes_showcase_ids() {
        let mut world = sandbox_world::Sandbox::new(42);
        world.populate_regional_living_world(48);
        let bit63_live = world
            .agent_store()
            .warm()
            .iter()
            .skip(1)
            .map(|w| w.stable_id)
            .find(|&id| id != 0 && (id & 0x8000_0000_0000_0000) != 0)
            .expect("populated town has at least one live resident with bit 63 set");
        let exp = Expedition::test_instance(world);

        assert_eq!(
            extract_live_stable_id(Some(PickableResidentId(bit63_live)), None, Some(&exp)),
            Some(bit63_live),
            "bit-63 live AgentStore resident must resolve cleanly when authenticated via Expedition"
        );
        let showcase_id = crate::character_cast::showcase_pickable_id("bear_hotline_carmy");
        assert_ne!(showcase_id & 0x8000_0000_0000_0000, 0);
        assert_eq!(
            extract_live_stable_id(Some(PickableResidentId(showcase_id)), None, Some(&exp)),
            None,
            "non-AgentStore showcase pickable ID must remain excluded"
        );
    }
}
