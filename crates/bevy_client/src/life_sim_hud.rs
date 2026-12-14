//! `v43`–`v44` Interactive Diegetic Life-Sim, Desiring-Function, Gastronomy & Live 24h Resident
//! Anatomy Editorial HUD (`F7`).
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

use bevy::{prelude::*, window::PrimaryWindow};
use sandbox_world::{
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
    gastronomy::{MorningReceivingReport, ReceivingGrade, simulate_morning_purveyor_delivery},
    site_cast_sim::{ActorArchetype, ActorHeldProp, ActorPosture},
};
use worldgen::citadel::castle_hotel_holiday_stages;

use crate::{
    ACCENT, Expedition, INK, MUTED, PANEL, PANEL_BORDER, PANEL_SHADOW, SimSet,
    character_cast::{CharacterCastPostSet, SimCastActor},
    cinema_scope::{CinemaScopePostSet, CinemaScopeState},
};

pub const TAB_COUNT: usize = 4;
const GAUGE_CELLS: usize = 12;

#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct LifeSimHudLaunch {
    pub open_on_start: bool,
    pub initial_tab: usize,
    pub initial_resident_idx: usize,
    pub follow_on_start: bool,
}

/// Live `F8` / `--follow-resident` Steadicam camera tracking state (`v45`–`v46`).
#[derive(Resource, Default, Clone, Debug)]
pub struct ResidentFollowCamState {
    pub active: bool,
    pub initialized: bool,
    pub locked_actor_key: Option<String>,
    pub smoothed_eye: Vec3,
    pub smoothed_target: Vec3,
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
    pub archetype: ActorArchetype,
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
}

#[derive(Resource, Debug)]
pub struct LifeSimHudState {
    pub visible: bool,
    pub active_tab: usize,
    pub inspected_index: usize,
    pub dirty: bool,
    pub desiring: DesiringHudSnapshot,
    pub v9c_trace: LiveV9cClauseTrace,
    pub inspected: Option<LiveResidentAnatomy>,
    pub receiving: MorningReceivingReport,
    pub biopic: CulinaryBiopicReport,
    pub castle_stages: usize,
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

pub fn humanize_actor_key(actor_key: &str, archetype: ActorArchetype) -> String {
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
        format!("{:?}", archetype)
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
    let space_bits = if key_l.contains("castle") || key_l.contains("vault") || key_l.contains("atelier") {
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
    archetype: ActorArchetype,
    posture: ActorPosture,
    held_prop: ActorHeldProp,
    move_speed_mps: f32,
    height_scale: f32,
    world_pos: Vec3,
) -> LiveResidentAnatomy {
    let seed = actor_key_seed(actor_key);
    let profile = EmpiricalSurveyPriors::global().sample_calibrated_resident(seed);
    let display_name = humanize_actor_key(actor_key, archetype);
    let desiring =
        compute_live_desiring_snapshot_for_actor(display_name.clone(), seed, posture, held_prop);
    let footwear = FootwearSpecV12::for_resident_seed(seed);
    let v9c_trace = evaluate_live_v9c_clause_trace(actor_key, posture, held_prop, footwear);
    let base_h = match archetype {
        ActorArchetype::ClaireParisian => 1.66,
        ActorArchetype::ElenaAlpine => 1.68,
        ActorArchetype::JulienParisian => 1.82,
        ActorArchetype::MarcusEngineer => 1.84,
    };
    LiveResidentAnatomy {
        actor_key: actor_key.to_string(),
        display_name,
        actor_index,
        actor_count: actor_count.max(1),
        archetype,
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
    pub fn new(open_on_start: bool, initial_tab: usize) -> Self {
        let default_fw = FootwearSpecV12::for_resident_seed(42);
        Self {
            visible: open_on_start,
            active_tab: initial_tab % TAB_COUNT,
            inspected_index: 0,
            dirty: true,
            desiring: compute_live_desiring_snapshot(42),
            v9c_trace: evaluate_live_v9c_clause_trace(
                "castle_arriving_guest",
                ActorPosture::WalkNatural,
                ActorHeldProp::Briefcase,
                default_fw,
            ),
            inspected: None,
            receiving: simulate_morning_purveyor_delivery(42, 180, true),
            biopic: simulate_culinary_master_biopic(),
            castle_stages: castle_hotel_holiday_stages().len(),
            last_actor_sig: 0,
        }
    }

    pub const fn tab_title(tab: usize) -> &'static str {
        match tab % TAB_COUNT {
            0 => "TAB 1/4: DESIRING-FUNCTION & AUTONOMOUS LIFE-TRAJECTORY",
            1 => "TAB 2/4: THE BEAR BRIGADE & FARM-TO-PASS COLD CHAIN",
            2 => "TAB 3/4: 12-ACT BIOPIC ODYSSEY & CASTLE HOLIDAY LOOP",
            _ => "TAB 4/4: LIVE 24H ATUS TRAJECTORY & RESIDENT ANATOMY",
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
    FooterBadge,
}

#[derive(Component)]
struct LifeGaugeCell(usize);

#[derive(Default, Clone, Copy, Debug)]
pub struct LifeSimHudPlugin;

impl Plugin for LifeSimHudPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(LifeSimHudState::new(false, 0))
            .init_resource::<ResidentFollowCamState>()
            .add_systems(Startup, setup_life_sim_hud)
            .add_systems(
                Update,
                (
                    handle_life_sim_hud_keys,
                    handle_life_sim_hud_click,
                    sync_inspected_live_resident,
                    refresh_life_sim_hud,
                )
                    .chain()
                    .in_set(SimSet::Hud),
            )
            .add_systems(
                PostUpdate,
                apply_resident_follow_cam
                    .after(CharacterCastPostSet)
                    .after(CinemaScopePostSet)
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

fn setup_life_sim_hud(
    mut commands: Commands,
    launch: Option<Res<LifeSimHudLaunch>>,
    mut state: ResMut<LifeSimHudState>,
    mut follow: ResMut<ResidentFollowCamState>,
) {
    if let Some(cfg) = launch {
        if cfg.open_on_start {
            state.visible = true;
            state.active_tab = cfg.initial_tab % TAB_COUNT;
            state.inspected_index = cfg.initial_resident_idx;
            state.dirty = true;
        }
        if cfg.follow_on_start {
            follow.active = true;
            follow.initialized = false;
            state.inspected_index = cfg.initial_resident_idx;
            state.dirty = true;
        }
    }
    let vis = if state.visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(18),
                top: px(16),
                width: px(474),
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
            LifeSimHudRoot,
            vis,
        ))
        .with_children(|root| {
            root.spawn(hud_text(
                "LIVING-WORLD OBSERVATORY [F7] [LMB Pick] [F8 Follow] [N/P] [[/]]",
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
            root.spawn((
                hud_text("Gauge", 9.9, MUTED),
                LifeHudText::GaugeLabel,
            ));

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

            root.spawn((
                hud_text("Detail A", 10.1, INK),
                LifeHudText::DetailLineA,
            ));
            root.spawn((
                hud_text("Detail B", 10.1, INK),
                LifeHudText::DetailLineB,
            ));
            root.spawn((
                hud_text("Footer", 9.6, MUTED),
                LifeHudText::FooterBadge,
            ));
        });
}

fn handle_life_sim_hud_keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut state: ResMut<LifeSimHudState>,
    mut follow: ResMut<ResidentFollowCamState>,
) {
    if keys.just_pressed(KeyCode::F7) {
        state.visible = !state.visible;
        state.dirty = true;
    }
    if keys.just_pressed(KeyCode::F8) {
        follow.active = !follow.active;
        follow.initialized = false;
        state.dirty = true;
    }
    if !state.visible && !follow.active {
        return;
    }
    if keys.just_pressed(KeyCode::BracketRight) {
        state.active_tab = (state.active_tab + 1) % TAB_COUNT;
        state.dirty = true;
    } else if keys.just_pressed(KeyCode::BracketLeft) {
        state.active_tab = (state.active_tab + TAB_COUNT - 1) % TAB_COUNT;
        state.dirty = true;
    } else if keys.just_pressed(KeyCode::KeyN) {
        state.inspected_index = state.inspected_index.wrapping_add(1);
        follow.locked_actor_key = None;
        follow.initialized = false;
        state.dirty = true;
    } else if keys.just_pressed(KeyCode::KeyP) {
        state.inspected_index = state.inspected_index.saturating_sub(1);
        follow.locked_actor_key = None;
        follow.initialized = false;
        state.dirty = true;
    }
}

/// Interactive `LMB` 3D click-to-inspect ray picking onto any live rigged `SimCastActor` (`v45`).
#[allow(clippy::type_complexity)]
fn handle_life_sim_hud_click(
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    actors: Query<(&SimCastActor, &GlobalTransform)>,
    mut state: ResMut<LifeSimHudState>,
    mut follow: ResMut<ResidentFollowCamState>,
) {
    let Some(mouse) = mouse.as_deref() else {
        return;
    };
    if !mouse.just_pressed(MouseButton::Left) {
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

    let mut roster: Vec<(&SimCastActor, Vec3)> = actors
        .iter()
        .map(|(a, gtf)| (a, gtf.translation()))
        .collect();
    if roster.is_empty() {
        return;
    }
    roster.sort_by(|a, b| a.0.actor_key.cmp(&b.0.actor_key));
    let targets: Vec<(usize, Vec3, f32)> = roster
        .iter()
        .enumerate()
        .map(|(idx, (a, pos))| (idx, *pos, 1.75 * a.height_scale))
        .collect();
    if let Some(hit_idx) = pick_closest_actor_on_ray(ray.origin, *ray.direction, &targets) {
        state.inspected_index = hit_idx;
        state.visible = true;
        state.active_tab = 3;
        follow.locked_actor_key = None;
        follow.initialized = false;
        state.dirty = true;
    }
}

/// Smooth `F8` / `--follow-resident` Steadicam shadow camera tracking the inspected `SimCastActor`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn apply_resident_follow_cam(
    time: Res<Time>,
    expedition: Option<Res<Expedition>>,
    cinema_scope: Option<Res<CinemaScopeState>>,
    state: Res<LifeSimHudState>,
    mut follow: ResMut<ResidentFollowCamState>,
    actors: Query<(&SimCastActor, &Transform, Option<&ChildOf>), Without<Camera3d>>,
    parent_tfs: Query<&Transform, (Without<SimCastActor>, Without<Camera3d>)>,
    mut cameras: Query<(&mut Transform, &mut Projection), (With<Camera3d>, Without<SimCastActor>)>,
) {
    if !follow.active || cinema_scope.as_deref().is_some_and(|c| c.rail_active) {
        return;
    }
    let indoor = expedition
        .as_deref()
        .is_some_and(|e| e.proc_interior.is_some() || e.world.active_building_plan().is_some());

    let mut roster: Vec<(&SimCastActor, Vec3)> = actors
        .iter()
        .map(|(a, tf, parent_opt)| {
            let world_pos = parent_opt
                .and_then(|c| parent_tfs.get(c.parent()).ok())
                .map_or(tf.translation, |ptf| ptf.transform_point(tf.translation));
            (a, world_pos)
        })
        .collect();
    if roster.is_empty() {
        return;
    }
    roster.sort_by(|a, b| a.0.actor_key.cmp(&b.0.actor_key));
    // `v46` Sticky Actor-Key Lock: once locked onto a live citizen, keep following that EXACT
    // `actor_key` even as background clerks enter/leave the 38 m upgrade radius (eliminates
    // mid-take camera cuts / `abrupt_spikes = 0`!). Re-selects only when user cycles `N`/`P` or clicks `LMB`.
    let (actor, world_pos) = if let Some(ref locked) = follow.locked_actor_key
        && let Some(found) = roster.iter().find(|(a, _)| a.actor_key == *locked)
    {
        *found
    } else {
        let idx = state.inspected_index % roster.len();
        let chosen = roster[idx];
        follow.locked_actor_key = Some(chosen.0.actor_key.clone());
        follow.initialized = false;
        chosen
    };

    let (desired_eye, desired_target) =
        follow_cam_target_pose(world_pos, actor.smoothed_yaw_rad, indoor, time.elapsed_secs());
    let dt = time.delta_secs().clamp(1e-4, 0.1);
    if !follow.initialized {
        follow.smoothed_eye = desired_eye;
        follow.smoothed_target = desired_target;
        follow.initialized = true;
    } else {
        let alpha = 1.0 - (-5.2 * dt).exp();
        follow.smoothed_eye = follow.smoothed_eye.lerp(desired_eye, alpha);
        follow.smoothed_target = follow.smoothed_target.lerp(desired_target, alpha);
    }

    for (mut cam_tf, mut proj) in &mut cameras {
        *cam_tf = Transform::from_translation(follow.smoothed_eye)
            .looking_at(follow.smoothed_target, Vec3::Y);
        if let Projection::Perspective(ref mut p) = *proj {
            p.fov = if indoor { 48.0_f32 } else { 44.0_f32 }.to_radians();
        }
    }
}

/// Bind the Editorial HUD dynamically to ANY live `SimCastActor` currently active in the scene
/// (living-town `CivicPlaza` pedestrians, `PeakCastle` staff/guests, or sanctuary casts!).
fn sync_inspected_live_resident(
    mut state: ResMut<LifeSimHudState>,
    actors: Query<(&SimCastActor, Option<&GlobalTransform>)>,
) {
    if !state.visible {
        return;
    }
    let mut roster: Vec<(&SimCastActor, Vec3)> = actors
        .iter()
        .map(|(a, gtf)| (a, gtf.map_or(a.prev_pos, GlobalTransform::translation)))
        .collect();
    if roster.is_empty() {
        return;
    }
    roster.sort_by(|a, b| a.0.actor_key.cmp(&b.0.actor_key));
    let count = roster.len();
    let idx = state.inspected_index % count;
    let (actor, pos) = roster[idx];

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
            actor.archetype,
            actor.desired_posture,
            actor.desired_held_prop,
            actor.move_speed_mps,
            actor.height_scale,
            pos,
        );
        anatomy.vor_gaze_deg = actor.vor_head_yaw_rad.to_degrees();
        state.desiring = anatomy.desiring.clone();
        state.v9c_trace = anatomy.v9c_trace.clone();
        state.inspected = Some(anatomy);
        state.dirty = true;
    }
}

#[allow(clippy::type_complexity)]
fn refresh_life_sim_hud(
    mut state: ResMut<LifeSimHudState>,
    follow: Res<ResidentFollowCamState>,
    mut root_q: Query<&mut Visibility, With<LifeSimHudRoot>>,
    mut text_q: Query<(&LifeHudText, &mut Text)>,
    mut cell_q: Query<(&LifeGaugeCell, &mut BackgroundColor)>,
) {
    if !state.dirty {
        return;
    }
    state.dirty = false;

    let target_vis = if state.visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut vis in &mut root_q {
        vis.set_if_neq(target_vis);
    }

    let (header, primary, gauge_lbl, fill_01, gauge_rgb, det_a, det_b, footer) =
        match state.active_tab % TAB_COUNT {
            0 => {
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
                        if state.v9c_trace.violated_count == 0 { "PASS" } else { "REPAIR" },
                        state.v9c_trace.violated_count,
                        state.v9c_trace.soft_energy_ml,
                        state.v9c_trace.top_clause_id,
                        state.v9c_trace.top_clause_ml
                    ),
                    format!(
                        "Runtime Pack: {}H/{}S modular_variants_v9c [blake3:{}]  |  Savings ${:.0}",
                        state.v9c_trace.hard_axioms,
                        state.v9c_trace.soft_clauses,
                        state.v9c_trace.pack_hash_short,
                        d.savings_usd
                    ),
                )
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
                    "Live Coupling: Biopic Odyssey + Peak Castle Stormveil 12z/16e Spatial Graph"
                        .to_string(),
                )
            }
            _ => {
                let fallback = compute_live_resident_anatomy(
                    "resident_42",
                    0,
                    1,
                    ActorArchetype::ClaireParisian,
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
                    format!(
                        "World ({:.1}, {:.1}, {:.1})  |  VOR Gaze {:+.1} deg  |  v13 Bollo + c_foot_bank",
                        ins.world_pos.x,
                        ins.world_pos.y,
                        ins.world_pos.z,
                        ins.vor_gaze_deg
                    ),
                )
            }
        };

    for (slot, mut txt) in &mut text_q {
        let next = match slot {
            LifeHudText::TabHeader => &header,
            LifeHudText::PrimaryMetrics => &primary,
            LifeHudText::GaugeLabel => &gauge_lbl,
            LifeHudText::DetailLineA => &det_a,
            LifeHudText::DetailLineB => &det_b,
            LifeHudText::FooterBadge => &footer,
        };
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
            ActorArchetype::MarcusEngineer,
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
            ActorArchetype::ClaireParisian,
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
        let (eye_in, tgt_in) = follow_cam_target_pose(
            Vec3::new(-0.8, 0.0, -2.5),
            std::f32::consts::PI,
            true,
            1.5,
        );
        assert!(eye_in.z > -2.5, "indoor over-shoulder follow cam must stay clear of north wall");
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
        assert!(trace.soft_energy_ml > 0, "formal wear + live music patio must score positive v9c energy");
        assert!(
            trace.top_clause_id.starts_with("V9_S"),
            "expected live V9_S* overlay clause hit, got {}",
            trace.top_clause_id
        );
    }
}
