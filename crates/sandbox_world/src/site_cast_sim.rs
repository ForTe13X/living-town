//! `v35` Sim-Engine-Driven Site Actor & Action-Grounding Bridge (`site_cast_sim`).
//!
//! Replaces static decorative character spawns with a deterministic, pure-Rust simulation layer
//! directly coupled to:
//! 1. [`crate::autonomous_life`] — empirically calibrated resident cohort identities, vocations &
//!    Spinoza `Conatus` vitality.
//! 2. [`crate::city_block_slice::KonbiniLiveShelfState`] — live maritime supply-chain & `--port-shock`
//!    shelf depletion driving the Konbini clerk's POS vs. stock-audit routine.
//! 3. [`crate::alpine_pilgrimage::AlpinePilgrimageReport`] — high-altitude `SpO2` & AMS physiology
//!    modulating climber ascent cadence and breath-recovery pauses along exact switchback risers.
//! 4. [`crate::inhabitants::Activity`] — canonical `1:1` posture & archetype mapper plugging our
//!    Cycles-baked `v35` characters directly into the living-world town `Resident` loop!
//!
//! Every actor pose is action-grounded to a physical affordance slot (seated at a real chair/table,
//! walking an obstacle-free corridor, tending a real counter/valve/hearth, or climbing exact stone
//! steps with `0.000 m` vertical error).
#![warn(clippy::unwrap_used)]
#![allow(deprecated)]

use std::f32::consts::{FRAC_PI_2, PI};

use serde::Serialize;

use crate::alpine_pilgrimage::AlpinePilgrimageReport;
use crate::city_block_slice::KonbiniLiveShelfState;
pub use crate::dining_v53::{
    DinerSeatInput, DiningCourseStage, DiningVenueKind, SeatedMultiCourseDiningSession,
    UtensilGripKind,
};
use crate::inhabitants::{Activity, Temperament};
use crate::physics_kinetics::sample_switchback_kcc_pose;
use crate::resident_dna::{DNA_REFERENCE_YEAR, ResidentDNA};
pub use crate::zeroclip_v14::{HeldPropClothCapsule, HeldPropContactKind};
pub use worldgen::regional::nav_topology::{
    NON_GRID_ROAD_SURFACE_OFFSET_M, NON_GRID_SIDEWALK_SURFACE_OFFSET_M,
};
pub use worldgen::regional::plaza_elevation::{
    CAFE_PATIO_SLAB_RAISE_M, CIVIC_PLAZA_MASONRY_SLAB_Y, CIVIC_PLAZA_OCTAGON_APRON_Y,
    CIVIC_PLAZA_OUTER_STEP_Y, CIVIC_PLAZA_PLANTER_RIM_Y, CIVIC_PLAZA_TERRACE_STEP_Y,
    FOOD_TRUCK_PLAZA_SLAB_Y, PlazaSurfaceKind, PlazaSurfaceSample, TAVERN_TERRACE_SLAB_RAISE_M,
    sample_civic_plaza_local_surface,
};

/// Which flagship showcase site is active.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
pub enum SiteCastSite {
    RueDeSeine,
    KonbiniInterior,
    NuclearTwin,
    AlpinePilgrim,
    GlacialLake,
    CharacterCast,
    BearKitchen,
    LegendSanctuary,
    PeakCastleHotel,
    BurgerFrontier,
    ViceroyVault,
    GlacierCellar,
    BasaltHearth,
    AtelierEmporium,
}

/// Action-grounded `v44` physical held PBR prop attached to `R_Hand`/`L_Hand` (`M1 = 0`, KTX2 PBR).
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
pub enum ActorHeldProp {
    None,
    Briefcase,
    TrekkingPole,
    OpenBook,
    EspressoCup,
    CastIronSkillet,
    WoodenTastingSpoon,
    WovenMarketTote,
    BrassLantern,
    GlacierCleaver,
    LuthierViolin,
}

impl ActorHeldProp {
    /// Default posture-derived hand prop for living-world town residents.
    pub const fn from_posture(posture: ActorPosture) -> Self {
        match posture {
            ActorPosture::CarryBag => Self::Briefcase,
            ActorPosture::ClimbStairs => Self::TrekkingPole,
            ActorPosture::SitReading => Self::OpenBook,
            ActorPosture::SitTable => Self::EspressoCup,
            ActorPosture::ShopBrowse => Self::WovenMarketTote,
            ActorPosture::CookStove => Self::CastIronSkillet,
            ActorPosture::IdleRelaxed
            | ActorPosture::WalkNatural
            | ActorPosture::ConverseNatural
            | ActorPosture::WorkTending
            | ActorPosture::StrutBrisk
            | ActorPosture::LookAround
            | ActorPosture::WarmWave
            | ActorPosture::RestStretch
            | ActorPosture::UseToilet
            | ActorPosture::TakeShower
            | ActorPosture::WashHands
            | ActorPosture::SupineBed
            | ActorPosture::OperateMachine
            | ActorPosture::EntertainCheer
            | ActorPosture::CleanSweep
            | ActorPosture::TreatPatient
            | ActorPosture::RepairUtility => Self::None,
        }
    }
}

/// Legacy archetype classification mapped onto canonical CC0 v3 `LOD0` (`ResidentDNA` + `ResidentMeshAssembler`).
#[deprecated(
    note = "Replaced at runtime by ResidentDNA + ResidentMeshAssembler; kept for telemetry/critic compat"
)]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
pub enum ActorArchetype {
    /// `1.67 m` female — Parisian Konbini Artisan / Bistro Guest / Lakeside Pilgrim (CC0 v3 `LOD0`).
    ClaireParisian,
    /// `1.81 m` male — Parisian Café Patron / Architect / Shift Supervisor (CC0 v3 `LOD0`).
    JulienParisian,
    /// `1.71 m` female — Alpine Mountaineer / Bistro Companion / Sanctuary Keeper (CC0 v3 `LOD0`).
    ElenaAlpine,
    /// `1.83 m` male — NRC Plant Safety Engineer / Alpine Lead / Boulevard Commuter (CC0 v3 `LOD0`).
    MarcusEngineer,
}

impl ActorArchetype {
    pub const fn asset_path(self) -> &'static str {
        match self {
            Self::ClaireParisian => "kits/characters/cc0_human_v3_sculpt_lod0.glb#archetype=claire",
            Self::JulienParisian => "kits/characters/cc0_human_v3_sculpt_lod0.glb#archetype=julien",
            Self::ElenaAlpine => "kits/characters/cc0_human_v3_sculpt_lod0.glb#archetype=elena",
            Self::MarcusEngineer => "kits/characters/cc0_human_v3_sculpt_lod0.glb#archetype=marcus",
        }
    }

    /// Calibrated biomechanical horizontal walking speed (`natural_stride_m / 1.20 s`) baked into
    /// each `v38` `Walk_Natural` clip so Bevy playback speed locks to `0.0%` foot sliding.
    pub const fn natural_walk_speed_mps(self) -> f32 {
        match self {
            Self::ClaireParisian => 1.12,
            Self::JulienParisian => 1.20,
            Self::ElenaAlpine => 1.15,
            Self::MarcusEngineer => 1.22,
        }
    }

    /// Calibrated biomechanical horizontal climbing speed for the `v38` `Climb_Stairs` clip
    /// (`~0.35 m` horizontal run per `1.33 s` two-riser stone stair stride).
    pub const fn natural_climb_speed_mps(self) -> f32 {
        match self {
            Self::ClaireParisian | Self::ElenaAlpine => 0.25,
            Self::JulienParisian | Self::MarcusEngineer => 0.28,
        }
    }

    /// Deterministically select a `v35` character archetype for any living-world `Resident`
    /// based on their real simulation `occupation`, `interior_use`, and stable `appearance` hash.
    pub fn for_living_resident(
        appearance: u64,
        occupation: &str,
        interior_use: worldgen::furnishing::InteriorUse,
    ) -> Self {
        let occ = occupation.to_ascii_lowercase();
        if occ.contains("engineer")
            || occ.contains("machinist")
            || occ.contains("smith")
            || occ.contains("metal")
            || occ.contains("works")
            || occ.contains("warehouse")
            || matches!(
                interior_use,
                worldgen::furnishing::InteriorUse::Metalworking
                    | worldgen::furnishing::InteriorUse::Woodworking
            )
        {
            return if (appearance & 1) == 0 {
                Self::MarcusEngineer
            } else {
                Self::JulienParisian
            };
        }
        if occ.contains("guide")
            || occ.contains("forager")
            || occ.contains("gardener")
            || occ.contains("nurse")
            || matches!(
                interior_use,
                worldgen::furnishing::InteriorUse::Clinical
                    | worldgen::furnishing::InteriorUse::Nursing
            )
        {
            return if (appearance & 1) == 0 {
                Self::ElenaAlpine
            } else {
                Self::ClaireParisian
            };
        }
        match appearance % 4 {
            0 => Self::ClaireParisian,
            1 => Self::JulienParisian,
            2 => Self::ElenaAlpine,
            _ => Self::MarcusEngineer,
        }
    }
}

/// Canonical animation postures for CC0 actors: `0..=11` map 1:1 to baked `v40` `char_*.glb`
/// NLA clips (`CLIP_COUNT = 12`), while `12..=22` are Wave 5/6 procedural biomechanical posture
/// extensions evaluated on top of their base GLB clip in `character_cast.rs`.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
#[repr(usize)]
pub enum ActorPosture {
    IdleRelaxed = 0,
    WalkNatural = 1,
    ConverseNatural = 2,
    WorkTending = 3,
    SitTable = 4,
    ClimbStairs = 5,
    StrutBrisk = 6,
    SitReading = 7,
    CarryBag = 8,
    LookAround = 9,
    WarmWave = 10,
    RestStretch = 11,
    UseToilet = 12,
    TakeShower = 13,
    WashHands = 14,
    SupineBed = 15,
    OperateMachine = 16,
    ShopBrowse = 17,
    EntertainCheer = 18,
    CleanSweep = 19,
    TreatPatient = 20,
    CookStove = 21,
    RepairUtility = 22,
}

impl ActorPosture {
    /// Number of baked NLA animation clips in `char_*.glb` (`0..=11`).
    pub const CLIP_COUNT: usize = 12;
    /// Total postures including Wave 5/6 procedural routine & labor extensions (`0..=22`).
    pub const POSTURE_COUNT: usize = 23;

    pub const ALL: [Self; Self::POSTURE_COUNT] = [
        Self::IdleRelaxed,
        Self::WalkNatural,
        Self::ConverseNatural,
        Self::WorkTending,
        Self::SitTable,
        Self::ClimbStairs,
        Self::StrutBrisk,
        Self::SitReading,
        Self::CarryBag,
        Self::LookAround,
        Self::WarmWave,
        Self::RestStretch,
        Self::UseToilet,
        Self::TakeShower,
        Self::WashHands,
        Self::SupineBed,
        Self::OperateMachine,
        Self::ShopBrowse,
        Self::EntertainCheer,
        Self::CleanSweep,
        Self::TreatPatient,
        Self::CookStove,
        Self::RepairUtility,
    ];

    /// Safe baked GLB clip slot index (`0..CLIP_COUNT`) used to drive the underlying NLA track.
    pub const fn clip_index(self) -> usize {
        match self {
            Self::UseToilet => Self::SitTable as usize,
            Self::TakeShower | Self::SupineBed => Self::IdleRelaxed as usize,
            Self::WashHands
            | Self::OperateMachine
            | Self::CleanSweep
            | Self::TreatPatient
            | Self::CookStove
            | Self::RepairUtility => Self::WorkTending as usize,
            Self::ShopBrowse => Self::LookAround as usize,
            Self::EntertainCheer => Self::WarmWave as usize,
            _ => self as usize,
        }
    }

    /// Full enum index (`0..POSTURE_COUNT`) including procedural extensions.
    pub const fn posture_index(self) -> usize {
        self as usize
    }

    /// True if this posture layers Wave 5/6 procedural routine/labor joint offsets atop a base clip.
    pub const fn is_procedural_extension(self) -> bool {
        matches!(
            self,
            Self::UseToilet
                | Self::TakeShower
                | Self::WashHands
                | Self::SupineBed
                | Self::OperateMachine
                | Self::ShopBrowse
                | Self::EntertainCheer
                | Self::CleanSweep
                | Self::TreatPatient
                | Self::CookStove
                | Self::RepairUtility
        )
    }

    /// Map a canonical `agents::atomic_code` `u8` directly to an action-grounded `ActorPosture`.
    pub const fn from_atomic_code(code: u8) -> Self {
        crate::agents::atomic_code::to_posture(code)
    }

    /// True if this posture is a locomotion gait requiring velocity-coupled stride lock.
    pub const fn is_locomotion(self) -> bool {
        matches!(
            self,
            Self::WalkNatural | Self::StrutBrisk | Self::CarryBag | Self::ClimbStairs
        )
    }

    /// Map any live living-world `sandbox_world::inhabitants::Resident` simulation state directly
    /// onto an action-grounded `v40` 12-behavior animation posture. Never enters seated poses without a chair!
    pub const fn from_resident_activity(activity: Activity, seated_at_chair: bool) -> Self {
        if seated_at_chair {
            return Self::SitTable;
        }
        match activity {
            Activity::Walking => Self::WalkNatural,
            Activity::Working => Self::WorkTending,
            Activity::Eating => Self::ConverseNatural,
            Activity::Browsing => Self::LookAround,
            Activity::Waiting => Self::ConverseNatural,
            Activity::Resting => Self::RestStretch,
        }
    }

    /// Context-aware `v40` living-world behavior selector differentiating library reading,
    /// loaded carrying, brisk commuting, curious browsing, friendly greetings & resting stretches.
    pub const fn from_resident_context(
        activity: Activity,
        seated_at_chair: bool,
        carrying: bool,
        interior_use: worldgen::furnishing::InteriorUse,
        resident_id: u64,
    ) -> Self {
        if seated_at_chair {
            return match interior_use {
                worldgen::furnishing::InteriorUse::Reading
                | worldgen::furnishing::InteriorUse::Meeting => Self::SitReading,
                _ => Self::SitTable,
            };
        }
        if carrying && matches!(activity, Activity::Walking | Activity::Working) {
            return Self::CarryBag;
        }
        match activity {
            Activity::Walking => {
                if resident_id.is_multiple_of(3) {
                    Self::StrutBrisk
                } else {
                    Self::WalkNatural
                }
            }
            Activity::Working => Self::WorkTending,
            Activity::Eating => Self::ConverseNatural,
            Activity::Browsing => Self::LookAround,
            Activity::Waiting => match resident_id % 3 {
                0 => Self::LookAround,
                1 => Self::ConverseNatural,
                _ => Self::WarmWave,
            },
            Activity::Resting => {
                if resident_id.is_multiple_of(2) {
                    Self::RestStretch
                } else {
                    Self::IdleRelaxed
                }
            }
        }
    }
}

/// Explicit physical affordance contract satisfied by an evaluated actor pose.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
pub enum ActorAffordance {
    SeatedAtBistroTable,
    TendingPosCounter,
    AuditingImportShelf,
    WalkingSidewalkCorridor,
    InspectingSteamValves,
    PatrollingTurbineApron,
    AscendingSwitchbackTrail,
    CatchingBreathHypoxia,
    TendingRefugeHearth,
    ContemplatingLakePier,
    SeatedAtPavilionTeaTable,
    GalleryShowcaseLineup,
    TendingHotLineRange,
    PlatingExpoPass,
    PatisserieLamination,
    SeatedAtTastingCounter,
    TendingEighthHearth,
    ForagingViceroyVault,
    CastleValetArrival,
    CastleConciergeReception,
    CastleGreatHallBanquet,
    SearingCraftBurgers,
    CuratingWineCellar,
    InfiltratingViceroyVault,
    HarvestingGlacierIce,
    TendingGeothermalBroth,
    CraftingLuthierViolin,
    CuratingMillionSkuWall,
}

/// External live simulation world snapshot consumed by [`evaluate_site_cast`].
#[derive(Clone, Copy, Debug)]
pub struct SiteSimInputs {
    pub hour_of_day: f32,
    pub sim_time_s: f32,
    pub port_shock_active: bool,
    pub konbini_imported_fill_01: f32,
    pub alpine_spo2_pct: f32,
    pub alpine_ams_score: u8,
}

impl SiteSimInputs {
    pub fn from_live_state(
        hour_of_day: f32,
        sim_time_s: f32,
        shelves: Option<&KonbiniLiveShelfState>,
        port_shock_active: bool,
        alpine: Option<&AlpinePilgrimageReport>,
    ) -> Self {
        let imported_fill = shelves.map_or(if port_shock_active { 0.12 } else { 1.0 }, |s| {
            s.imported_fill_ratio_01
        });
        let (spo2, ams) = alpine.and_then(|r| r.stages.last()).map_or((88.5, 2), |s| {
            (s.spo2_pct, s.lake_louise_ams_score.round() as u8)
        });
        Self {
            hour_of_day: hour_of_day.rem_euclid(24.0),
            sim_time_s: sim_time_s.max(0.0),
            port_shock_active,
            konbini_imported_fill_01: imported_fill,
            alpine_spo2_pct: spo2,
            alpine_ams_score: ams,
        }
    }
}

/// One action-grounded, sim-driven actor pose evaluated for the current simulation instant.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct SimulatedSiteActor {
    pub actor_id: &'static str,
    pub display_name: &'static str,
    pub vocation: &'static str,
    pub archetype: ActorArchetype,
    pub dna: ResidentDNA,
    pub local_pos: [f32; 3],
    pub yaw_rad: f32,
    /// Instantaneous horizontal locomotion speed (`m/s`) used by Bevy to lock stride cadence.
    pub move_speed_mps: f32,
    pub posture: ActorPosture,
    pub held_prop: ActorHeldProp,
    pub affordance: ActorAffordance,
    pub anim_phase_s: f32,
}

fn site_actor_id_hash(actor_id: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in actor_id.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Deterministic `ResidentDNA` constructor for named showcase & site-cast actors.
pub fn site_actor_dna(actor_id: &str, vocation: &str, archetype: ActorArchetype) -> ResidentDNA {
    let id = site_actor_id_hash(actor_id);
    let (sex_bit, age, culture) = match archetype {
        ActorArchetype::ClaireParisian => (0u8, 29u16, 0u8),
        ActorArchetype::JulienParisian => (1u8, 36u16, 1u8),
        ActorArchetype::ElenaAlpine => (0u8, 33u16, 2u8),
        ActorArchetype::MarcusEngineer => (1u8, 44u16, 3u8),
    };
    let mut dna = ResidentDNA::from_resident(
        id,
        DNA_REFERENCE_YEAR.saturating_sub(age),
        culture,
        vocation,
        worldgen::furnishing::InteriorUse::Domestic,
        Temperament::Steady,
        id ^ 0x517c_c1b7_2722_0a95,
    );
    dna.sex_chrom = (dna.sex_chrom & !1) | sex_bit;
    dna
}

/// Shortest-arc smoothstep interpolation between two heading angles (eliminates `180°` snaps).
#[inline]
pub fn lerp_angle_shortest(a: f32, b: f32, t: f32) -> f32 {
    let mut diff = (b - a + PI).rem_euclid(std::f32::consts::TAU) - PI;
    if (diff.abs() - PI).abs() < 1e-4 {
        // Always pivot consistently through +PI (clockwise turn-around) instead of oscillating!
        diff = PI;
    }
    let s = t.clamp(0.0, 1.0);
    let smooth = s * s * (3.0 - 2.0 * s);
    a + diff * smooth
}

/// Smooth $C^1$ trapezoidal ease-in/ease-out progress along `[0, 1]` and its normalized speed.
/// Uses `ramp_frac` at both departure and arrival so characters accelerate and brake smoothly.
fn smooth_travel_profile(u: f32, ramp_frac: f32) -> (f32, f32) {
    let u = u.clamp(0.0, 1.0);
    let r = ramp_frac.clamp(0.02, 0.45);
    // Area under normalized velocity curve: `1 - r` -> peak speed scale `v_peak = 1 / (1 - r)`
    let v_peak = 1.0 / (1.0 - r);
    if u < r {
        let s = u / r;
        // Smooth velocity ramp `v(s) = v_peak * (3s^2 - 2s^3)`? Even cleaner: quadratic/sine ramp:
        // `v(s) = 0.5 * v_peak * (1 - cos(pi * s))` -> integral = `0.5 * v_peak * r * (s - sin(pi*s)/pi)`
        let vel = 0.5 * v_peak * (1.0 - (PI * s).cos());
        let pos = 0.5 * v_peak * r * (s - (PI * s).sin() / PI);
        (pos, vel)
    } else if u <= 1.0 - r {
        let pos_r = 0.5 * v_peak * r;
        let pos = pos_r + v_peak * (u - r);
        (pos, v_peak)
    } else {
        let s = (1.0 - u) / r;
        let vel = 0.5 * v_peak * (1.0 - (PI * s).cos());
        let rem = 0.5 * v_peak * r * (s - (PI * s).sin() / PI);
        ((1.0 - rem).clamp(0.0, 1.0), vel)
    }
}

/// Exact dry-stone switchback riser centerline matching `alpine_sanctuary::build_alpine_pilgrim_scene`.
pub fn alpine_switchback_point(frac_01: f32) -> [f32; 3] {
    let frac = frac_01.clamp(0.0, 1.0);
    let sx = -7.2 + frac * 6.2 + (frac * PI * 1.4).sin() * 0.95;
    let sz = 5.4 - frac * 8.2;
    let sy = 0.18 + frac * 1.92;
    [sx, sy, sz]
}

/// Evaluate a smooth $C^1$ obstacle-free patrol segment with eased acceleration/deceleration AND
/// `0.90 s` smoothstep turnaround pivots at both endpoints (ZERO 180° single-frame yaw snaps!).
/// Returns `(pos, yaw_rad, horiz_speed_mps, is_walking, at_endpoint_a)`.
#[allow(clippy::too_many_arguments)]
fn patrol_segment_smooth(
    a: [f32; 3],
    b: [f32; 3],
    t_s: f32,
    walk_speed_mps: f32,
    dwell_a_s: f32,
    dwell_b_s: f32,
    dwell_a_yaw: Option<f32>,
    dwell_b_yaw: Option<f32>,
) -> ([f32; 3], f32, f32, bool, bool) {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    let dist = (dx * dx + dz * dz).sqrt().max(0.01);
    let avg_speed = walk_speed_mps.max(0.2);
    let walk_s = dist / avg_speed;
    let ramp_frac = (0.58 / walk_s).clamp(0.06, 0.28);
    let turn_s_a = (dwell_a_s * 0.46).clamp(0.72, 1.20);
    let turn_s_b = (dwell_b_s * 0.46).clamp(0.72, 1.20);
    let cycle = dwell_a_s + walk_s + dwell_b_s + walk_s;
    let u = t_s.rem_euclid(cycle);
    let yaw_ab = dx.atan2(dz);
    let yaw_ba = (-dx).atan2(-dz);
    let rest_a = dwell_a_yaw.unwrap_or(yaw_ab);
    let rest_b = dwell_b_yaw.unwrap_or(yaw_ba);

    if u < dwell_a_s {
        // Smoothly pivot from arrival heading `yaw_ba` -> `rest_a` -> departure `yaw_ab`
        let yaw = if u < turn_s_a {
            lerp_angle_shortest(yaw_ba, rest_a, u / turn_s_a)
        } else if u > dwell_a_s - turn_s_a {
            lerp_angle_shortest(rest_a, yaw_ab, (u - (dwell_a_s - turn_s_a)) / turn_s_a)
        } else {
            rest_a
        };
        (a, yaw, 0.0, false, true)
    } else if u < dwell_a_s + walk_s {
        let (f, v_rel) = smooth_travel_profile((u - dwell_a_s) / walk_s, ramp_frac);
        let speed = avg_speed * v_rel;
        (
            [a[0] + dx * f, a[1] + dy * f, a[2] + dz * f],
            yaw_ab,
            speed,
            speed > 0.14,
            false,
        )
    } else if u < dwell_a_s + walk_s + dwell_b_s {
        let local = u - (dwell_a_s + walk_s);
        let yaw = if local < turn_s_b {
            lerp_angle_shortest(yaw_ab, rest_b, local / turn_s_b)
        } else if local > dwell_b_s - turn_s_b {
            lerp_angle_shortest(rest_b, yaw_ba, (local - (dwell_b_s - turn_s_b)) / turn_s_b)
        } else {
            rest_b
        };
        (b, yaw, 0.0, false, false)
    } else {
        let (f, v_rel) =
            smooth_travel_profile((u - (dwell_a_s + walk_s + dwell_b_s)) / walk_s, ramp_frac);
        let speed = avg_speed * v_rel;
        (
            [b[0] - dx * f, b[1] - dy * f, b[2] - dz * f],
            yaw_ba,
            speed,
            speed > 0.14,
            false,
        )
    }
}

/// Continuous non-teleporting Alpine switchback climb-pause-descend-pause cycle along `[f_low, f_high]`.
/// Eliminates harsh `.rem_euclid` backward teleports while driving authentic `ClimbStairs` vs `WalkNatural`.
fn evaluate_switchback_climber(
    f_low: f32,
    f_high: f32,
    t_s: f32,
    up_dur_s: f32,
    down_dur_s: f32,
    dwell_s: f32,
) -> ([f32; 3], f32, f32, ActorPosture, bool) {
    let cycle = up_dur_s + dwell_s + down_dur_s + dwell_s;
    let u = t_s.rem_euclid(cycle);
    let turn_s = (dwell_s * 0.44).clamp(0.65, 1.25);

    let (p_hi, yaw_up_hi) = sample_switchback_kcc_pose(f_high);
    let (p_lo, yaw_up_lo) = sample_switchback_kcc_pose(f_low);
    let yaw_dn_hi = yaw_up_hi + PI;
    let yaw_dn_lo = yaw_up_lo + PI;
    // Approximate arc length along switchback `f_low..f_high` (`~10.5 m` full stair length)
    let span_m = ((p_hi[0] - p_lo[0]).powi(2) + (p_hi[2] - p_lo[2]).powi(2))
        .sqrt()
        .max(0.5);

    if u < up_dur_s {
        let (s, v_rel) = smooth_travel_profile(u / up_dur_s, 0.12);
        let frac = f_low + (f_high - f_low) * s;
        let (pos, yaw) = sample_switchback_kcc_pose(frac);
        let spd = (span_m / up_dur_s) * v_rel;
        let posture = if spd > 0.08 {
            ActorPosture::ClimbStairs
        } else {
            ActorPosture::IdleRelaxed
        };
        (pos, yaw, spd, posture, true)
    } else if u < up_dur_s + dwell_s {
        let loc = u - up_dur_s;
        let yaw = if loc > dwell_s - turn_s {
            lerp_angle_shortest(yaw_up_hi, yaw_dn_hi, (loc - (dwell_s - turn_s)) / turn_s)
        } else {
            yaw_up_hi
        };
        (p_hi, yaw, 0.0, ActorPosture::IdleRelaxed, false)
    } else if u < up_dur_s + dwell_s + down_dur_s {
        let (s, v_rel) = smooth_travel_profile((u - (up_dur_s + dwell_s)) / down_dur_s, 0.12);
        let frac = f_high - (f_high - f_low) * s;
        let (pos, yaw_up) = sample_switchback_kcc_pose(frac);
        let spd = (span_m / down_dur_s) * v_rel;
        let posture = if spd > 0.08 {
            ActorPosture::WalkNatural
        } else {
            ActorPosture::IdleRelaxed
        };
        (pos, yaw_up + PI, spd, posture, false)
    } else {
        let loc = u - (up_dur_s + dwell_s + down_dur_s);
        let yaw = if loc > dwell_s - turn_s {
            lerp_angle_shortest(yaw_dn_lo, yaw_up_lo, (loc - (dwell_s - turn_s)) / turn_s)
        } else {
            yaw_dn_lo
        };
        (p_lo, yaw, 0.0, ActorPosture::IdleRelaxed, false)
    }
}

/// Evaluate all action-grounded, simulation-driven actors for `site` at the current world state.
pub fn evaluate_site_cast(site: SiteCastSite, inputs: SiteSimInputs) -> Vec<SimulatedSiteActor> {
    let t = inputs.sim_time_s;
    match site {
        SiteCastSite::RueDeSeine | SiteCastSite::KonbiniInterior => {
            let mut out = Vec::with_capacity(4);

            // 1. Konbini Artisan Clerk (`Claire`): driven directly by `KonbiniLiveShelfState` & `--port-shock`!
            //    When maritime imports are depleted (`port_shock_active` or `imported_fill < 0.45`),
            //    she steps out to audit the depleted import gondola (`x = +1.45, z = -2.20`);
            //    otherwise she tends the Checkout POS counter cleanly behind the XPBD chef apron!
            let import_depletion =
                inputs.port_shock_active || inputs.konbini_imported_fill_01 < 0.45;
            let (clerk_pos, clerk_yaw, clerk_posture, clerk_aff) = if import_depletion {
                // Auditing depleted import gondola aisle (`x = 1.45` is exact center aisle between gondolas 0.65 & 2.25!)
                (
                    [1.45, 0.15, -2.15],
                    -1.52,
                    ActorPosture::WorkTending,
                    ActorAffordance::AuditingImportShelf,
                )
            } else {
                // Tending Checkout POS & heated brioche bar cleanly behind the live XPBD linen apron (`(-0.72, 0.15, -2.52)`)
                (
                    [-0.72, 0.15, -2.52],
                    0.14,
                    ActorPosture::WorkTending,
                    ActorAffordance::TendingPosCounter,
                )
            };
            out.push(SimulatedSiteActor {
                actor_id: "paris_konbini_clerk",
                display_name: "Claire Moreau",
                vocation: "KonbiniProprietor",
                archetype: ActorArchetype::ClaireParisian,
                dna: site_actor_dna(
                    "paris_konbini_clerk",
                    "KonbiniProprietor",
                    ActorArchetype::ClaireParisian,
                ),
                local_pos: clerk_pos,
                yaw_rad: clerk_yaw,
                move_speed_mps: 0.0,
                posture: clerk_posture,
                held_prop: ActorHeldProp::None,
                affordance: clerk_aff,
                anim_phase_s: 0.25,
            });

            if site == SiteCastSite::RueDeSeine {
                let is_cafe_dining_hour = !(11.5..15.5).contains(&inputs.hour_of_day);
                if is_cafe_dining_hour {
                    out.push(SimulatedSiteActor {
                        actor_id: "paris_cafe_diner_west",
                        display_name: "Elena Laurent",
                        vocation: "FilmCritic",
                        archetype: ActorArchetype::ElenaAlpine,
                        dna: site_actor_dna(
                            "paris_cafe_diner_west",
                            "FilmCritic",
                            ActorArchetype::ElenaAlpine,
                        ),
                        local_pos: [-6.12, 0.128, 1.85],
                        yaw_rad: FRAC_PI_2,
                        move_speed_mps: 0.0,
                        posture: ActorPosture::SitTable,
                        held_prop: ActorHeldProp::EspressoCup,
                        affordance: ActorAffordance::SeatedAtBistroTable,
                        anim_phase_s: 0.40,
                    });
                    out.push(SimulatedSiteActor {
                        actor_id: "paris_cafe_diner_east",
                        display_name: "Julien Delacroix",
                        vocation: "UrbanArchitect",
                        archetype: ActorArchetype::JulienParisian,
                        dna: site_actor_dna(
                            "paris_cafe_diner_east",
                            "UrbanArchitect",
                            ActorArchetype::JulienParisian,
                        ),
                        local_pos: [-5.08, 0.128, 1.85],
                        yaw_rad: -FRAC_PI_2,
                        move_speed_mps: 0.0,
                        posture: ActorPosture::SitTable,
                        held_prop: ActorHeldProp::EspressoCup,
                        affordance: ActorAffordance::SeatedAtBistroTable,
                        anim_phase_s: 1.15,
                    });
                } else {
                    out.push(SimulatedSiteActor {
                        actor_id: "paris_cafe_diner_west",
                        display_name: "Elena Laurent",
                        vocation: "FilmCritic",
                        archetype: ActorArchetype::ElenaAlpine,
                        dna: site_actor_dna(
                            "paris_cafe_diner_west",
                            "FilmCritic",
                            ActorArchetype::ElenaAlpine,
                        ),
                        local_pos: [-6.25, 0.128, 2.55],
                        yaw_rad: 0.72,
                        move_speed_mps: 0.0,
                        posture: ActorPosture::ConverseNatural,
                        held_prop: ActorHeldProp::None,
                        affordance: ActorAffordance::SeatedAtBistroTable,
                        anim_phase_s: 0.40,
                    });
                    out.push(SimulatedSiteActor {
                        actor_id: "paris_cafe_diner_east",
                        display_name: "Julien Delacroix",
                        vocation: "UrbanArchitect",
                        archetype: ActorArchetype::JulienParisian,
                        dna: site_actor_dna(
                            "paris_cafe_diner_east",
                            "UrbanArchitect",
                            ActorArchetype::JulienParisian,
                        ),
                        local_pos: [-4.65, 0.128, 2.48],
                        yaw_rad: -0.78,
                        move_speed_mps: 0.0,
                        posture: ActorPosture::ConverseNatural,
                        held_prop: ActorHeldProp::None,
                        affordance: ActorAffordance::SeatedAtBistroTable,
                        anim_phase_s: 1.15,
                    });
                }

                // 4. Boulevard Commuter (`Marcus`): smooth C1-continuous walk along Parisian
                //    sidewalk nav-corridor (`z = 2.92`) with eased starts/stops & turnaround pivots!
                let (pos, yaw, speed, walking, _at_a) = patrol_segment_smooth(
                    [6.40, 0.128, 2.92],
                    [-2.40, 0.128, 2.92],
                    t + 2.6,
                    1.14,
                    1.6,
                    1.8,
                    None,
                    None,
                );
                out.push(SimulatedSiteActor {
                    actor_id: "paris_boulevard_commuter",
                    display_name: "Marcus Vance",
                    vocation: "TransitEngineer",
                    archetype: ActorArchetype::MarcusEngineer,
                    dna: site_actor_dna(
                        "paris_boulevard_commuter",
                        "TransitEngineer",
                        ActorArchetype::MarcusEngineer,
                    ),
                    local_pos: pos,
                    yaw_rad: yaw,
                    move_speed_mps: speed,
                    posture: if walking {
                        ActorPosture::StrutBrisk
                    } else {
                        ActorPosture::LookAround
                    },
                    held_prop: ActorHeldProp::Briefcase,
                    affordance: ActorAffordance::WalkingSidewalkCorridor,
                    anim_phase_s: 0.10,
                });
            }
            out
        }

        SiteCastSite::NuclearTwin => {
            let (m_pos, m_yaw, m_spd, m_walk, _m_at_valve) = patrol_segment_smooth(
                [-3.15, 0.015, 5.45],
                [-1.10, 0.015, 5.45],
                t,
                0.96,
                4.5,
                2.5,
                Some(PI),
                Some(0.25),
            );
            let (j_pos, j_yaw, j_spd, j_walk, _) = patrol_segment_smooth(
                [1.40, 0.015, 4.75],
                [5.80, 0.015, 4.75],
                t + 3.2,
                1.06,
                2.4,
                2.8,
                Some(-0.45),
                Some(-0.45),
            );
            vec![
                SimulatedSiteActor {
                    actor_id: "nuclear_lead_engineer",
                    display_name: "Marcus Vance",
                    vocation: "SeniorReactorOperator",
                    archetype: ActorArchetype::MarcusEngineer,
                    dna: site_actor_dna(
                        "nuclear_lead_engineer",
                        "SeniorReactorOperator",
                        ActorArchetype::MarcusEngineer,
                    ),
                    local_pos: m_pos,
                    yaw_rad: m_yaw,
                    move_speed_mps: m_spd,
                    posture: if m_walk {
                        ActorPosture::WalkNatural
                    } else {
                        ActorPosture::WorkTending
                    },
                    held_prop: ActorHeldProp::None,
                    affordance: ActorAffordance::InspectingSteamValves,
                    anim_phase_s: 0.30,
                },
                SimulatedSiteActor {
                    actor_id: "nuclear_shift_supervisor",
                    display_name: "Julien Delacroix",
                    vocation: "GridProtectionLead",
                    archetype: ActorArchetype::JulienParisian,
                    dna: site_actor_dna(
                        "nuclear_shift_supervisor",
                        "GridProtectionLead",
                        ActorArchetype::JulienParisian,
                    ),
                    local_pos: j_pos,
                    yaw_rad: j_yaw,
                    move_speed_mps: j_spd,
                    posture: if j_walk {
                        ActorPosture::CarryBag
                    } else {
                        ActorPosture::LookAround
                    },
                    held_prop: ActorHeldProp::Briefcase,
                    affordance: ActorAffordance::PatrollingTurbineApron,
                    anim_phase_s: 0.85,
                },
            ]
        }

        SiteCastSite::AlpinePilgrim => {
            // Driven by real `AlpinePilgrimageReport` (`SpO2` & AMS) + live `physics_kinetics`
            // `sample_switchback_kcc_pose` continuous non-teleporting switchback climbers!
            let hypoxic_slowdown = if inputs.alpine_spo2_pct < 87.5 {
                0.65
            } else {
                1.0
            };
            let (p1, yaw1, spd1, post1, up1) = evaluate_switchback_climber(
                0.56,
                0.90,
                t + 2.0,
                14.5 / hypoxic_slowdown,
                13.0 / hypoxic_slowdown,
                2.6,
            );
            let hypoxic_pause =
                !up1 && post1 == ActorPosture::IdleRelaxed && inputs.alpine_spo2_pct < 90.0;
            let lead_posture = if hypoxic_pause {
                ActorPosture::RestStretch
            } else {
                post1
            };

            let (p2, yaw2, spd2, post2, _up2) = evaluate_switchback_climber(
                0.22,
                0.49,
                t + 1.2,
                12.5 / hypoxic_slowdown,
                11.5 / hypoxic_slowdown,
                2.4,
            );

            vec![
                SimulatedSiteActor {
                    actor_id: "alpine_lead_mountaineer",
                    display_name: "Marcus Vance",
                    vocation: "AlpineGuide",
                    archetype: ActorArchetype::MarcusEngineer,
                    dna: site_actor_dna(
                        "alpine_lead_mountaineer",
                        "AlpineGuide",
                        ActorArchetype::MarcusEngineer,
                    ),
                    local_pos: p1,
                    yaw_rad: yaw1,
                    move_speed_mps: spd1,
                    posture: lead_posture,
                    held_prop: ActorHeldProp::from_posture(lead_posture),
                    affordance: if hypoxic_pause {
                        ActorAffordance::CatchingBreathHypoxia
                    } else {
                        ActorAffordance::AscendingSwitchbackTrail
                    },
                    anim_phase_s: 0.20,
                },
                SimulatedSiteActor {
                    actor_id: "alpine_second_pilgrim",
                    display_name: "Elena Laurent",
                    vocation: "AlpinePilgrim",
                    archetype: ActorArchetype::ElenaAlpine,
                    dna: site_actor_dna(
                        "alpine_second_pilgrim",
                        "AlpinePilgrim",
                        ActorArchetype::ElenaAlpine,
                    ),
                    local_pos: p2,
                    yaw_rad: yaw2,
                    move_speed_mps: spd2,
                    posture: post2,
                    held_prop: ActorHeldProp::from_posture(post2),
                    affordance: ActorAffordance::AscendingSwitchbackTrail,
                    anim_phase_s: 0.70,
                },
                SimulatedSiteActor {
                    actor_id: "alpine_sanctuary_keeper",
                    display_name: "Claire Moreau",
                    vocation: "RefugeSteward",
                    archetype: ActorArchetype::ClaireParisian,
                    dna: site_actor_dna(
                        "alpine_sanctuary_keeper",
                        "RefugeSteward",
                        ActorArchetype::ClaireParisian,
                    ),
                    local_pos: [0.55, 2.10, -4.18],
                    yaw_rad: -0.42,
                    move_speed_mps: 0.0,
                    posture: ActorPosture::WorkTending,
                    held_prop: ActorHeldProp::WoodenTastingSpoon,
                    affordance: ActorAffordance::TendingRefugeHearth,
                    anim_phase_s: 0.45,
                },
            ]
        }

        SiteCastSite::GlacialLake => {
            let (p_pos, p_yaw, p_spd, p_walk, _) = patrol_segment_smooth(
                [0.24, 0.475, 1.85],
                [0.18, 0.475, -0.65],
                t + 4.8,
                0.82,
                2.8,
                6.0,
                Some(3.05),
                Some(3.05),
            );
            vec![
                SimulatedSiteActor {
                    actor_id: "glacial_pier_pilgrim",
                    display_name: "Claire Moreau",
                    vocation: "LakePilgrim",
                    archetype: ActorArchetype::ClaireParisian,
                    dna: site_actor_dna(
                        "glacial_pier_pilgrim",
                        "LakePilgrim",
                        ActorArchetype::ClaireParisian,
                    ),
                    local_pos: p_pos,
                    yaw_rad: p_yaw,
                    move_speed_mps: p_spd,
                    posture: if p_walk {
                        ActorPosture::WalkNatural
                    } else {
                        ActorPosture::LookAround
                    },
                    held_prop: ActorHeldProp::None,
                    affordance: ActorAffordance::ContemplatingLakePier,
                    anim_phase_s: 0.30,
                },
                SimulatedSiteActor {
                    actor_id: "glacial_pavilion_guest",
                    display_name: "Elena Laurent",
                    vocation: "BotanicalTraveler",
                    archetype: ActorArchetype::ElenaAlpine,
                    dna: site_actor_dna(
                        "glacial_pavilion_guest",
                        "BotanicalTraveler",
                        ActorArchetype::ElenaAlpine,
                    ),
                    local_pos: [-4.92, 0.93, 4.58],
                    yaw_rad: -FRAC_PI_2,
                    move_speed_mps: 0.0,
                    posture: ActorPosture::SitReading,
                    held_prop: ActorHeldProp::OpenBook,
                    affordance: ActorAffordance::SeatedAtPavilionTeaTable,
                    anim_phase_s: 0.65,
                },
            ]
        }

        SiteCastSite::CharacterCast => {
            // Remediated `v42` living editorial Courtyard: Marcus retains his Cognac Leather
            // Briefcase continuously during BOTH strolling (`CarryBag`) and brief pauses (`IdleRelaxed`)!
            let (c_pos, c_yaw, c_spd, c_walk, _) = patrol_segment_smooth(
                [-2.68, 0.128, 0.58],
                [-1.68, 0.128, 0.14],
                t + 1.8,
                0.96,
                2.6,
                3.2,
                Some(0.30),
                Some(0.18),
            );
            let (m_pos, m_yaw, m_spd, m_walk, _) = patrol_segment_smooth(
                [1.64, 0.128, -0.04],
                [2.88, 0.128, 0.86],
                t + 1.85,
                0.88,
                1.7,
                1.7,
                Some(-0.28),
                Some(-0.22),
            );
            let cycle_phase = (t / 6.0).floor() as i32 % 2;
            vec![
                SimulatedSiteActor {
                    actor_id: "cast_claire",
                    display_name: "Claire Moreau",
                    vocation: "KonbiniProprietor",
                    archetype: ActorArchetype::ClaireParisian,
                    dna: site_actor_dna(
                        "cast_claire",
                        "KonbiniProprietor",
                        ActorArchetype::ClaireParisian,
                    ),
                    local_pos: c_pos,
                    yaw_rad: c_yaw,
                    move_speed_mps: c_spd,
                    posture: if c_walk {
                        ActorPosture::WalkNatural
                    } else if cycle_phase == 0 {
                        ActorPosture::WarmWave
                    } else {
                        ActorPosture::IdleRelaxed
                    },
                    held_prop: ActorHeldProp::None,
                    affordance: ActorAffordance::GalleryShowcaseLineup,
                    anim_phase_s: 0.25,
                },
                SimulatedSiteActor {
                    actor_id: "cast_julien",
                    display_name: "Julien Delacroix",
                    vocation: "UrbanArchitect",
                    archetype: ActorArchetype::JulienParisian,
                    dna: site_actor_dna(
                        "cast_julien",
                        "UrbanArchitect",
                        ActorArchetype::JulienParisian,
                    ),
                    local_pos: [-0.58, 0.128, -0.14],
                    yaw_rad: 0.24,
                    move_speed_mps: 0.0,
                    posture: if cycle_phase == 0 {
                        ActorPosture::ConverseNatural
                    } else {
                        ActorPosture::IdleRelaxed
                    },
                    held_prop: ActorHeldProp::None,
                    affordance: ActorAffordance::GalleryShowcaseLineup,
                    anim_phase_s: 0.45,
                },
                SimulatedSiteActor {
                    actor_id: "cast_elena",
                    display_name: "Elena Laurent",
                    vocation: "AlpinePilgrim",
                    archetype: ActorArchetype::ElenaAlpine,
                    dna: site_actor_dna("cast_elena", "AlpinePilgrim", ActorArchetype::ElenaAlpine),
                    local_pos: [0.62, 0.128, -0.10],
                    yaw_rad: -0.22,
                    move_speed_mps: 0.0,
                    posture: if cycle_phase == 0 {
                        ActorPosture::LookAround
                    } else {
                        ActorPosture::RestStretch
                    },
                    held_prop: ActorHeldProp::None,
                    affordance: ActorAffordance::GalleryShowcaseLineup,
                    anim_phase_s: 0.80,
                },
                SimulatedSiteActor {
                    actor_id: "cast_marcus",
                    display_name: "Marcus Vance",
                    vocation: "SeniorReactorOperator",
                    archetype: ActorArchetype::MarcusEngineer,
                    dna: site_actor_dna(
                        "cast_marcus",
                        "SeniorReactorOperator",
                        ActorArchetype::MarcusEngineer,
                    ),
                    local_pos: m_pos,
                    yaw_rad: m_yaw,
                    move_speed_mps: m_spd,
                    posture: if m_walk {
                        ActorPosture::CarryBag
                    } else {
                        ActorPosture::IdleRelaxed
                    },
                    // `v42` Standing-with-briefcase continuity: never vanishes during brief pauses!
                    held_prop: ActorHeldProp::Briefcase,
                    affordance: ActorAffordance::GalleryShowcaseLineup,
                    anim_phase_s: 0.40,
                },
            ]
        }

        SiteCastSite::BearKitchen => {
            // `v42` Live Gastronomy Brigade (`The Bear`) driven by `gastronomy::simulate_morning_purveyor_delivery`!
            let receiving = crate::gastronomy::simulate_morning_purveyor_delivery(42, 180, true);
            let service_tempo = if receiving.kitchen_ready_for_service {
                0.92
            } else {
                0.72
            };
            let (c_pos, c_yaw, c_spd, c_walk, _) = patrol_segment_smooth(
                [-1.65, 0.01, -2.28],
                [0.65, 0.01, -2.28],
                t + 0.8,
                service_tempo,
                4.2,
                3.6,
                Some(PI),
                Some(PI),
            );
            let (s_pos, s_yaw, s_spd, s_walk, _) = patrol_segment_smooth(
                [-1.75, 0.01, 0.96],
                [0.85, 0.01, 0.96],
                t + 3.4,
                0.86,
                4.4,
                3.2,
                Some(PI),
                Some(PI),
            );
            let (m_pos, m_yaw, m_spd, m_walk, _) = patrol_segment_smooth(
                [2.72, 0.01, -1.85],
                [2.72, 0.01, -0.15],
                t + 2.1,
                0.84,
                4.0,
                3.0,
                Some(FRAC_PI_2),
                Some(FRAC_PI_2),
            );
            vec![
                SimulatedSiteActor {
                    actor_id: "bear_chef_carmy",
                    display_name: "Carmy Berzatto",
                    vocation: "ExecutiveChef",
                    archetype: ActorArchetype::JulienParisian,
                    dna: site_actor_dna(
                        "bear_chef_carmy",
                        "ExecutiveChef",
                        ActorArchetype::JulienParisian,
                    ),
                    local_pos: c_pos,
                    yaw_rad: c_yaw,
                    move_speed_mps: c_spd,
                    posture: if c_walk {
                        ActorPosture::WalkNatural
                    } else {
                        ActorPosture::WorkTending
                    },
                    held_prop: ActorHeldProp::CastIronSkillet,
                    affordance: ActorAffordance::TendingHotLineRange,
                    anim_phase_s: 0.15,
                },
                SimulatedSiteActor {
                    actor_id: "bear_sous_sydney",
                    display_name: "Sydney Adamu",
                    vocation: "ChefDeCuisine",
                    archetype: ActorArchetype::ClaireParisian,
                    dna: site_actor_dna(
                        "bear_sous_sydney",
                        "ChefDeCuisine",
                        ActorArchetype::ClaireParisian,
                    ),
                    local_pos: s_pos,
                    yaw_rad: s_yaw,
                    move_speed_mps: s_spd,
                    posture: if s_walk {
                        ActorPosture::WalkNatural
                    } else {
                        ActorPosture::WorkTending
                    },
                    held_prop: ActorHeldProp::WoodenTastingSpoon,
                    affordance: ActorAffordance::PlatingExpoPass,
                    anim_phase_s: 0.55,
                },
                SimulatedSiteActor {
                    actor_id: "bear_patissier_marcus",
                    display_name: "Marcus Brooks",
                    vocation: "HeadPatissier",
                    archetype: ActorArchetype::MarcusEngineer,
                    dna: site_actor_dna(
                        "bear_patissier_marcus",
                        "HeadPatissier",
                        ActorArchetype::MarcusEngineer,
                    ),
                    local_pos: m_pos,
                    yaw_rad: m_yaw,
                    move_speed_mps: m_spd,
                    posture: if m_walk {
                        ActorPosture::CarryBag
                    } else {
                        ActorPosture::WorkTending
                    },
                    held_prop: if m_walk {
                        ActorHeldProp::WovenMarketTote
                    } else {
                        ActorHeldProp::WoodenTastingSpoon
                    },
                    affordance: ActorAffordance::PatisserieLamination,
                    anim_phase_s: 0.90,
                },
                SimulatedSiteActor {
                    actor_id: "bear_tasting_guest",
                    display_name: "Elena Laurent",
                    vocation: "CulinaryCritic",
                    archetype: ActorArchetype::ElenaAlpine,
                    dna: site_actor_dna(
                        "bear_tasting_guest",
                        "CulinaryCritic",
                        ActorArchetype::ElenaAlpine,
                    ),
                    local_pos: [-1.10, 0.01, 3.05],
                    yaw_rad: PI,
                    move_speed_mps: 0.0,
                    posture: ActorPosture::SitTable,
                    held_prop: ActorHeldProp::EspressoCup,
                    affordance: ActorAffordance::SeatedAtTastingCounter,
                    anim_phase_s: 0.35,
                },
            ]
        }

        SiteCastSite::LegendSanctuary => {
            // `v42` Biopic Culinary Odyssey (`Lin-Dodin`, `Eugenie`, `Marcus`) driven live by
            // `biopic_odyssey::simulate_culinary_master_biopic()` Spinoza Conatus vitality!
            let biopic = crate::biopic_odyssey::simulate_culinary_master_biopic();
            let conatus_tempo = (0.76 + biopic.final_conatus_01 * 0.20).clamp(0.75, 0.98);
            let (l_pos, l_yaw, l_spd, l_walk, _) = patrol_segment_smooth(
                [-1.15, 0.01, -1.96],
                [0.55, 0.01, -1.96],
                t + 0.6,
                conatus_tempo,
                4.8,
                4.2,
                Some(0.0),
                Some(0.0),
            );
            let (d_pos, d_yaw, d_spd, d_walk, _) = patrol_segment_smooth(
                [-2.45, 0.01, -2.65],
                [2.45, 0.01, -2.45],
                t + 2.2,
                0.90,
                2.6,
                2.6,
                Some(PI),
                Some(PI),
            );
            vec![
                SimulatedSiteActor {
                    actor_id: "biopic_lin_dodin",
                    display_name: "Lin-Dodin",
                    vocation: "MasterOfEighthHearth",
                    archetype: ActorArchetype::JulienParisian,
                    dna: site_actor_dna(
                        "biopic_lin_dodin",
                        "MasterOfEighthHearth",
                        ActorArchetype::JulienParisian,
                    ),
                    local_pos: l_pos,
                    yaw_rad: l_yaw,
                    move_speed_mps: l_spd,
                    posture: if l_walk {
                        ActorPosture::WalkNatural
                    } else {
                        ActorPosture::WorkTending
                    },
                    held_prop: ActorHeldProp::CastIronSkillet,
                    affordance: ActorAffordance::TendingEighthHearth,
                    anim_phase_s: 0.20,
                },
                SimulatedSiteActor {
                    actor_id: "biopic_eugenie_muse",
                    display_name: "Eugenie",
                    vocation: "CoMasterGastronome",
                    archetype: ActorArchetype::ClaireParisian,
                    dna: site_actor_dna(
                        "biopic_eugenie_muse",
                        "CoMasterGastronome",
                        ActorArchetype::ClaireParisian,
                    ),
                    local_pos: [2.85, 0.01, 1.15],
                    yaw_rad: 0.0,
                    move_speed_mps: 0.0,
                    posture: ActorPosture::SitTable,
                    held_prop: ActorHeldProp::EspressoCup,
                    affordance: ActorAffordance::SeatedAtTastingCounter,
                    anim_phase_s: 0.60,
                },
                SimulatedSiteActor {
                    actor_id: "biopic_disciple_marcus",
                    display_name: "Marcus Disciple",
                    vocation: "SpiceVaultHeir",
                    archetype: ActorArchetype::MarcusEngineer,
                    dna: site_actor_dna(
                        "biopic_disciple_marcus",
                        "SpiceVaultHeir",
                        ActorArchetype::MarcusEngineer,
                    ),
                    local_pos: d_pos,
                    yaw_rad: d_yaw,
                    move_speed_mps: d_spd,
                    posture: if d_walk {
                        ActorPosture::CarryBag
                    } else {
                        ActorPosture::LookAround
                    },
                    held_prop: ActorHeldProp::WovenMarketTote,
                    affordance: ActorAffordance::ForagingViceroyVault,
                    anim_phase_s: 0.45,
                },
            ]
        }

        SiteCastSite::PeakCastleHotel => {
            // `v42` Alpine Peak Castle Heritage Hotel Weekend Arrival & Ribbed-Vault Great Hall Feast!
            // Coordinates relative to `CitadelPlan::anchor` (`courtyard_dy = 2.0`, `hall_dy = 5.2`, `hall_z = -18.0`).
            let (arr_pos, arr_yaw, arr_spd, arr_walk, _) = patrol_segment_smooth(
                [1.95, 2.04, 46.8],
                [1.95, 2.04, 41.0],
                t + 1.5,
                0.94,
                2.2,
                2.4,
                Some(PI),
                Some(-0.45),
            );
            let (som_pos, som_yaw, som_spd, som_walk, _) = patrol_segment_smooth(
                [-4.20, 5.24, -17.95],
                [3.80, 5.24, -17.95],
                t + 2.8,
                0.92,
                2.4,
                2.6,
                Some(0.0),
                Some(PI),
            );
            let wave_phase = (t / 5.5).floor() as i32 % 2;
            vec![
                SimulatedSiteActor {
                    actor_id: "castle_holiday_guest",
                    display_name: "Marcus Vance",
                    vocation: "WeekendCastleGuest",
                    archetype: ActorArchetype::MarcusEngineer,
                    dna: site_actor_dna(
                        "castle_holiday_guest",
                        "WeekendCastleGuest",
                        ActorArchetype::MarcusEngineer,
                    ),
                    local_pos: arr_pos,
                    yaw_rad: arr_yaw,
                    move_speed_mps: arr_spd,
                    posture: if arr_walk {
                        ActorPosture::CarryBag
                    } else {
                        ActorPosture::IdleRelaxed
                    },
                    held_prop: ActorHeldProp::Briefcase,
                    affordance: ActorAffordance::CastleValetArrival,
                    anim_phase_s: 0.25,
                },
                SimulatedSiteActor {
                    actor_id: "castle_valet_greeter",
                    display_name: "Julien Delacroix",
                    vocation: "CastleValetHost",
                    archetype: ActorArchetype::JulienParisian,
                    dna: site_actor_dna(
                        "castle_valet_greeter",
                        "CastleValetHost",
                        ActorArchetype::JulienParisian,
                    ),
                    local_pos: [-2.45, 2.04, 42.4],
                    yaw_rad: 0.62,
                    move_speed_mps: 0.0,
                    posture: if wave_phase == 0 {
                        ActorPosture::WarmWave
                    } else {
                        ActorPosture::ConverseNatural
                    },
                    held_prop: ActorHeldProp::None,
                    affordance: ActorAffordance::CastleValetArrival,
                    anim_phase_s: 0.40,
                },
                SimulatedSiteActor {
                    actor_id: "castle_concierge",
                    display_name: "Claire Moreau",
                    vocation: "ChiefConcierge",
                    archetype: ActorArchetype::ClaireParisian,
                    dna: site_actor_dna(
                        "castle_concierge",
                        "ChiefConcierge",
                        ActorArchetype::ClaireParisian,
                    ),
                    local_pos: [-7.55, 5.24, -18.0],
                    yaw_rad: FRAC_PI_2,
                    move_speed_mps: 0.0,
                    posture: ActorPosture::WorkTending,
                    held_prop: ActorHeldProp::None,
                    affordance: ActorAffordance::CastleConciergeReception,
                    anim_phase_s: 0.15,
                },
                SimulatedSiteActor {
                    actor_id: "castle_banquet_guest_elena",
                    display_name: "Elena Laurent",
                    vocation: "HeritageFeastGuest",
                    archetype: ActorArchetype::ElenaAlpine,
                    dna: site_actor_dna(
                        "castle_banquet_guest_elena",
                        "HeritageFeastGuest",
                        ActorArchetype::ElenaAlpine,
                    ),
                    local_pos: [-1.60, 5.24, -18.98],
                    yaw_rad: PI,
                    move_speed_mps: 0.0,
                    posture: ActorPosture::SitTable,
                    held_prop: ActorHeldProp::EspressoCup,
                    affordance: ActorAffordance::CastleGreatHallBanquet,
                    anim_phase_s: 0.50,
                },
                SimulatedSiteActor {
                    actor_id: "castle_banquet_guest_julien",
                    display_name: "Julien Delacroix",
                    vocation: "FiresideReaderGuest",
                    archetype: ActorArchetype::JulienParisian,
                    dna: site_actor_dna(
                        "castle_banquet_guest_julien",
                        "FiresideReaderGuest",
                        ActorArchetype::JulienParisian,
                    ),
                    local_pos: [1.20, 5.24, -16.92],
                    yaw_rad: 0.0,
                    move_speed_mps: 0.0,
                    posture: ActorPosture::SitReading,
                    held_prop: ActorHeldProp::OpenBook,
                    affordance: ActorAffordance::CastleGreatHallBanquet,
                    anim_phase_s: 0.85,
                },
                SimulatedSiteActor {
                    actor_id: "castle_banquet_sommelier",
                    display_name: "Marcus Sommelier",
                    vocation: "BanquetSteward",
                    archetype: ActorArchetype::MarcusEngineer,
                    dna: site_actor_dna(
                        "castle_banquet_sommelier",
                        "BanquetSteward",
                        ActorArchetype::MarcusEngineer,
                    ),
                    local_pos: som_pos,
                    yaw_rad: som_yaw,
                    move_speed_mps: som_spd,
                    posture: if som_walk {
                        ActorPosture::CarryBag
                    } else {
                        ActorPosture::ConverseNatural
                    },
                    held_prop: ActorHeldProp::WovenMarketTote,
                    affordance: ActorAffordance::CastleGreatHallBanquet,
                    anim_phase_s: 0.35,
                },
            ]
        }

        SiteCastSite::BurgerFrontier => {
            // `v43` Craft Smashburger Grill & 36-Bottle Cellar Bistro (`--visit burger-frontier`)
            let (g_pos, g_yaw, g_spd, g_walk, _) = patrol_segment_smooth(
                [-3.35, 0.01, -3.12],
                [-1.55, 0.01, -3.12],
                t + 0.9,
                0.86,
                4.2,
                3.6,
                Some(PI),
                Some(PI),
            );
            let (s_pos, s_yaw, s_spd, s_walk, _) = patrol_segment_smooth(
                [1.45, 0.01, -3.10],
                [3.95, 0.01, -3.10],
                t + 2.4,
                0.88,
                3.6,
                3.2,
                Some(PI),
                Some(0.0),
            );
            vec![
                SimulatedSiteActor {
                    actor_id: "burger_grill_master",
                    display_name: "Marcus Vance",
                    vocation: "CraftGrillMaster",
                    archetype: ActorArchetype::MarcusEngineer,
                    dna: site_actor_dna(
                        "burger_grill_master",
                        "CraftGrillMaster",
                        ActorArchetype::MarcusEngineer,
                    ),
                    local_pos: g_pos,
                    yaw_rad: g_yaw,
                    move_speed_mps: g_spd,
                    posture: if g_walk {
                        ActorPosture::WalkNatural
                    } else {
                        ActorPosture::WorkTending
                    },
                    held_prop: ActorHeldProp::CastIronSkillet,
                    affordance: ActorAffordance::SearingCraftBurgers,
                    anim_phase_s: 0.15,
                },
                SimulatedSiteActor {
                    actor_id: "burger_cellar_sommelier",
                    display_name: "Julien Delacroix",
                    vocation: "CellarSommelier",
                    archetype: ActorArchetype::JulienParisian,
                    dna: site_actor_dna(
                        "burger_cellar_sommelier",
                        "CellarSommelier",
                        ActorArchetype::JulienParisian,
                    ),
                    local_pos: s_pos,
                    yaw_rad: s_yaw,
                    move_speed_mps: s_spd,
                    posture: if s_walk {
                        ActorPosture::CarryBag
                    } else {
                        ActorPosture::WorkTending
                    },
                    held_prop: ActorHeldProp::WovenMarketTote,
                    affordance: ActorAffordance::CuratingWineCellar,
                    anim_phase_s: 0.50,
                },
                SimulatedSiteActor {
                    actor_id: "burger_bistro_diner",
                    display_name: "Elena Laurent",
                    vocation: "GastronomePatron",
                    archetype: ActorArchetype::ElenaAlpine,
                    dna: site_actor_dna(
                        "burger_bistro_diner",
                        "GastronomePatron",
                        ActorArchetype::ElenaAlpine,
                    ),
                    local_pos: [-1.95, 0.01, 1.98],
                    yaw_rad: PI,
                    move_speed_mps: 0.0,
                    posture: ActorPosture::SitTable,
                    held_prop: ActorHeldProp::EspressoCup,
                    affordance: ActorAffordance::SeatedAtTastingCounter,
                    anim_phase_s: 0.35,
                },
            ]
        }

        SiteCastSite::ViceroyVault => {
            // `v43` Biopic Act VI — High-Security Viceroy Imperial Spice Vault Heist & Chiaroscuro Banquet
            // Lin-Dodin glides across the open central vault doorway (`x = -0.35..+1.45`) with his Glowing Brass Lantern,
            // while Marcus scouts cleanly outside the `z = -2.35` gilded brass bars (`z = -0.65..-1.45`).
            let (l_pos, l_yaw, l_spd, l_walk, _) = patrol_segment_smooth(
                [-0.35, 0.01, -0.95],
                [1.45, 0.01, -0.95],
                t + 1.2,
                0.84,
                3.4,
                3.2,
                Some(PI),
                Some(PI),
            );
            let (m_pos, m_yaw, m_spd, m_walk, _) = patrol_segment_smooth(
                [-3.20, 0.01, -0.65],
                [-2.05, 0.01, -1.45],
                t + 2.6,
                0.82,
                3.0,
                3.2,
                Some(0.35),
                Some(PI),
            );
            vec![
                SimulatedSiteActor {
                    actor_id: "vault_heist_lin_dodin",
                    display_name: "Lin-Dodin",
                    vocation: "VaultInfiltrator",
                    archetype: ActorArchetype::JulienParisian,
                    dna: site_actor_dna(
                        "vault_heist_lin_dodin",
                        "VaultInfiltrator",
                        ActorArchetype::JulienParisian,
                    ),
                    local_pos: l_pos,
                    yaw_rad: l_yaw,
                    move_speed_mps: l_spd,
                    posture: if l_walk {
                        ActorPosture::CarryBag
                    } else {
                        ActorPosture::LookAround
                    },
                    held_prop: ActorHeldProp::BrassLantern,
                    affordance: ActorAffordance::InfiltratingViceroyVault,
                    anim_phase_s: 0.25,
                },
                SimulatedSiteActor {
                    actor_id: "vault_heist_marcus",
                    display_name: "Marcus Disciple",
                    vocation: "SpiceVaultAccomplice",
                    archetype: ActorArchetype::MarcusEngineer,
                    dna: site_actor_dna(
                        "vault_heist_marcus",
                        "SpiceVaultAccomplice",
                        ActorArchetype::MarcusEngineer,
                    ),
                    local_pos: m_pos,
                    yaw_rad: m_yaw,
                    move_speed_mps: m_spd,
                    posture: if m_walk {
                        ActorPosture::CarryBag
                    } else {
                        ActorPosture::WorkTending
                    },
                    held_prop: ActorHeldProp::WovenMarketTote,
                    affordance: ActorAffordance::InfiltratingViceroyVault,
                    anim_phase_s: 0.65,
                },
                SimulatedSiteActor {
                    actor_id: "vault_banquet_guest",
                    display_name: "Claire Moreau",
                    vocation: "ImperialBanquetGuest",
                    archetype: ActorArchetype::ClaireParisian,
                    dna: site_actor_dna(
                        "vault_banquet_guest",
                        "ImperialBanquetGuest",
                        ActorArchetype::ClaireParisian,
                    ),
                    local_pos: [0.75, 0.01, 2.35],
                    yaw_rad: PI,
                    move_speed_mps: 0.0,
                    posture: ActorPosture::SitTable,
                    held_prop: ActorHeldProp::EspressoCup,
                    affordance: ActorAffordance::SeatedAtTastingCounter,
                    anim_phase_s: 0.45,
                },
            ]
        }

        SiteCastSite::GlacierCellar => {
            // `v44` Biopic Act III — Sub-Zero Glacier Ice-Cellar Curing Vault (`--visit glacier-cellar`)
            let (m_pos, m_yaw, m_spd, m_walk, _) = patrol_segment_smooth(
                [-1.15, 0.01, 0.72],
                [0.45, 0.01, 0.72],
                t + 0.8,
                0.82,
                3.8,
                3.4,
                Some(PI),
                Some(PI),
            );
            let (c_pos, c_yaw, c_spd, c_walk, _) = patrol_segment_smooth(
                [-3.55, 0.01, -1.65],
                [-3.55, 0.01, 1.35],
                t + 2.2,
                0.84,
                3.2,
                3.0,
                Some(-FRAC_PI_2),
                Some(-FRAC_PI_2),
            );
            vec![
                SimulatedSiteActor {
                    actor_id: "glacier_master_cleaver",
                    display_name: "Lin-Dodin",
                    vocation: "GlacierButcheryMaster",
                    archetype: ActorArchetype::JulienParisian,
                    dna: site_actor_dna(
                        "glacier_master_cleaver",
                        "GlacierButcheryMaster",
                        ActorArchetype::JulienParisian,
                    ),
                    local_pos: m_pos,
                    yaw_rad: m_yaw,
                    move_speed_mps: m_spd,
                    posture: if m_walk {
                        ActorPosture::WalkNatural
                    } else {
                        ActorPosture::WorkTending
                    },
                    held_prop: ActorHeldProp::GlacierCleaver,
                    affordance: ActorAffordance::HarvestingGlacierIce,
                    anim_phase_s: 0.20,
                },
                SimulatedSiteActor {
                    actor_id: "glacier_brine_curer",
                    display_name: "Marcus Curer",
                    vocation: "AlpineCharcuterieSteward",
                    archetype: ActorArchetype::MarcusEngineer,
                    dna: site_actor_dna(
                        "glacier_brine_curer",
                        "AlpineCharcuterieSteward",
                        ActorArchetype::MarcusEngineer,
                    ),
                    local_pos: c_pos,
                    yaw_rad: c_yaw,
                    move_speed_mps: c_spd,
                    posture: if c_walk {
                        ActorPosture::CarryBag
                    } else {
                        ActorPosture::WorkTending
                    },
                    held_prop: ActorHeldProp::WovenMarketTote,
                    affordance: ActorAffordance::HarvestingGlacierIce,
                    anim_phase_s: 0.60,
                },
                SimulatedSiteActor {
                    actor_id: "glacier_lantern_guest",
                    display_name: "Elena Laurent",
                    vocation: "AlpineTastingPatron",
                    archetype: ActorArchetype::ElenaAlpine,
                    dna: site_actor_dna(
                        "glacier_lantern_guest",
                        "AlpineTastingPatron",
                        ActorArchetype::ElenaAlpine,
                    ),
                    local_pos: [2.35, 0.01, 2.75],
                    yaw_rad: PI,
                    move_speed_mps: 0.0,
                    posture: ActorPosture::SitTable,
                    held_prop: ActorHeldProp::EspressoCup,
                    affordance: ActorAffordance::SeatedAtTastingCounter,
                    anim_phase_s: 0.40,
                },
            ]
        }

        SiteCastSite::BasaltHearth => {
            // `v44` Biopic Act V — Caldera Geothermal Broth Vent & Saffron Salt-Pans (`--visit basalt-hearth`)
            let (b_pos, b_yaw, b_spd, b_walk, _) = patrol_segment_smooth(
                [1.45, 0.01, -1.25],
                [1.45, 0.01, 0.55],
                t + 1.0,
                0.84,
                3.6,
                3.4,
                Some(-FRAC_PI_2),
                Some(-FRAC_PI_2),
            );
            let (s_pos, s_yaw, s_spd, s_walk, _) = patrol_segment_smooth(
                [-2.25, 0.01, -2.55],
                [-2.25, 0.01, 0.35],
                t + 2.5,
                0.82,
                3.4,
                3.2,
                Some(-FRAC_PI_2),
                Some(-FRAC_PI_2),
            );
            vec![
                SimulatedSiteActor {
                    actor_id: "basalt_broth_master",
                    display_name: "Lin-Dodin",
                    vocation: "GeothermalBrothMaster",
                    archetype: ActorArchetype::JulienParisian,
                    dna: site_actor_dna(
                        "basalt_broth_master",
                        "GeothermalBrothMaster",
                        ActorArchetype::JulienParisian,
                    ),
                    local_pos: b_pos,
                    yaw_rad: b_yaw,
                    move_speed_mps: b_spd,
                    posture: if b_walk {
                        ActorPosture::WalkNatural
                    } else {
                        ActorPosture::WorkTending
                    },
                    held_prop: ActorHeldProp::CastIronSkillet,
                    affordance: ActorAffordance::TendingGeothermalBroth,
                    anim_phase_s: 0.25,
                },
                SimulatedSiteActor {
                    actor_id: "basalt_saffron_harvester",
                    display_name: "Marcus Harvester",
                    vocation: "SaltTerraceAlchemist",
                    archetype: ActorArchetype::MarcusEngineer,
                    dna: site_actor_dna(
                        "basalt_saffron_harvester",
                        "SaltTerraceAlchemist",
                        ActorArchetype::MarcusEngineer,
                    ),
                    local_pos: s_pos,
                    yaw_rad: s_yaw,
                    move_speed_mps: s_spd,
                    posture: if s_walk {
                        ActorPosture::WalkNatural
                    } else {
                        ActorPosture::WorkTending
                    },
                    held_prop: ActorHeldProp::WoodenTastingSpoon,
                    affordance: ActorAffordance::TendingGeothermalBroth,
                    anim_phase_s: 0.55,
                },
                SimulatedSiteActor {
                    actor_id: "basalt_tasting_guest",
                    display_name: "Claire Moreau",
                    vocation: "CalderaBrothCritic",
                    archetype: ActorArchetype::ClaireParisian,
                    dna: site_actor_dna(
                        "basalt_tasting_guest",
                        "CalderaBrothCritic",
                        ActorArchetype::ClaireParisian,
                    ),
                    local_pos: [2.70, 0.01, 2.65],
                    yaw_rad: PI,
                    move_speed_mps: 0.0,
                    posture: ActorPosture::SitTable,
                    held_prop: ActorHeldProp::EspressoCup,
                    affordance: ActorAffordance::SeatedAtTastingCounter,
                    anim_phase_s: 0.35,
                },
            ]
        }

        SiteCastSite::AtelierEmporium => {
            // `v44` Guild Atelier (Balzac Press + Cremona Luthier) & 67M-SKU Emporium (`--visit atelier-press`)
            let (v_pos, v_yaw, v_spd, v_walk, _) = patrol_segment_smooth(
                [-3.15, 0.01, -0.35],
                [-3.15, 0.01, 1.55],
                t + 0.7,
                0.80,
                4.2,
                3.8,
                Some(-FRAC_PI_2),
                Some(-FRAC_PI_2),
            );
            let (e_pos, e_yaw, e_spd, e_walk, _) = patrol_segment_smooth(
                [-2.05, 0.01, -2.75],
                [2.35, 0.01, -2.75],
                t + 2.0,
                0.88,
                3.2,
                3.0,
                Some(PI),
                Some(PI),
            );
            vec![
                SimulatedSiteActor {
                    actor_id: "atelier_cremona_luthier",
                    display_name: "Julien Cremona",
                    vocation: "MasterViolinLuthier",
                    archetype: ActorArchetype::JulienParisian,
                    dna: site_actor_dna(
                        "atelier_cremona_luthier",
                        "MasterViolinLuthier",
                        ActorArchetype::JulienParisian,
                    ),
                    local_pos: v_pos,
                    yaw_rad: v_yaw,
                    move_speed_mps: v_spd,
                    posture: if v_walk {
                        ActorPosture::WalkNatural
                    } else {
                        ActorPosture::WorkTending
                    },
                    held_prop: ActorHeldProp::LuthierViolin,
                    affordance: ActorAffordance::CraftingLuthierViolin,
                    anim_phase_s: 0.15,
                },
                SimulatedSiteActor {
                    actor_id: "atelier_sku_curator",
                    display_name: "Marcus Curator",
                    vocation: "EmporiumCellarCurator",
                    archetype: ActorArchetype::MarcusEngineer,
                    dna: site_actor_dna(
                        "atelier_sku_curator",
                        "EmporiumCellarCurator",
                        ActorArchetype::MarcusEngineer,
                    ),
                    local_pos: e_pos,
                    yaw_rad: e_yaw,
                    move_speed_mps: e_spd,
                    posture: if e_walk {
                        ActorPosture::CarryBag
                    } else {
                        ActorPosture::WorkTending
                    },
                    held_prop: ActorHeldProp::WovenMarketTote,
                    affordance: ActorAffordance::CuratingMillionSkuWall,
                    anim_phase_s: 0.65,
                },
                SimulatedSiteActor {
                    actor_id: "atelier_proust_reader",
                    display_name: "Claire Moreau",
                    vocation: "LiteraryTeaPatron",
                    archetype: ActorArchetype::ClaireParisian,
                    dna: site_actor_dna(
                        "atelier_proust_reader",
                        "LiteraryTeaPatron",
                        ActorArchetype::ClaireParisian,
                    ),
                    local_pos: [0.45, 0.01, 2.22],
                    yaw_rad: PI,
                    move_speed_mps: 0.0,
                    posture: ActorPosture::SitReading,
                    held_prop: ActorHeldProp::OpenBook,
                    affordance: ActorAffordance::SeatedAtPavilionTeaTable,
                    anim_phase_s: 0.50,
                },
            ]
        }
    }
}

// =============================================================================
// v50 TWO-ACTOR PHYSICAL PROP HANDOFF STATE MACHINE (ZERO-CLIP + CONSERVED CUSTODY)
// =============================================================================

/// Minimum required wrist-to-wrist surface clearance (`15 mm`) outside hand capsule radii.
pub const HANDOFF_MIN_WRIST_CLEARANCE_M: f32 = 0.015;
/// Minimum required torso-to-torso surface clearance (`150 mm`) outside combined body radii.
pub const HANDOFF_MIN_TORSO_CLEARANCE_M: f32 = 0.15;
const HANDOFF_TORSO_RADIUS_M: f32 = 0.24;
const HANDOFF_HAND_RADIUS_M: f32 = 0.04;
const HANDOFF_STANCE_DISTANCE_M: f32 = 0.88;
const HANDOFF_APPROACH_S: f32 = 0.55;
const HANDOFF_REACH_OUT_S: f32 = 0.45;
const HANDOFF_TRANSFER_S: f32 = 0.30;
const HANDOFF_RETRACT_S: f32 = 0.45;

/// Deterministic phases of a synchronized physical prop handoff between two actors.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
pub enum HandoffPhase {
    Approach,
    ReachOut,
    Transfer,
    Retract,
    Complete,
}

/// Authoritative single-owner custody marker enforcing exact item conservation.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
pub enum CustodyHolder {
    Giver,
    Receiver,
}

/// Synchronized two-actor physical prop handoff state machine with wrist IK targets,
/// zero-clip capsule clearance guarantees, and conservation-exact item custody transfer.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct TwoActorHandoffState {
    pub giver_id: u64,
    pub receiver_id: u64,
    pub prop: ActorHeldProp,
    pub quantity: u32,
    pub giver_units: u32,
    pub receiver_units: u32,
    pub custody: CustodyHolder,
    pub phase: HandoffPhase,
    pub phase_elapsed_s: f32,
    pub total_elapsed_s: f32,
    pub giver_start_root: [f32; 3],
    pub receiver_start_root: [f32; 3],
    pub giver_root: [f32; 3],
    pub receiver_root: [f32; 3],
    pub giver_yaw_rad: f32,
    pub receiver_yaw_rad: f32,
    pub giver_wrist_world: [f32; 3],
    pub receiver_wrist_world: [f32; 3],
    pub prop_world_pos: [f32; 3],
    pub wrist_clearance_m: f32,
    pub torso_clearance_m: f32,
    pub ik_reach_weight_giver: f32,
    pub ik_reach_weight_receiver: f32,
    pub transfer_committed: bool,
    external_stock_applied: bool,
}

impl TwoActorHandoffState {
    /// Start a new synchronized two-actor handoff from `giver_id` to `receiver_id`.
    /// At `t = 0`, `giver_units == quantity` and `receiver_units == 0`.
    pub fn new(
        giver_id: u64,
        receiver_id: u64,
        prop: ActorHeldProp,
        quantity: u32,
        giver_root: [f32; 3],
        receiver_root: [f32; 3],
    ) -> Self {
        let qty = quantity.max(1);
        let mut st = Self {
            giver_id,
            receiver_id,
            prop,
            quantity: qty,
            giver_units: qty,
            receiver_units: 0,
            custody: CustodyHolder::Giver,
            phase: HandoffPhase::Approach,
            phase_elapsed_s: 0.0,
            total_elapsed_s: 0.0,
            giver_start_root: giver_root,
            receiver_start_root: receiver_root,
            giver_root,
            receiver_root,
            giver_yaw_rad: 0.0,
            receiver_yaw_rad: PI,
            giver_wrist_world: giver_root,
            receiver_wrist_world: receiver_root,
            prop_world_pos: giver_root,
            wrist_clearance_m: 0.5,
            torso_clearance_m: 0.4,
            ik_reach_weight_giver: 0.0,
            ik_reach_weight_receiver: 0.0,
            transfer_committed: false,
            external_stock_applied: false,
        };
        st.recompute_kinematics();
        st
    }

    /// Advance the state machine by `dt_s` seconds (deterministic fixed/variable step).
    pub fn step(&mut self, dt_s: f32) -> HandoffPhase {
        let mut remaining = if dt_s.is_finite() && dt_s > 0.0 {
            dt_s
        } else {
            0.0
        };
        while remaining > 0.0 && self.phase != HandoffPhase::Complete {
            let phase_dur = match self.phase {
                HandoffPhase::Approach => HANDOFF_APPROACH_S,
                HandoffPhase::ReachOut => HANDOFF_REACH_OUT_S,
                HandoffPhase::Transfer => HANDOFF_TRANSFER_S,
                HandoffPhase::Retract => HANDOFF_RETRACT_S,
                HandoffPhase::Complete => 0.0,
            };
            let left = (phase_dur - self.phase_elapsed_s).max(0.0);
            if remaining < left {
                self.phase_elapsed_s += remaining;
                self.total_elapsed_s += remaining;
                remaining = 0.0;
                // Commit conservation-exact custody transfer at midpoint of Transfer dwell.
                if self.phase == HandoffPhase::Transfer
                    && !self.transfer_committed
                    && self.phase_elapsed_s >= HANDOFF_TRANSFER_S * 0.5
                {
                    self.commit_custody_transfer();
                }
            } else {
                self.total_elapsed_s += left;
                remaining -= left;
                if self.phase == HandoffPhase::Transfer && !self.transfer_committed {
                    self.commit_custody_transfer();
                }
                self.phase = match self.phase {
                    HandoffPhase::Approach => HandoffPhase::ReachOut,
                    HandoffPhase::ReachOut => HandoffPhase::Transfer,
                    HandoffPhase::Transfer => HandoffPhase::Retract,
                    HandoffPhase::Retract => HandoffPhase::Complete,
                    HandoffPhase::Complete => HandoffPhase::Complete,
                };
                self.phase_elapsed_s = 0.0;
            }
        }
        self.recompute_kinematics();
        self.phase
    }

    fn commit_custody_transfer(&mut self) {
        if !self.transfer_committed {
            let moved = self.giver_units;
            self.giver_units = 0;
            self.receiver_units = self.receiver_units.saturating_add(moved);
            self.custody = CustodyHolder::Receiver;
            self.transfer_committed = true;
        }
    }

    /// Idempotently mirror the committed custody transfer onto external authoritative inventory
    /// counts (`giver_stock`, `receiver_stock`). Returns `true` strictly once on commit.
    pub fn sync_external_inventory(
        &mut self,
        giver_stock: &mut u32,
        receiver_stock: &mut u32,
    ) -> bool {
        if !self.transfer_committed || self.external_stock_applied {
            return false;
        }
        if *giver_stock < self.quantity {
            return false;
        }
        *giver_stock -= self.quantity;
        *receiver_stock = receiver_stock.saturating_add(self.quantity);
        self.external_stock_applied = true;
        true
    }

    #[inline]
    pub const fn is_complete(&self) -> bool {
        matches!(self.phase, HandoffPhase::Complete)
    }

    /// Strictly verifies conservation of item count and single-holder custody invariant.
    #[inline]
    pub const fn conservation_holds(&self) -> bool {
        let sum_ok = self.giver_units.saturating_add(self.receiver_units) == self.quantity;
        let holder_ok = match self.custody {
            CustodyHolder::Giver => self.giver_units == self.quantity && self.receiver_units == 0,
            CustodyHolder::Receiver => {
                self.giver_units == 0 && self.receiver_units == self.quantity
            }
        };
        sum_ok && holder_ok
    }

    /// Verifies zero torso interpenetration and zero wrist/hand mesh clipping.
    #[inline]
    pub fn zero_clip_holds(&self) -> bool {
        self.torso_clearance_m >= HANDOFF_MIN_TORSO_CLEARANCE_M
            && self.wrist_clearance_m >= HANDOFF_MIN_WRIST_CLEARANCE_M
    }

    fn recompute_kinematics(&mut self) {
        let smooth = |u: f32| {
            let s = u.clamp(0.0, 1.0);
            s * s * (3.0 - 2.0 * s)
        };
        let dx0 = self.receiver_start_root[0] - self.giver_start_root[0];
        let dz0 = self.receiver_start_root[2] - self.giver_start_root[2];
        let dist0 = (dx0 * dx0 + dz0 * dz0).sqrt();
        let (dir_x, dir_z) = if dist0 > 1e-4 {
            (dx0 / dist0, dz0 / dist0)
        } else {
            (1.0, 0.0)
        };
        // Right-hand lateral vector perpendicular to giver->receiver axis.
        let right_x = -dir_z;
        let right_z = dir_x;

        let mid_x = 0.5 * (self.giver_start_root[0] + self.receiver_start_root[0]);
        let mid_y = 0.5 * (self.giver_start_root[1] + self.receiver_start_root[1]);
        let mid_z = 0.5 * (self.giver_start_root[2] + self.receiver_start_root[2]);

        let half_stance = HANDOFF_STANCE_DISTANCE_M * 0.5;
        let target_giver = [
            mid_x - dir_x * half_stance,
            self.giver_start_root[1],
            mid_z - dir_z * half_stance,
        ];
        let target_recv = [
            mid_x + dir_x * half_stance,
            self.receiver_start_root[1],
            mid_z + dir_z * half_stance,
        ];

        let approach_alpha = match self.phase {
            HandoffPhase::Approach => smooth(self.phase_elapsed_s / HANDOFF_APPROACH_S),
            _ => 1.0,
        };
        // Enforce safe minimum separation even if start roots were coincident.
        let cur_dist0 = dist0.max(HANDOFF_STANCE_DISTANCE_M);
        let safe_giver_start = if dist0 < HANDOFF_STANCE_DISTANCE_M {
            [
                mid_x - dir_x * (cur_dist0 * 0.5),
                self.giver_start_root[1],
                mid_z - dir_z * (cur_dist0 * 0.5),
            ]
        } else {
            self.giver_start_root
        };
        let safe_recv_start = if dist0 < HANDOFF_STANCE_DISTANCE_M {
            [
                mid_x + dir_x * (cur_dist0 * 0.5),
                self.receiver_start_root[1],
                mid_z + dir_z * (cur_dist0 * 0.5),
            ]
        } else {
            self.receiver_start_root
        };

        for k in 0..3 {
            self.giver_root[k] =
                safe_giver_start[k] + (target_giver[k] - safe_giver_start[k]) * approach_alpha;
            self.receiver_root[k] =
                safe_recv_start[k] + (target_recv[k] - safe_recv_start[k]) * approach_alpha;
        }
        self.giver_yaw_rad = dir_x.atan2(dir_z);
        self.receiver_yaw_rad = (-dir_x).atan2(-dir_z);

        let (w_g, w_r) = match self.phase {
            HandoffPhase::Approach => (0.0, 0.0),
            HandoffPhase::ReachOut => {
                let s = smooth(self.phase_elapsed_s / HANDOFF_REACH_OUT_S);
                (
                    s,
                    smooth((self.phase_elapsed_s / HANDOFF_REACH_OUT_S - 0.12) / 0.88),
                )
            }
            HandoffPhase::Transfer => (1.0, 1.0),
            HandoffPhase::Retract => {
                let s = 1.0 - smooth(self.phase_elapsed_s / HANDOFF_RETRACT_S);
                (s, s)
            }
            HandoffPhase::Complete => (0.0, 0.0),
        };
        self.ik_reach_weight_giver = w_g;
        self.ik_reach_weight_receiver = w_r;

        // Rest wrist positions (right hand at side/waist) vs synchronized transfer contact targets.
        let giver_rest_wrist = [
            self.giver_root[0] + dir_x * 0.14 + right_x * 0.20,
            self.giver_root[1] + 0.92,
            self.giver_root[2] + dir_z * 0.14 + right_z * 0.20,
        ];
        let recv_rest_wrist = [
            self.receiver_root[0] - dir_x * 0.14 - right_x * 0.20,
            self.receiver_root[1] + 0.92,
            self.receiver_root[2] - dir_z * 0.14 - right_z * 0.20,
        ];

        // Prop sits between palms with 0.06 m half-offset -> 0.12 m center-to-center >= 0.04 m clearance!
        let handoff_y = mid_y + 1.08;
        let prop_half_span = 0.06_f32;
        let giver_contact = [
            mid_x - dir_x * prop_half_span,
            handoff_y,
            mid_z - dir_z * prop_half_span,
        ];
        let recv_contact = [
            mid_x + dir_x * prop_half_span,
            handoff_y + 0.015,
            mid_z + dir_z * prop_half_span,
        ];

        for k in 0..3 {
            self.giver_wrist_world[k] =
                giver_rest_wrist[k] + (giver_contact[k] - giver_rest_wrist[k]) * w_g;
            self.receiver_wrist_world[k] =
                recv_rest_wrist[k] + (recv_contact[k] - recv_rest_wrist[k]) * w_r;
        }

        // Prop rigidly tracks authoritative holder wrist (or exact midpoint during Transfer dwell).
        self.prop_world_pos = match self.phase {
            HandoffPhase::Transfer => [mid_x, handoff_y + 0.008, mid_z],
            _ => match self.custody {
                CustodyHolder::Giver => self.giver_wrist_world,
                CustodyHolder::Receiver => self.receiver_wrist_world,
            },
        };

        let root_dx = self.receiver_root[0] - self.giver_root[0];
        let root_dz = self.receiver_root[2] - self.giver_root[2];
        let root_dist = (root_dx * root_dx + root_dz * root_dz).sqrt();
        self.torso_clearance_m = root_dist - (2.0 * HANDOFF_TORSO_RADIUS_M);

        let wdx = self.receiver_wrist_world[0] - self.giver_wrist_world[0];
        let wdy = self.receiver_wrist_world[1] - self.giver_wrist_world[1];
        let wdz = self.receiver_wrist_world[2] - self.giver_wrist_world[2];
        let wrist_dist = (wdx * wdx + wdy * wdy + wdz * wdz).sqrt();
        self.wrist_clearance_m = wrist_dist - (2.0 * HANDOFF_HAND_RADIUS_M);
    }
}

/// Fast O(1) deterministic plaza masonry-slab, terrace, step, and planter-apron sample (`v51` Option 1).
#[inline]
pub fn sample_plaza_or_terrace_surface(
    world: &crate::Sandbox,
    world_xz: [f32; 2],
) -> PlazaSurfaceSample {
    world.sample_plaza_or_terrace_surface(world_xz)
}

/// Fast O(1) deterministic top-of-slab `Y` (`m`) query for raised Civic Plaza masonry slabs,
/// steps, bistro/tavern terraces, and planter aprons (`0.0` on surrounding flat `y = 0` ground).
#[inline]
pub fn sample_plaza_or_terrace_surface_y(world: &crate::Sandbox, world_xz: [f32; 2]) -> f32 {
    world.sample_plaza_or_terrace_surface_y(world_xz)
}

/// Combine tile pavement height (`0.0` grass, `0.027` road, `0.065` pavement) and DEM `terrain_y`
/// with the O(1) elevated plaza/terrace slab oracle so citizens standing on raised masonry slabs
/// or brick planter aprons never sink `-15 cm` below the rendered stone deck.
///
/// Returns `(exact_shoe_sole_y, walkable)`.
#[inline]
pub fn resolve_grounded_citizen_surface_y(
    world: &crate::Sandbox,
    world_xz: [f32; 2],
    tile_pavement_y: f32,
    terrain_y: f32,
) -> (f32, bool) {
    let base_y = tile_pavement_y + terrain_y;
    let plaza = world.sample_plaza_or_terrace_surface(world_xz);
    if plaza.kind == PlazaSurfaceKind::FlatTerrain {
        (base_y, true)
    } else {
        (base_y.max(plaza.surface_y), plaza.walkable)
    }
}

#[derive(Clone, Copy, Debug)]
struct CachedBridgeDeck {
    start: [f64; 2],
    ux: f64,
    uz: f64,
    len: f64,
    half_width: f64,
    deck_y: f64,
    start_y: f64,
    end_y: f64,
}

/// Sample the exact cambered roadway/promenade deck or abutment approach ramp elevation (`m`)
/// of a [`worldgen::regional::MegaKind::CableStayedCrossing`] at world `(wx, wz)`, matching
/// `bevy_client::assembly_view::megaprojects::camber_deck_y` 1:1.
/// Returns `None` if `plan` is not a cable-stayed crossing or `(wx, wz)` falls outside the deck/ramps.
#[inline]
pub fn sample_cable_stayed_crossing_deck_y(
    plan: &worldgen::regional::MegaStructurePlan,
    wx: f64,
    wz: f64,
) -> Option<f32> {
    if plan.kind != worldgen::regional::MegaKind::CableStayedCrossing {
        return None;
    }
    let half_l = (f64::from(plan.length_m) * 0.5).max(1.0);
    let half_w = f64::from(plan.width_m) * 0.5;
    let road_w = (half_w - 2.05).max(1.0);
    let (sin_y, cos_y) = plan.yaw_rad.sin_cos();
    let dx = wx - f64::from(plan.anchor.x);
    let dz = wz - f64::from(plan.anchor.y);
    // Span axis `+local Z = (sin yaw, cos yaw)`, lateral `+local X = (cos yaw, -sin yaw)`.
    let along_s = dx * sin_y + dz * cos_y;
    let lateral = (dx * cos_y - dz * sin_y).abs();
    const ABUTMENT_RAMP_M: f64 = 7.5;
    if lateral > half_w + 0.50 || along_s.abs() > half_l + ABUTMENT_RAMP_M {
        return None;
    }
    if along_s.abs() <= half_l {
        let u = ((along_s / half_l) as f32).clamp(-1.0, 1.0);
        let arch = (1.0 - u * u).powf(0.78);
        let deck_y = plan.water_level_m + 0.55 + (plan.deck_clearance_m - 0.55) * arch;
        let top_offset = if lateral > road_w { 0.23 } else { 0.03 };
        Some(deck_y + top_offset)
    } else {
        let dist_past = (along_s.abs() - half_l).clamp(0.0, ABUTMENT_RAMP_M);
        let t = (1.0 - dist_past / ABUTMENT_RAMP_M) as f32;
        let deck_end = plan.water_level_m + 0.55 * t;
        let top_offset = if lateral > road_w { 0.23 * t } else { 0.03 * t };
        Some(deck_end + top_offset)
    }
}

#[derive(Clone, Copy, Debug)]
struct CachedRoadRibbonSeg {
    ax: f64,
    az: f64,
    vx: f64,
    vz: f64,
    inv_l2: f64,
    hw_carriageway_sq: f64,
    hw_sidewalk_sq: f64,
}

#[derive(Clone)]
struct CachedGroundSlot {
    coord: worldgen::ChunkCoord,
    surface: Option<std::sync::Arc<worldgen::regional::TerrainSurface>>,
    bridges: Vec<CachedBridgeDeck>,
    cable_crossings: Vec<worldgen::regional::MegaStructurePlan>,
    road_segs: Vec<CachedRoadRibbonSeg>,
    road_exclusions: Vec<worldgen::OrientedBox>,
    parcel_pads: Vec<worldgen::regional::ParcelPad>,
}

/// Direct-mapped 64-slot chunk DEM + bridge/cable-stayed/non-grid-road/parcel-pad + O(1) plaza-slab
/// grounding cache matching `bevy_client::rendered_walkable_surface_y` 1:1 while eliminating
/// per-agent `Mutex` locks and heap allocations when grounding `4,000` outdoor crowd instances per frame.
pub struct CrowdGroundingScratch {
    slots: [Option<CachedGroundSlot>; 64],
}

impl Default for CrowdGroundingScratch {
    fn default() -> Self {
        Self::new()
    }
}

impl CrowdGroundingScratch {
    /// Unified non-grid carriageway offset above `TerrainSurface` (`+0.02 m`).
    pub const NON_GRID_ROAD_SURFACE_OFFSET_M: f32 = NON_GRID_ROAD_SURFACE_OFFSET_M;
    /// Unified non-grid sidewalk/plaza offset above `TerrainSurface` (`+0.10 m`).
    pub const NON_GRID_SIDEWALK_SURFACE_OFFSET_M: f32 = NON_GRID_SIDEWALK_SURFACE_OFFSET_M;

    pub fn new() -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
        }
    }

    pub fn clear(&mut self) {
        for slot in &mut self.slots {
            *slot = None;
        }
    }

    /// Sample exact `CableStayedCrossing` cambered deck/promenade/ramp elevation (`m`).
    #[inline]
    pub fn sample_cable_stayed_crossing_deck_y(
        plan: &worldgen::regional::MegaStructurePlan,
        wx: f64,
        wz: f64,
    ) -> Option<f32> {
        sample_cable_stayed_crossing_deck_y(plan, wx, wz)
    }

    #[inline]
    fn surface_height_at(
        surface: &worldgen::regional::TerrainSurface,
        coord: worldgen::ChunkCoord,
        wx: f32,
        wz: f32,
    ) -> f32 {
        let base = coord.origin();
        let lx = wx - base.x as f32;
        let lz = wz - base.y as f32;
        let base_cm = surface.base_cm();
        if base_cm == 0 {
            surface.height(lx, lz)
        } else {
            ((f64::from(base_cm) + f64::from(surface.height(lx, lz)) * 100.0) * 0.01) as f32
        }
    }

    fn ensure_region_slot(
        &mut self,
        region: &worldgen::regional::RegionalWorld,
        coord: worldgen::ChunkCoord,
    ) -> usize {
        let slot_idx = (((coord.x as u32).wrapping_mul(73_856_093)
            ^ (coord.y as u32).wrapping_mul(19_349_663))
            & 63) as usize;
        if self.slots[slot_idx]
            .as_ref()
            .is_some_and(|s| s.coord == coord)
        {
            return slot_idx;
        }

        let surface = region.terrain_surface(coord);
        let mut bridges = Vec::new();
        let mut cable_crossings = Vec::new();
        let mut road_segs = Vec::new();
        let mut road_exclusions = Vec::new();
        let mut parcel_pads = Vec::new();

        if region.features().pcg_v2 {
            for crossing in region.bridge_crossings_in_chunk(coord) {
                let span = crossing.span;
                let ax = span.end[0] - span.start[0];
                let az = span.end[1] - span.start[1];
                let len = ax.hypot(az);
                if len < 0.25 {
                    continue;
                }
                let deck_y = f64::from(crossing.deck_cm) * 0.01;
                let start_pt = worldgen::Point::new(
                    span.start[0].round() as i32,
                    span.start[1].round() as i32,
                );
                let end_pt =
                    worldgen::Point::new(span.end[0].round() as i32, span.end[1].round() as i32);
                let start_y = (f64::from(region.height_cm(start_pt)) * 0.01).min(deck_y);
                let end_y = (f64::from(region.height_cm(end_pt)) * 0.01).min(deck_y);
                bridges.push(CachedBridgeDeck {
                    start: span.start,
                    ux: ax / len,
                    uz: az / len,
                    len,
                    half_width: span.half_width,
                    deck_y,
                    start_y,
                    end_y,
                });
            }

            if region.features().megaprojects {
                for mega in region.megaprojects_in_chunk(coord) {
                    if mega.kind == worldgen::regional::MegaKind::CableStayedCrossing {
                        cable_crossings.push(mega.clone());
                    }
                }
            }

            if region.features().non_grid_towns {
                let origin = coord.origin();
                let ox = f64::from(origin.x);
                let oz = f64::from(origin.y);
                let chunk_w = f64::from(worldgen::CHUNK_SIZE);
                let mut seen_edges: rustc_hash::FxHashSet<usize> = rustc_hash::FxHashSet::default();
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let nb = worldgen::ChunkCoord::new(coord.x + dx, coord.y + dy);
                        for edge in region.non_grid_road_edges_in_chunk(nb) {
                            if !seen_edges.insert(edge.id) {
                                continue;
                            }
                            let hw_carriageway = f64::from(edge.tier.half_width_m());
                            let walk_w = if edge.tier == worldgen::RoadTier::Alley {
                                0.0
                            } else {
                                worldgen::regional::road_tier_walk_width_m(edge.tier)
                            };
                            let hw_sidewalk = hw_carriageway + walk_w;
                            let margin = hw_sidewalk + 1.0;
                            let min_x = ox - margin;
                            let max_x = ox + chunk_w + margin;
                            let min_z = oz - margin;
                            let max_z = oz + chunk_w + margin;
                            let hw_carriageway_sq = hw_carriageway * hw_carriageway;
                            let hw_sidewalk_sq = hw_sidewalk * hw_sidewalk;
                            for seg in edge.points.windows(2) {
                                let sx0 = seg[0][0].min(seg[1][0]);
                                let sx1 = seg[0][0].max(seg[1][0]);
                                let sz0 = seg[0][1].min(seg[1][1]);
                                let sz1 = seg[0][1].max(seg[1][1]);
                                if sx1 < min_x || sx0 > max_x || sz1 < min_z || sz0 > max_z {
                                    continue;
                                }
                                let vx = seg[1][0] - seg[0][0];
                                let vz = seg[1][1] - seg[0][1];
                                let l2 = vx * vx + vz * vz;
                                if l2 < 1e-4 {
                                    continue;
                                }
                                road_segs.push(CachedRoadRibbonSeg {
                                    ax: seg[0][0],
                                    az: seg[0][1],
                                    vx,
                                    vz,
                                    inv_l2: 1.0 / l2,
                                    hw_carriageway_sq,
                                    hw_sidewalk_sq,
                                });
                            }
                        }
                    }
                }
                road_exclusions =
                    worldgen::regional::nav_topology::non_grid_road_exclusion_obbs_in_chunk(
                        region, coord, None,
                    );
            }

            parcel_pads = region.parcel_pads_in_chunk(coord);
        }

        self.slots[slot_idx] = Some(CachedGroundSlot {
            coord,
            surface,
            bridges,
            cable_crossings,
            road_segs,
            road_exclusions,
            parcel_pads,
        });
        slot_idx
    }

    /// Resolve exact `(surface_y, walkable)` at world `[wx, wz]` combining tile pavement
    /// (`0.065 m`), cached chunk DEM `TerrainSurface`, `BridgeCrossing` & `CableStayedCrossing`
    /// decks/ramps, `3x3` `NonGridRoadEdge` carriageways (`+0.02 m`) & sidewalks (`+0.10 m`),
    /// `ParcelPad` slabs, and O(1) raised plaza/terrace masonry slabs (1:1 parity with
    /// `bevy_client::rendered_walkable_surface_y`).
    #[inline]
    pub fn resolve_world_surface_y(
        &mut self,
        world: &crate::Sandbox,
        world_xz: [f32; 2],
    ) -> (f32, bool) {
        let wx = world_xz[0];
        let wz = world_xz[1];
        let pt = worldgen::Point::new(wx.round() as i32, wz.round() as i32);
        let tile_y = match world.tile(pt).terrain {
            worldgen::Terrain::Floor => 0.045,
            worldgen::Terrain::Pavement => 0.065,
            worldgen::Terrain::Road => 0.027,
            worldgen::Terrain::Bridge => 0.080,
            _ => 0.0,
        };

        let mut terrain_y = 0.0_f32;
        let mut best_y = tile_y;

        if let crate::WorldSource::Region(region) = world.worldgen() {
            let dx = (wx + 0.5).floor() as i32;
            let dz = (wz + 0.5).floor() as i32;
            let coord = worldgen::Point::new(dx, dz).chunk();
            let slot_idx = self.ensure_region_slot(region, coord);
            if let Some(slot) = self.slots[slot_idx].as_ref() {
                if let Some(ref surface) = slot.surface {
                    terrain_y = Self::surface_height_at(surface, coord, wx, wz);
                }
                best_y = terrain_y + tile_y;

                if region.features().pcg_v2 {
                    let wx64 = f64::from(wx);
                    let wz64 = f64::from(wz);

                    // 1. Analytic bridge decks & approach ramps.
                    let ramp = worldgen::regional::BridgeSpan::RAMP_LENGTH.max(1.5);
                    for b in &slot.bridges {
                        let rx = wx64 - b.start[0];
                        let rz = wz64 - b.start[1];
                        let along = rx * b.ux + rz * b.uz;
                        let lateral = (rx * b.uz - rz * b.ux).abs();
                        if lateral > b.half_width + 0.35 || !(-ramp..=b.len + ramp).contains(&along)
                        {
                            continue;
                        }
                        let surface_y = if (0.0..=b.len).contains(&along) {
                            b.deck_y
                        } else if along < 0.0 {
                            let t = ((along + ramp) / ramp).clamp(0.0, 1.0);
                            b.start_y + (b.deck_y - b.start_y) * t
                        } else {
                            let t = ((along - b.len) / ramp).clamp(0.0, 1.0);
                            b.deck_y + (b.end_y - b.deck_y) * t
                        };
                        best_y = best_y.max(surface_y as f32 + 0.04);
                    }

                    // 1b. MegaKind::CableStayedCrossing cambered decks, promenades & approach ramps.
                    for mega in &slot.cable_crossings {
                        if let Some(deck_y) =
                            Self::sample_cable_stayed_crossing_deck_y(mega, wx64, wz64)
                        {
                            best_y = best_y.max(deck_y);
                        }
                    }

                    // 2. Non-grid carriageways (`+0.02 m`) & sidewalks (`+0.10 m`) sampled directly
                    //    on the unified `TerrainSurface` datum (zero endpoint-chord cliffs).
                    if !slot.road_segs.is_empty()
                        && !worldgen::regional::nav_topology::point_in_non_grid_road_exclusion(
                            &slot.road_exclusions,
                            wx64,
                            wz64,
                            0.0,
                        )
                    {
                        let mut on_carriageway = false;
                        let mut on_sidewalk = false;
                        for seg in &slot.road_segs {
                            let t = (((wx64 - seg.ax) * seg.vx + (wz64 - seg.az) * seg.vz)
                                * seg.inv_l2)
                                .clamp(0.0, 1.0);
                            let px = seg.ax + seg.vx * t;
                            let pz = seg.az + seg.vz * t;
                            let d2 = (wx64 - px) * (wx64 - px) + (wz64 - pz) * (wz64 - pz);
                            if d2 <= seg.hw_carriageway_sq {
                                on_carriageway = true;
                                break;
                            }
                            if d2 <= seg.hw_sidewalk_sq {
                                on_sidewalk = true;
                            }
                        }
                        if on_carriageway {
                            best_y = best_y.max(terrain_y + Self::NON_GRID_ROAD_SURFACE_OFFSET_M);
                        } else if on_sidewalk {
                            best_y =
                                best_y.max(terrain_y + Self::NON_GRID_SIDEWALK_SURFACE_OFFSET_M);
                        }
                    }

                    // 3. Flat graded parcel pads.
                    for pad in &slot.parcel_pads {
                        if pad.contains_pad(pt) {
                            let pad_y = pad.pad_cm as f32 * 0.01;
                            if (0.02..=6.0).contains(&(pad_y - terrain_y)) {
                                best_y = best_y.max(pad_y);
                            }
                        }
                    }
                }
            }
        }

        let plaza = world.sample_plaza_or_terrace_surface(world_xz);
        if plaza.kind == PlazaSurfaceKind::FlatTerrain {
            (best_y, true)
        } else {
            (best_y.max(plaza.surface_y), plaza.walkable)
        }
    }

    #[inline]
    pub fn sample_cached_terrain_y(&mut self, world: &crate::Sandbox, wx: f32, wz: f32) -> f32 {
        let crate::WorldSource::Region(region) = world.worldgen() else {
            return 0.0;
        };
        let dx = (wx + 0.5).floor() as i32;
        let dz = (wz + 0.5).floor() as i32;
        let coord = worldgen::Point::new(dx, dz).chunk();
        let slot_idx = self.ensure_region_slot(region, coord);
        let Some(surface) = self.slots[slot_idx]
            .as_ref()
            .and_then(|slot| slot.surface.as_ref())
        else {
            return 0.0;
        };
        Self::surface_height_at(surface, coord, wx, wz)
    }
}

// ============================================================================
// v52 Priority 1 Bridge: Multi-Season Rural Crops & +3.20 m Barn Hayloft Query
// ============================================================================

/// Evaluate all `48` outer rural farmland crop plots across the `24` `v300` towns at the
/// [`crate::Sandbox`]'s current seasonal `day_of_year`.
pub fn evaluate_sandbox_seasonal_crops(
    world: &crate::Sandbox,
) -> Vec<worldgen::EvaluatedRuralCropPlot> {
    let day = world.world_clock().day_of_year;
    match world.worldgen() {
        crate::WorldSource::Region(region) => region.evaluate_outer_rural_crops_at_day(day),
        crate::WorldSource::Expedition(_) => Vec::new(),
    }
}

/// Query `level 0 <-> level 1` (`0.00 m <-> +3.20 m`) vertical ladder traversal inside a town's
/// `Q-011` `TimberBarn` directly from [`crate::Sandbox`].
pub fn query_sandbox_barn_vertical_traversal(
    world: &crate::Sandbox,
    settlement_id: u32,
    from_level: u8,
    from_world_xz: [f32; 2],
    to_level: u8,
    to_world_xz: [f32; 2],
) -> Option<worldgen::BarnVerticalTraversalPath> {
    match world.worldgen() {
        crate::WorldSource::Region(region) => region.query_barn_hayloft_vertical_traversal(
            settlement_id,
            from_level,
            from_world_xz,
            to_level,
            to_world_xz,
        ),
        crate::WorldSource::Expedition(_) => None,
    }
}

/// Resolve walkable `TimberBarn` floor `Y` (`m`) on `level` (`0` = ground floor, `1` = `+3.20 m`
/// upper hayloft mezzanine) for NPC agents and cutaway/first-person cameras.
pub fn resolve_sandbox_barn_floor_y(
    world: &crate::Sandbox,
    settlement_id: u32,
    level: u8,
    world_xz: [f32; 2],
) -> Option<f32> {
    match world.worldgen() {
        crate::WorldSource::Region(region) => region
            .outer_rural_interiors_for_settlement(settlement_id)
            .into_iter()
            .find(|b| b.archetype == worldgen::OuterRuralArchetype::TimberBarn)
            .and_then(|barn| barn.resolve_floor_y_at_level(level, world_xz)),
        crate::WorldSource::Expedition(_) => None,
    }
}

// ============================================================================
// v52 Priority 3a: 3–5 Actor Group Social Choreography & FACS Micro-Wrinkles
// ============================================================================

/// Minimum required surface-to-surface pairwise torso clearance (`0.45 m`) across a `3..=5` actor circle.
pub const GROUP_CIRCLE_MIN_TORSO_CLEARANCE_M: f32 = 0.45;
/// Anatomical torso capsule radius (`0.24 m`, matching [`HANDOFF_TORSO_RADIUS_M`]).
pub const GROUP_ACTOR_TORSO_RADIUS_M: f32 = HANDOFF_TORSO_RADIUS_M;

/// Contextual social formation geometry for `3..=5` actors (`v52` Priority `3a`).
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
pub enum GroupCircleKind {
    /// Closed `360°` council huddle on Civic Plaza masonry slabs (`3..=5` actors).
    PlazaCouncilHuddle,
    /// Open `210°` market stall conversational arc (`3..=5` actors, camera/counter facing).
    MarketTrioArc,
    /// Semi-closed `275°` cooperative guild charter circle (`3..=5` actors).
    CoOpGuildCircle,
}

impl GroupCircleKind {
    pub const ALL: [Self; 3] = [
        Self::PlazaCouncilHuddle,
        Self::MarketTrioArc,
        Self::CoOpGuildCircle,
    ];

    pub const fn arc_span_rad(self) -> f32 {
        match self {
            Self::PlazaCouncilHuddle => std::f32::consts::TAU,
            Self::MarketTrioArc => 210.0_f32.to_radians(),
            Self::CoOpGuildCircle => 275.0_f32.to_radians(),
        }
    }

    pub const fn is_closed_ring(self) -> bool {
        matches!(self, Self::PlazaCouncilHuddle)
    }
}

/// Input participant descriptor for [`GroupSocialCircle`].
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GroupActorInput {
    pub actor_id: u64,
    pub age_years: f32,
    pub utterance: String,
}

/// Per-actor posed choreography, VOR head/eye gaze, `24`-ch FACS, and `4`-zone micro-wrinkle state.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct GroupActorPoseState {
    pub slot_index: u8,
    pub actor_id: u64,
    pub world_pos: [f32; 3],
    pub body_yaw_rad: f32,
    pub head_yaw_offset_rad: f32,
    pub eye_yaw_offset_rad: f32,
    pub combined_gaze_yaw_rad: f32,
    pub gaze_target_actor_id: u64,
    /// Cosine alignment (`[-1.0, 1.0]`) of combined head+eye gaze vector onto target actor (`>= 0.98` for listeners).
    pub gaze_convergence_cos: f32,
    pub is_active_speaker: bool,
    pub speaking_weight_01: f32,
    pub facs_24: [f32; 24],
    /// `[forehead_brow, glabellar_frown, crows_feet_squint, nasolabial_smile]` in `[0.0, 1.0]`.
    pub micro_wrinkle_zones_4: [f32; 4],
}

/// Instantaneous evaluated frame of a `3..=5` actor [`GroupSocialCircle`].
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GroupSocialCircleFrame {
    pub kind: GroupCircleKind,
    pub active_speaker_slot: usize,
    pub active_speaker_id: u64,
    pub min_pairwise_torso_clearance_m: f32,
    pub min_listener_gaze_convergence_cos: f32,
    pub actors: Vec<GroupActorPoseState>,
}

/// Deterministic `3..=5` actor social ring/arc solver with `>= 0.45 m` pairwise torso clearance,
/// smooth active-speaker turn rotation, VOR listener head/eye gaze convergence, and FACS micro-wrinkles.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GroupSocialCircle {
    pub kind: GroupCircleKind,
    pub center_xyz: [f32; 3],
    pub facing_yaw_rad: f32,
    pub radius_m: f32,
    pub members: Vec<GroupActorInput>,
    slot_positions: Vec<[f32; 3]>,
    slot_inward_yaws: Vec<f32>,
    turn_durations_s: Vec<f32>,
    cycle_duration_s: f32,
    pub min_pairwise_torso_clearance_m: f32,
}

impl GroupSocialCircle {
    /// Construct a `3..=5` actor social circle or conversational arc at `center_xyz`.
    /// Returns `None` if `members.len()` is outside `3..=5`.
    pub fn new(
        kind: GroupCircleKind,
        center_xyz: [f32; 3],
        facing_yaw_rad: f32,
        members: Vec<GroupActorInput>,
    ) -> Option<Self> {
        let n = members.len();
        if !(3..=5).contains(&n) {
            return None;
        }

        let arc = kind.arc_span_rad();
        let min_step_angle = if kind.is_closed_ring() {
            arc / (n as f32)
        } else {
            arc / ((n - 1) as f32)
        };
        // Required chord >= 2 * torso_radius (0.48 m) + 0.45 m clearance + 0.25 m comfort margin = 1.18 m.
        let required_chord_m =
            2.0 * GROUP_ACTOR_TORSO_RADIUS_M + GROUP_CIRCLE_MIN_TORSO_CLEARANCE_M + 0.28;
        let half_sin = (0.5 * min_step_angle).sin().max(0.18);
        let radius_m = (required_chord_m / (2.0 * half_sin)).max(1.22);

        let mut slot_positions = Vec::with_capacity(n);
        let mut slot_inward_yaws = Vec::with_capacity(n);
        for i in 0..n {
            let theta = if kind.is_closed_ring() {
                facing_yaw_rad + (i as f32) * (arc / n as f32)
            } else {
                facing_yaw_rad - 0.5 * arc + (i as f32) * (arc / (n - 1) as f32)
            };
            let px = center_xyz[0] + radius_m * theta.cos();
            let pz = center_xyz[2] + radius_m * theta.sin();
            slot_positions.push([px, center_xyz[1], pz]);
            let inward = (center_xyz[2] - pz).atan2(center_xyz[0] - px);
            slot_inward_yaws.push(inward);
        }

        let mut min_clearance = f32::INFINITY;
        for i in 0..n {
            for j in (i + 1)..n {
                let dx = slot_positions[j][0] - slot_positions[i][0];
                let dz = slot_positions[j][2] - slot_positions[i][2];
                let dist = dx.hypot(dz);
                let clearance = dist - 2.0 * GROUP_ACTOR_TORSO_RADIUS_M;
                min_clearance = min_clearance.min(clearance);
            }
        }

        let turn_durations_s: Vec<f32> = members
            .iter()
            .map(|m| {
                crate::ai::social_acting::estimate_utterance_duration_s(&m.utterance)
                    .clamp(1.4, 5.0)
                    + 0.35
            })
            .collect();
        let cycle_duration_s = turn_durations_s.iter().sum::<f32>().max(1.0);

        Some(Self {
            kind,
            center_xyz,
            facing_yaw_rad,
            radius_m,
            members,
            slot_positions,
            slot_inward_yaws,
            turn_durations_s,
            cycle_duration_s,
            min_pairwise_torso_clearance_m: min_clearance,
        })
    }

    /// Evaluate deterministic speaker turn-taking, torso rotation, VOR listener head/eye gaze
    /// convergence onto the current speaker, `24`-channel FACS, and `4`-zone micro-wrinkle weights.
    pub fn evaluate_at_time(&self, elapsed_s: f32) -> GroupSocialCircleFrame {
        let t = if elapsed_s.is_finite() && elapsed_s >= 0.0 {
            elapsed_s % self.cycle_duration_s
        } else {
            0.0
        };
        let n = self.members.len();

        let mut acc = 0.0_f32;
        let mut active_slot = 0_usize;
        let mut turn_local_s = 0.0_f32;
        for (idx, &dur) in self.turn_durations_s.iter().enumerate() {
            if t < acc + dur || idx + 1 == n {
                active_slot = idx;
                turn_local_s = (t - acc).max(0.0);
                break;
            }
            acc += dur;
        }

        let speaker_pos = self.slot_positions[active_slot];
        let speaker_id = self.members[active_slot].actor_id;
        let turn_dur = self.turn_durations_s[active_slot].max(0.5);
        let u_turn = (turn_local_s / turn_dur).clamp(0.0, 1.0);
        // Smooth rise/fall speaking weight across the turn.
        let fade_in = (turn_local_s / 0.22).clamp(0.0, 1.0);
        let fade_out = ((turn_dur - turn_local_s) / 0.25).clamp(0.0, 1.0);
        let active_speak_w = {
            let s = fade_in.min(fade_out);
            s * s * (3.0 - 2.0 * s)
        };

        // Speaker sweeps gaze smoothly across listeners during their turn.
        let listener_idx = if n > 1 {
            let step = ((u_turn * ((n - 1) as f32)).floor() as usize).min(n - 2);
            if step >= active_slot { step + 1 } else { step }
        } else {
            0
        };
        let speaker_target_pos = self.slot_positions[listener_idx];
        let speaker_target_id = self.members[listener_idx].actor_id;

        let mut actors = Vec::with_capacity(n);
        let mut min_listener_cos = 1.0_f32;

        for i in 0..n {
            let my_pos = self.slot_positions[i];
            let base_yaw = self.slot_inward_yaws[i];
            let is_speaker = i == active_slot;
            let (tgt_pos, tgt_id) = if is_speaker {
                (speaker_target_pos, speaker_target_id)
            } else {
                (speaker_pos, speaker_id)
            };

            let desired_yaw = (tgt_pos[2] - my_pos[2]).atan2(tgt_pos[0] - my_pos[0]);
            let delta = wrap_angle_pi(desired_yaw - base_yaw);

            // Partition yaw delta across torso pivot + physiological neck yaw (`±0.62 rad`) + VOR eye lead (`±0.38 rad`).
            let body_assist = if is_speaker {
                (delta * 0.45 * active_speak_w).clamp(-0.40, 0.40)
            } else if delta.abs() > 0.72 {
                delta - delta.signum() * 0.72
            } else {
                delta * 0.22
            };
            let body_yaw = wrap_angle_pi(base_yaw + body_assist);
            let rem_after_body = wrap_angle_pi(desired_yaw - body_yaw);
            let head_offset = (rem_after_body * 0.72).clamp(-0.65, 0.65);
            let eye_offset = wrap_angle_pi(rem_after_body - head_offset).clamp(-0.42, 0.42);
            let combined_yaw = wrap_angle_pi(body_yaw + head_offset + eye_offset);
            let conv_cos = wrap_angle_pi(desired_yaw - combined_yaw).cos();
            if !is_speaker {
                min_listener_cos = min_listener_cos.min(conv_cos);
            }

            let mut facs = if is_speaker {
                let mut f = crate::ai::social_acting::evaluate_dialogue_lipsync_facs_24(
                    &self.members[i].utterance,
                    turn_local_s,
                );
                f[4] = f[4].max(0.24 * active_speak_w);
                f[5] = f[5].max(0.18 * active_speak_w);
                f[8] = f[8].max(0.28 * active_speak_w);
                f[9] = f[9].max(0.28 * active_speak_w);
                f
            } else {
                let mut f = [0.0_f32; 24];
                // Natural listener attentive expression: periodic asynchronous blink + warm engagement smile + squint.
                let phase = (elapsed_s.max(0.0) * 0.85 + i as f32 * 1.37) % 4.2;
                let blink = if phase < 0.14 {
                    (1.0 - (phase - 0.07).abs() / 0.07).clamp(0.0, 0.92)
                } else {
                    0.04
                };
                f[0] = blink;
                f[1] = blink;
                f[2] = 0.18;
                f[3] = 0.18;
                f[8] = 0.22;
                f[9] = 0.22;
                f
            };
            // Map horizontal VOR ocular offset into eyeLookIn / eyeLookOut (`16..18`).
            let eye_norm = (eye_offset / 0.42).clamp(-1.0, 1.0);
            if eye_norm >= 0.0 {
                facs[16] = eye_norm * 0.65;
            } else {
                facs[17] = (-eye_norm) * 0.65;
            }

            let wrinkles = crate::ai::social_acting::evaluate_facs_micro_wrinkle_zones_4(
                &facs,
                self.members[i].age_years,
            );

            actors.push(GroupActorPoseState {
                slot_index: i as u8,
                actor_id: self.members[i].actor_id,
                world_pos: my_pos,
                body_yaw_rad: body_yaw,
                head_yaw_offset_rad: head_offset,
                eye_yaw_offset_rad: eye_offset,
                combined_gaze_yaw_rad: combined_yaw,
                gaze_target_actor_id: tgt_id,
                gaze_convergence_cos: conv_cos,
                is_active_speaker: is_speaker,
                speaking_weight_01: if is_speaker { active_speak_w } else { 0.0 },
                facs_24: facs,
                micro_wrinkle_zones_4: wrinkles,
            });
        }

        GroupSocialCircleFrame {
            kind: self.kind,
            active_speaker_slot: active_slot,
            active_speaker_id: speaker_id,
            min_pairwise_torso_clearance_m: self.min_pairwise_torso_clearance_m,
            min_listener_gaze_convergence_cos: min_listener_cos,
            actors,
        }
    }
}

#[inline]
fn wrap_angle_pi(angle_rad: f32) -> f32 {
    (angle_rad + PI).rem_euclid(std::f32::consts::TAU) - PI
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_shock_transitions_konbini_clerk_from_pos_to_import_audit() {
        let normal = SiteSimInputs::from_live_state(15.0, 0.0, None, false, None);
        let shock = SiteSimInputs::from_live_state(15.0, 0.0, None, true, None);
        let a_norm = evaluate_site_cast(SiteCastSite::KonbiniInterior, normal);
        let a_shock = evaluate_site_cast(SiteCastSite::KonbiniInterior, shock);
        assert_eq!(a_norm[0].affordance, ActorAffordance::TendingPosCounter);
        assert_eq!(a_shock[0].affordance, ActorAffordance::AuditingImportShelf);
        assert!((a_norm[0].local_pos[1] - 0.15).abs() < 1e-4);
        assert!((a_shock[0].local_pos[1] - 0.15).abs() < 1e-4);
    }

    #[test]
    fn evening_paris_cafe_diners_are_action_grounded_seated_at_bistro_table() {
        let eve = SiteSimInputs::from_live_state(20.2, 1.0, None, false, None);
        let actors = evaluate_site_cast(SiteCastSite::RueDeSeine, eve);
        let seated: Vec<_> = actors
            .iter()
            .filter(|a| a.affordance == ActorAffordance::SeatedAtBistroTable)
            .collect();
        assert_eq!(seated.len(), 2);
        for d in seated {
            assert_eq!(d.posture, ActorPosture::SitTable);
            assert!((d.local_pos[1] - 0.128).abs() < 1e-4);
            // Both diners sit on exact west/east sides of marble bistro table (-5.60, 1.85)!
            let dist_to_table =
                ((d.local_pos[0] + 5.60).powi(2) + (d.local_pos[2] - 1.85).powi(2)).sqrt();
            assert!((0.45..=0.60).contains(&dist_to_table));
        }
    }

    #[test]
    fn paris_commuter_stays_inside_obstacle_free_sidewalk_corridor() {
        for step in 0..80 {
            let inp = SiteSimInputs::from_live_state(18.0, step as f32 * 0.5, None, false, None);
            let actors = evaluate_site_cast(SiteCastSite::RueDeSeine, inp);
            let commuter = actors
                .iter()
                .find(|a| a.actor_id == "paris_boulevard_commuter")
                .expect("paris_boulevard_commuter present");
            assert!((commuter.local_pos[2] - 2.92).abs() < 1e-4);
            assert!((-2.45..=6.45).contains(&commuter.local_pos[0]));
        }
    }

    #[test]
    fn alpine_climbers_stay_grounded_on_exact_switchback_riser_heights() {
        for step in 0..40 {
            let inp = SiteSimInputs::from_live_state(14.4, step as f32 * 0.75, None, false, None);
            let actors = evaluate_site_cast(SiteCastSite::AlpinePilgrim, inp);
            let lead = &actors[0];
            assert!((0.18..=2.12).contains(&lead.local_pos[1]));
            assert_eq!(actors[2].affordance, ActorAffordance::TendingRefugeHearth);
            assert!((actors[2].local_pos[1] - 2.10).abs() < 1e-4);
        }
    }

    #[test]
    fn living_world_resident_activity_and_archetype_mapping_covers_all_states() {
        assert_eq!(
            ActorPosture::from_resident_activity(Activity::Walking, false),
            ActorPosture::WalkNatural
        );
        assert_eq!(
            ActorPosture::from_resident_activity(Activity::Working, false),
            ActorPosture::WorkTending
        );
        // Never air-squats into SitTable without a chair!
        assert_eq!(
            ActorPosture::from_resident_activity(Activity::Eating, false),
            ActorPosture::ConverseNatural
        );
        assert_eq!(
            ActorPosture::from_resident_activity(Activity::Eating, true),
            ActorPosture::SitTable
        );
        assert_eq!(
            ActorPosture::from_resident_activity(Activity::Resting, true),
            ActorPosture::SitTable
        );
        let arch = ActorArchetype::for_living_resident(
            7,
            "Mill Machinist",
            worldgen::furnishing::InteriorUse::Metalworking,
        );
        assert!(matches!(
            arch,
            ActorArchetype::MarcusEngineer | ActorArchetype::JulienParisian
        ));
    }

    #[test]
    fn all_site_cast_trajectories_have_smooth_turns_and_zero_teleports() {
        let dt = 1.0 / 30.0_f32;
        for site in [
            SiteCastSite::RueDeSeine,
            SiteCastSite::NuclearTwin,
            SiteCastSite::AlpinePilgrim,
            SiteCastSite::GlacialLake,
            SiteCastSite::CharacterCast,
            SiteCastSite::BearKitchen,
            SiteCastSite::LegendSanctuary,
            SiteCastSite::PeakCastleHotel,
            SiteCastSite::BurgerFrontier,
            SiteCastSite::ViceroyVault,
            SiteCastSite::GlacierCellar,
            SiteCastSite::BasaltHearth,
            SiteCastSite::AtelierEmporium,
        ] {
            let mut prev = evaluate_site_cast(
                site,
                SiteSimInputs::from_live_state(20.2, 0.0, None, false, None),
            );
            for step in 1..1800 {
                let t = step as f32 * dt;
                let cur = evaluate_site_cast(
                    site,
                    SiteSimInputs::from_live_state(20.2, t, None, false, None),
                );
                for (a, b) in prev.iter().zip(cur.iter()) {
                    let dx = b.local_pos[0] - a.local_pos[0];
                    let dy = b.local_pos[1] - a.local_pos[1];
                    let dz = b.local_pos[2] - a.local_pos[2];
                    let speed = (dx * dx + dy * dy + dz * dz).sqrt() / dt;
                    assert!(
                        speed < 2.2,
                        "spatial teleport on {:?} {}: speed={speed:.2} m/s at t={t:.2}s",
                        site,
                        b.actor_id
                    );
                    let mut dyaw =
                        (b.yaw_rad - a.yaw_rad + PI).rem_euclid(std::f32::consts::TAU) - PI;
                    if (dyaw.abs() - PI).abs() < 1e-3 {
                        dyaw = PI;
                    }
                    let yaw_rate = dyaw.abs() / dt;
                    assert!(
                        yaw_rate < 8.5,
                        "instantaneous turn snap on {:?} {}: yaw_rate={yaw_rate:.2} rad/s at t={t:.2}s",
                        site,
                        b.actor_id
                    );
                }
                prev = cur;
            }
        }
    }

    #[test]
    fn v44_all_14_sites_cover_all_10_held_pbr_props_and_briefcase_pause() {
        use std::collections::HashSet;
        let mut seen_props = HashSet::new();
        let mut briefcase_pause_seen = false;
        for step in 0..40 {
            let inp = SiteSimInputs::from_live_state(20.2, step as f32 * 0.5, None, false, None);
            for site in [
                SiteCastSite::RueDeSeine,
                SiteCastSite::AlpinePilgrim,
                SiteCastSite::GlacialLake,
                SiteCastSite::CharacterCast,
                SiteCastSite::BearKitchen,
                SiteCastSite::LegendSanctuary,
                SiteCastSite::PeakCastleHotel,
                SiteCastSite::BurgerFrontier,
                SiteCastSite::ViceroyVault,
                SiteCastSite::GlacierCellar,
                SiteCastSite::BasaltHearth,
                SiteCastSite::AtelierEmporium,
            ] {
                for a in evaluate_site_cast(site, inp) {
                    if a.held_prop != ActorHeldProp::None {
                        seen_props.insert(a.held_prop);
                    }
                    if a.posture == ActorPosture::IdleRelaxed
                        && a.held_prop == ActorHeldProp::Briefcase
                    {
                        briefcase_pause_seen = true;
                    }
                }
            }
        }
        assert_eq!(
            seen_props.len(),
            10,
            "Expected all 10 action-grounded held PBR props across live sites, saw {seen_props:?}"
        );
        assert!(
            briefcase_pause_seen,
            "Marcus / castle holiday guest must retain Briefcase during brief IdleRelaxed pauses"
        );
    }

    #[test]
    fn v50_two_actor_handoff_preserves_zero_clip_and_conservation_exact_custody() {
        let mut handoff = TwoActorHandoffState::new(
            101,
            202,
            ActorHeldProp::WovenMarketTote,
            3,
            [0.0, 0.0, 0.0],
            [2.1, 0.0, 0.3],
        );
        let mut giver_stock = 5u32;
        let mut receiver_stock = 1u32;
        let initial_total = giver_stock + receiver_stock;

        let mut phases_seen = Vec::new();
        phases_seen.push(handoff.phase);
        assert!(handoff.conservation_holds());
        assert!(handoff.zero_clip_holds());
        assert_eq!(handoff.custody, CustodyHolder::Giver);

        let mut stock_commits = 0usize;
        for _ in 0..240 {
            let phase = handoff.step(1.0 / 60.0);
            if phases_seen.last().copied() != Some(phase) {
                phases_seen.push(phase);
            }
            assert!(
                handoff.conservation_holds(),
                "conservation violated in phase {phase:?}: g={} r={} qty={}",
                handoff.giver_units,
                handoff.receiver_units,
                handoff.quantity
            );
            assert!(
                handoff.zero_clip_holds(),
                "clipping detected in phase {phase:?}: torso={:.3}m wrist={:.3}m",
                handoff.torso_clearance_m,
                handoff.wrist_clearance_m
            );
            if handoff.sync_external_inventory(&mut giver_stock, &mut receiver_stock) {
                stock_commits += 1;
            }
            assert_eq!(
                giver_stock + receiver_stock,
                initial_total,
                "external inventory conservation violated"
            );
        }

        assert!(handoff.is_complete());
        assert_eq!(
            phases_seen,
            vec![
                HandoffPhase::Approach,
                HandoffPhase::ReachOut,
                HandoffPhase::Transfer,
                HandoffPhase::Retract,
                HandoffPhase::Complete,
            ]
        );
        assert_eq!(stock_commits, 1);
        assert_eq!(handoff.custody, CustodyHolder::Receiver);
        assert_eq!(handoff.giver_units, 0);
        assert_eq!(handoff.receiver_units, 3);
        assert_eq!(giver_stock, 2);
        assert_eq!(receiver_stock, 4);
    }

    #[test]
    fn v51_plaza_slab_grounding_oracle_elevates_citizens_and_preserves_flat_ground() {
        let mut features = worldgen::regional::WorldFeatures::for_version(
            worldgen::PCG_V2_REGION_GENERATOR_VERSION,
        );
        features.pcg_v2 = false;
        features.urban_planning_v1 = true;
        features.modular_variants_v1 = true;
        let region =
            worldgen::regional::RegionalWorld::with_features(42, 215, features).expect("region");
        let plaza = region
            .first_third_place(worldgen::regional::ThirdPlaceKind::CivicPlaza)
            .expect("civic plaza")
            .clone();
        let world =
            crate::Sandbox::from_region_near_outdoor(region, plaza.spawn_point, 16).expect("world");

        let ox = plaza.min.x as f32 - 0.5;
        let oz = plaza.min.y as f32 - 0.5;

        // Raised 2K flagstone / herringbone brick slab resolves +0.247 m (never sinking -15 cm to 0.0 / 0.065!).
        let slab_xz = [ox + 5.5, oz + 3.5];
        let slab_y = sample_plaza_or_terrace_surface_y(&world, slab_xz);
        assert!((slab_y - CIVIC_PLAZA_MASONRY_SLAB_Y).abs() < 1e-5);
        let (foot_y, walkable) = resolve_grounded_citizen_surface_y(&world, slab_xz, 0.065, 0.0);
        assert!((foot_y - CIVIC_PLAZA_MASONRY_SLAB_Y).abs() < 1e-5);
        assert!(walkable);

        // Surrounding flat street/grass outside the plaza resolves exact 0.0 slab raise.
        let flat_xz = [ox - 40.0, oz - 40.0];
        assert_eq!(sample_plaza_or_terrace_surface_y(&world, flat_xz), 0.0);
        let (flat_foot_y, flat_walkable) =
            resolve_grounded_citizen_surface_y(&world, flat_xz, 0.0, 0.0);
        assert_eq!(flat_foot_y, 0.0);
        assert!(flat_walkable);

        // Raised corner brick/stone planter box flags walkable == false while reporting exact 0.725 m rim height.
        let planter_xz = [ox + 2.75, oz + 2.75];
        let (planter_y, planter_walkable) =
            resolve_grounded_citizen_surface_y(&world, planter_xz, 0.065, 0.0);
        assert!((planter_y - CIVIC_PLAZA_PLANTER_RIM_Y).abs() < 1e-5);
        assert!(!planter_walkable);

        // 4,000-agent batch grounding scratch resolves all 4,000 positions with zero heap churn.
        let mut scratch = CrowdGroundingScratch::new();
        for i in 0..4_000_usize {
            let x = ox + ((i % 64) as f32) * 0.5 - 8.0;
            let z = oz + ((i / 64) as f32) * 0.5 - 8.0;
            let (y, _) = scratch.resolve_world_surface_y(&world, [x, z]);
            assert!(y.is_finite() && y >= 0.0);
        }
    }

    #[test]
    fn v52_group_social_circle_3_to_5_actors_enforces_045m_torso_clearance_gaze_and_wrinkles() {
        // Reject invalid actor counts (<3 or >5)
        assert!(
            GroupSocialCircle::new(
                GroupCircleKind::MarketTrioArc,
                [0.0, 0.247, 0.0],
                0.0,
                vec![
                    GroupActorInput {
                        actor_id: 1,
                        age_years: 30.0,
                        utterance: "Hi".into()
                    },
                    GroupActorInput {
                        actor_id: 2,
                        age_years: 35.0,
                        utterance: "Hello".into()
                    },
                ]
            )
            .is_none()
        );

        for kind in GroupCircleKind::ALL {
            for count in 3..=5_usize {
                let members: Vec<GroupActorInput> = (0..count)
                    .map(|i| GroupActorInput {
                        actor_id: 1_000 + i as u64,
                        age_years: 24.0 + (i as f32) * 14.0,
                        utterance: format!(
                            "Neighbor {i} reporting on the granary harvest and council ballot!"
                        ),
                    })
                    .collect();
                let circle = GroupSocialCircle::new(kind, [12.0, 0.247, -8.0], 0.35, members)
                    .expect("3..=5 actor GroupSocialCircle");
                assert!(
                    circle.min_pairwise_torso_clearance_m >= GROUP_CIRCLE_MIN_TORSO_CLEARANCE_M,
                    "expected >= 0.45 m pairwise torso clearance on {kind:?} n={count}, got {:.3} m",
                    circle.min_pairwise_torso_clearance_m
                );

                let mut speakers_seen = std::collections::BTreeSet::new();
                for step in 0..32 {
                    let t = step as f32 * 0.65;
                    let frame = circle.evaluate_at_time(t);
                    speakers_seen.insert(frame.active_speaker_id);
                    assert_eq!(frame.actors.len(), count);
                    assert!(
                        frame.min_pairwise_torso_clearance_m >= GROUP_CIRCLE_MIN_TORSO_CLEARANCE_M
                    );
                    assert!(
                        frame.min_listener_gaze_convergence_cos >= 0.98,
                        "listeners must converge head+eye gaze onto active speaker: cos={:.4}",
                        frame.min_listener_gaze_convergence_cos
                    );
                    for a in &frame.actors {
                        if !a.is_active_speaker {
                            assert_eq!(a.gaze_target_actor_id, frame.active_speaker_id);
                        }
                        assert!(
                            a.micro_wrinkle_zones_4
                                .iter()
                                .all(|w| w.is_finite() && (0.0..=1.0).contains(w))
                        );
                    }
                }
                assert_eq!(
                    speakers_seen.len(),
                    count,
                    "all {count} group members should take speaking turns across conversation cycle"
                );
            }
        }
    }

    #[test]
    fn wave5_actor_postures_keep_clip_index_in_bounds_and_distinct_posture_indices() {
        assert_eq!(ActorPosture::CLIP_COUNT, 12);
        assert_eq!(ActorPosture::POSTURE_COUNT, 23);
        let mut seen_indices = std::collections::BTreeSet::new();
        for posture in ActorPosture::ALL {
            assert!(
                posture.clip_index() < ActorPosture::CLIP_COUNT,
                "posture {posture:?} clip_index {} >= CLIP_COUNT",
                posture.clip_index()
            );
            assert!(seen_indices.insert(posture.posture_index()));
        }
        assert!(ActorPosture::UseToilet.is_procedural_extension());
        assert!(ActorPosture::TakeShower.is_procedural_extension());
        assert!(ActorPosture::WashHands.is_procedural_extension());
        assert!(ActorPosture::SupineBed.is_procedural_extension());
        assert!(ActorPosture::OperateMachine.is_procedural_extension());
        assert!(ActorPosture::ShopBrowse.is_procedural_extension());
        assert!(ActorPosture::EntertainCheer.is_procedural_extension());
        assert!(ActorPosture::CleanSweep.is_procedural_extension());
        assert!(ActorPosture::TreatPatient.is_procedural_extension());
        assert!(ActorPosture::CookStove.is_procedural_extension());
        assert!(ActorPosture::RepairUtility.is_procedural_extension());
        assert!(!ActorPosture::WalkNatural.is_procedural_extension());
        assert_eq!(ActorPosture::CleanSweep.posture_index(), 19);
        assert_eq!(ActorPosture::TreatPatient.posture_index(), 20);
        assert_eq!(ActorPosture::CookStove.posture_index(), 21);
        assert_eq!(ActorPosture::RepairUtility.posture_index(), 22);
        assert_eq!(
            ActorHeldProp::from_posture(ActorPosture::ShopBrowse),
            ActorHeldProp::WovenMarketTote
        );
        assert_eq!(
            ActorHeldProp::from_posture(ActorPosture::CookStove),
            ActorHeldProp::CastIronSkillet
        );
    }

    #[test]
    fn crowd_grounding_scratch_grounds_non_grid_sidewalk_and_cable_stayed_bridge_deck() {
        let mut features = worldgen::regional::WorldFeatures::for_version(
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
        );
        features.pcg_v2 = true;
        features.non_grid_towns = true;
        features.megaprojects = true;
        let world = crate::Sandbox::new_region_with_features(
            42,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            features,
        )
        .expect("v400 region with megaprojects");
        let crate::WorldSource::Region(region) = world.worldgen() else {
            panic!("expected regional world");
        };

        let mut scratch = CrowdGroundingScratch::new();

        // 1. Non-grid carriageway (`+0.02 m`) vs raised sidewalk (`+0.10 m`) on actual `TerrainSurface`.
        let start_chunk = region.non_grid_start_point().chunk();
        let mut checked_sidewalk = false;
        'edge_search: for dz in -2..=2 {
            for dx in -2..=2 {
                let cc = worldgen::ChunkCoord::new(start_chunk.x + dx, start_chunk.y + dz);
                for edge in region.non_grid_road_edges_in_chunk(cc) {
                    if edge.tier == worldgen::RoadTier::Alley || edge.points.len() < 2 {
                        continue;
                    }
                    let a = edge.points[0];
                    let b = edge.points[1];
                    let vx = b[0] - a[0];
                    let vz = b[1] - a[1];
                    let len = vx.hypot(vz);
                    if len < 10.0 {
                        continue;
                    }
                    let mx = 0.5 * (a[0] + b[0]);
                    let mz = 0.5 * (a[1] + b[1]);
                    let nx = vz / len;
                    let nz = -vx / len;
                    let hw = f64::from(edge.tier.half_width_m());
                    let walk_w = worldgen::regional::road_tier_walk_width_m(edge.tier);
                    let sw_x = mx + nx * (hw + walk_w * 0.5);
                    let sw_z = mz + nz * (hw + walk_w * 0.5);
                    let sw_pt = worldgen::Point::new(sw_x.round() as i32, sw_z.round() as i32);
                    if region.point_inside_non_grid_vehicle_lane(sw_pt) {
                        continue;
                    }
                    let ex_road =
                        worldgen::regional::nav_topology::non_grid_road_exclusion_obbs_in_chunk(
                            region,
                            worldgen::Point::new(mx.round() as i32, mz.round() as i32).chunk(),
                            None,
                        );
                    let ex_sw =
                        worldgen::regional::nav_topology::non_grid_road_exclusion_obbs_in_chunk(
                            region,
                            sw_pt.chunk(),
                            None,
                        );
                    if worldgen::regional::nav_topology::point_in_non_grid_road_exclusion(
                        &ex_road, mx, mz, 0.0,
                    ) || worldgen::regional::nav_topology::point_in_non_grid_road_exclusion(
                        &ex_sw, sw_x, sw_z, 0.0,
                    ) {
                        continue;
                    }
                    let terrain_road =
                        scratch.sample_cached_terrain_y(&world, mx as f32, mz as f32);
                    let terrain_sw =
                        scratch.sample_cached_terrain_y(&world, sw_x as f32, sw_z as f32);
                    let (y_road, _) =
                        scratch.resolve_world_surface_y(&world, [mx as f32, mz as f32]);
                    let (y_sw, _) =
                        scratch.resolve_world_surface_y(&world, [sw_x as f32, sw_z as f32]);
                    assert!(
                        y_road >= terrain_road + NON_GRID_ROAD_SURFACE_OFFSET_M - 1e-4,
                        "carriageway must sit >= terrain + 0.02 m (y={y_road}, terrain={terrain_road})"
                    );
                    assert!(
                        y_sw >= terrain_sw + NON_GRID_SIDEWALK_SURFACE_OFFSET_M - 1e-4,
                        "sidewalk must sit >= terrain + 0.10 m (y={y_sw}, terrain={terrain_sw})"
                    );
                    checked_sidewalk = true;
                    break 'edge_search;
                }
            }
        }
        assert!(
            checked_sidewalk,
            "expected at least one non-alley road edge with sidewalk near v400 start"
        );

        // 2. MegaKind::CableStayedCrossing cambered deck, promenade, and approach ramp grounding.
        let bridge = region
            .megaproject_of_kind(worldgen::regional::MegaKind::CableStayedCrossing)
            .expect("v400 seed 42 cable-stayed crossing");
        let mid_x = f64::from(bridge.anchor.x);
        let mid_z = f64::from(bridge.anchor.y);
        let expected_mid = sample_cable_stayed_crossing_deck_y(bridge, mid_x, mid_z)
            .expect("mid-span deck height");
        assert!(
            expected_mid >= bridge.water_level_m + bridge.deck_clearance_m,
            "mid-span deck must clear river by deck_clearance_m"
        );
        let (resolved_mid, walkable_mid) =
            scratch.resolve_world_surface_y(&world, [mid_x as f32, mid_z as f32]);
        assert!(walkable_mid);
        assert!(
            resolved_mid >= expected_mid - 1e-3,
            "CrowdGroundingScratch must ground actors on CableStayedCrossing deck ({resolved_mid} vs {expected_mid})"
        );
        // Side cantilevered promenade must sit 0.20 m above the roadway deck.
        let (sin_y, cos_y) = bridge.yaw_rad.sin_cos();
        let prom_lat = f64::from(bridge.width_m) * 0.5 - 0.8;
        let prom_x = mid_x + cos_y * prom_lat;
        let prom_z = mid_z - sin_y * prom_lat;
        let prom_y =
            sample_cable_stayed_crossing_deck_y(bridge, prom_x, prom_z).expect("promenade height");
        assert!((prom_y - expected_mid - 0.20).abs() < 1e-3);
    }
}
