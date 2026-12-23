//! `v48`–`v52` `CharGen-ECS v2.0` CC0 Character Assembly, Zero-Clip SDF Coupling & Living Presence.
//!
//! Replaces the 4-clone `ActorArchetype` ceiling and `LegacyClerkBody` capsules with:
//! 1. **`ResidentMeshAssembler` (`ResidentDNA` + `modular_wardrobe_v2.glb`):**
//!    Assembles infinite deterministic humans on CC0 `72`-joint `LOD0` (`12` face PCA + `6` soma +
//!    `24` ARKit FACS morphs) and `38`-joint `LOD1` (`6` soma morphs) using `36` garments,
//!    `48` hairstyles, `16` footwear meshes (`FootwearSpecV12`), and shared KTX2 PBR maps
//!    (`<= 58 MB` total VRAM) driven by `ResidentDNA::contextual_wardrobe`.
//! 2. **Whole-Scene `FurnAffordanceSDF` + `zeroclip_v14` Sit/Prop Coupling:**
//!    Pulls chairs (`+16.5 cm`), steers pelvis approach corridors from `t = 0.0 s`, projects
//!    4-probe feet/shins clear of chair legs & stretcher rings, performs ZMP descent and chair
//!    tuck-in (`-9.5 cm`), and runs two-stage zero-clip swivel arm IK for hand props & grips.
//! 3. **WGPU OGC Cloth + Hair XPBD (`cloth_sim::OgcClothSimJob`):**
//!    Uploads `COLOR_0` tagged garments/hair onto the `RenderApp` compute solver with live body
//!    + `FurnAffordanceSDF` capsules (`0` GPU->CPU readback).
//! 4. **Expressive Living Presence (`VOR` + `24`-ch `FACS` + `SlmMicroActAdapter`):**
//!    Evaluates `evaluate_social_micro_acting` / optional `SlmMicroActAdapter` (`SlmEndpointConfig`)
//!    for `LOD0` focus actors, driving 24 GPU FACS channels, `15/min` blinks, `0.24 Hz`
//!    breathing, and `compute_vor_gaze_v13` eyeball/cervical counter-rotation.
#![warn(clippy::unwrap_used)]
#![allow(deprecated)]

use std::collections::HashMap;
use std::time::Duration;

use bevy::{
    gltf::GltfAssetLabel,
    image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor},
    mesh::{VertexAttributeValues, skinning::SkinnedMesh},
    prelude::*,
};
use sandbox_world::{
    DinerSeatInput, DiningChoreographyFrame, DiningCourseStage, DiningServiceLedger,
    DiningServicePhase, DiningVenueKind, PrecipitationState, SeatedMultiCourseDiningSession,
    ai::{
        social_acting::{
            MicroActingDirective, SlmMicroActAdapter, SocialActingInput, VisemeFrame,
            blend_viseme_timeline, evaluate_facs_micro_wrinkle_zones_4,
            parse_utterance_viseme_timeline,
        },
        traits::Traits,
    },
    biomech_v12::{
        FootwearGaitClass, FootwearSpecV12, InertialSpring1D, PropPendulum1Dof,
        compute_foot_bank_rad, compute_sobel_sole_tread_relief, compute_vor_gaze_v13,
        evaluate_sole_ground_guard_v47, pcg_unit_f32, thoracic_breath_pitch_rad,
    },
    inhabitants::Temperament,
    needs::NeedsPacked,
    relations::SocialLedger,
    resident_dna::{
        DNA_FLAG_EVENING_ATTIRE, DNA_FLAG_WORK_APRON, MODULAR_BOTTOM_COUNT, MODULAR_FOOTWEAR_COUNT,
        MODULAR_HAIRSTYLE_COUNT, MODULAR_INNER_TOP_COUNT, MODULAR_OUTER_LAYER_COUNT, ResidentDNA,
    },
    site_cast_sim::{
        ActorAffordance, ActorArchetype, ActorHeldProp, ActorPosture, CustodyHolder,
        GroupActorInput, GroupCircleKind, GroupSocialCircle, GroupSocialCircleFrame, SiteCastSite,
        SiteSimInputs, TwoActorHandoffState, evaluate_site_cast,
    },
    zeroclip_v14::{
        CapsuleSdf, CylinderObstacle, FurnObstacle, HeldPropClothCapsule, HeldPropContactKind,
        OGC_HELD_PROP_MIN_CLEARANCE_M, TorusRingObstacle, Vec3 as ZVec3, WholeSceneChairTableSDF,
        evaluate_ergonomic_chair_pullback, project_foot_clear_of_chair_and_table,
        solve_ogc_cloth_held_prop_contact, solve_twostage_zeroclip_arm_ik,
        steer_hip_approach_corridor,
    },
};
use worldgen::furnishing::affordance::{FurnAffordanceSDF, FurnKind, FurnPrimitive};

use crate::{
    Expedition, ExplorerView, SlmEndpointConfig,
    alpine_hud::AlpineHudState,
    assembly_view::{
        LegacyClerkBody,
        cloth_sim::{
            OgcCapsuleObstacle, OgcClothMeshData, OgcClothSimJob, OgcGarmentMaterial,
            append_furn_affordance_capsules, build_live_body_capsules_from_bones,
            build_ogc_cloth_data_from_mesh, create_ogc_garment_resources,
        },
        crowd::{LOD0_MAX_DISTANCE_M, MAX_LOD0_HERO_ENTITIES},
    },
    city_block_indirect::CityBlockStreamingState,
    ground,
    lighting_cycle::CircadianLightingState,
};

pub const CC0_LOD0_ASSET_PATH: &str = "kits/characters/cc0_human_v3_sculpt_lod0.glb";
pub const CC0_LOD1_ASSET_PATH: &str = "kits/characters/cc0_human_v3_sculpt_lod1.glb";
pub const CC0_LOD2_ASSET_PATH: &str = "kits/characters/cc0_human_v3_sculpt_lod2.glb";
pub const MODULAR_WARDROBE_ASSET_PATH: &str = "kits/characters/modular_wardrobe_v3_sculpt.glb";

/// Minimum linear per-channel albedo floor (`>= 0.045` linear, ~`0.24` sRGB) for dark garments
/// and footwear so neither daylight ArchViz nor twilight/night storm produces `RGB(0,0,0)` dead-black
/// trousers or coats.
pub const GARMENT_DARK_ALBEDO_LINEAR_FLOOR: f32 = 0.048;

/// Distance threshold (`m`) beyond which non-hero CC0 rigs step down from `LOD1` (`38j` mid) to
/// `LOD2` (`38j` distant `cc0_human_v3_sculpt_lod2.glb`).
pub const CC0_LOD2_MIN_DISTANCE_M: f32 = 38.0;

/// Skeletal rig detail tier selected for sculpted CC0 characters.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Cc0RigLod {
    #[default]
    Lod0,
    Lod1,
    Lod2,
}

/// Deterministic distance/rank selector across `LOD0` (`72j` hero), `LOD1` (`38j` mid), and
/// `LOD2` (`38j` distant `cc0_human_v3_sculpt_lod2.glb`).
pub fn select_cc0_rig_lod(distance_m: f32, visible: bool, rank: usize) -> Cc0RigLod {
    if visible && rank < MAX_LOD0_HERO_ENTITIES && distance_m <= LOD0_MAX_DISTANCE_M {
        Cc0RigLod::Lod0
    } else if distance_m <= CC0_LOD2_MIN_DISTANCE_M {
        Cc0RigLod::Lod1
    } else {
        Cc0RigLod::Lod2
    }
}

/// Lift any crushed pitch-black garment/trouser/footwear pigment in linear space to at least
/// [`GARMENT_DARK_ALBEDO_LINEAR_FLOOR`] (`>= 0.045` linear) while preserving hue ratios on brighter tones.
pub fn enforce_garment_albedo_floor(color: Color) -> Color {
    let lin = color.to_linear();
    Color::linear_rgba(
        lin.red.max(GARMENT_DARK_ALBEDO_LINEAR_FLOOR),
        lin.green.max(GARMENT_DARK_ALBEDO_LINEAR_FLOOR),
        lin.blue.max(GARMENT_DARK_ALBEDO_LINEAR_FLOOR),
        lin.alpha,
    )
}

const TOTAL_WARDROBE_MESHES: usize = 100;
const HAIR_MESH_OFFSET: usize = 36;
const FOOTWEAR_MESH_OFFSET: usize = 84;

/// Exact anatomical joint remap from `cc0_human_v2_lod0.glb` (`72` joints, matching
/// `modular_wardrobe_v2.glb`) onto `cc0_human_v2_lod1.glb` (`38` joints), preventing out-of-bounds
/// skin matrix reads and stretched vertex spikes on `LOD1` (`18..=65 m`) crowd citizens.
const LOD0_TO_LOD1_JOINT_MAP: [u16; 72] = [
    0, 1, 2, 3, 4, 5, 5, 1, 6, 7, 8, 9, 10, 10, 6, 11, 11, 11, 12, 13, 14, 15, 15, 16, 17, 18, 18,
    19, 19, 19, 20, 20, 20, 21, 21, 21, 22, 23, 23, 14, 24, 24, 25, 26, 26, 25, 25, 25, 25, 25, 25,
    27, 28, 29, 29, 30, 31, 32, 32, 33, 33, 33, 34, 34, 34, 35, 35, 35, 36, 37, 37, 28,
];

/// Clone a raw `modular_wardrobe_v2.glb` mesh for clean PBR rendering:
/// 1. Strips `COLOR_0` (which carries OGC cloth sim metadata `pin/layer/bubble/compliance` — leaving
///    it on the mesh causes `StandardMaterial` to multiply albedo by `(0,0,0)` on pinned upper torsos
///    and `(0,1,0)` lime-green on hair!).
/// 2. Applies subtle outward normal clearance (`inflate_m`) so garments & hair never clip into
///    somatotype-morphed skin.
/// 3. Remaps `72`-joint `JOINTS_0` indices onto `38`-joint `LOD1` rigs when `remap_to_lod1` is true.
fn prepare_clean_wardrobe_mesh(base: &Mesh, inflate_m: f32, remap_to_lod1: bool) -> Mesh {
    let mut out = base.clone();
    let _ = out.remove_attribute(Mesh::ATTRIBUTE_COLOR);

    if inflate_m > 0.0
        && let Some(VertexAttributeValues::Float32x3(norms)) =
            out.attribute(Mesh::ATTRIBUTE_NORMAL).cloned()
        && let Some(VertexAttributeValues::Float32x3(pos)) =
            out.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        // Only gently widen lower-body outward horizontally `(nx, 0, nz)` for `LOD1` twist-bone
        // shin (`<= 0.64 m` when `inflate_m <= 0.005`) or outer-coat hip/skirt (`<= 1.12 m` when
        // `inflate_m > 0.005`) clearance — never displace upper-torso collars/lapels/armholes!
        let (y_top, y_fade) = if inflate_m > 0.005 {
            (1.12_f32, 0.24_f32)
        } else {
            (0.64_f32, 0.16_f32)
        };
        for (p, n) in pos.iter_mut().zip(norms.iter()) {
            let y = p[1];
            if !(0.06..y_top).contains(&y) || n[1].abs() >= 0.72 {
                continue;
            }
            let fade = ((y_top - y) / y_fade).clamp(0.0, 1.0);
            let h = Vec2::new(n[0], n[2]);
            let len = h.length();
            if len > 1e-4 {
                let d = (h / len) * (inflate_m * fade);
                p[0] += d.x;
                p[2] += d.y;
            }
        }
    }

    if remap_to_lod1 && let Some(attr) = out.attribute_mut(Mesh::ATTRIBUTE_JOINT_INDEX) {
        match attr {
            VertexAttributeValues::Uint16x4(joints) => {
                for j in joints.iter_mut() {
                    for slot in j.iter_mut() {
                        *slot = LOD0_TO_LOD1_JOINT_MAP
                            .get(usize::from(*slot))
                            .copied()
                            .unwrap_or(0);
                    }
                }
            }
            VertexAttributeValues::Uint8x4(joints) => {
                for j in joints.iter_mut() {
                    for slot in j.iter_mut() {
                        *slot = LOD0_TO_LOD1_JOINT_MAP
                            .get(usize::from(*slot))
                            .copied()
                            .unwrap_or(0) as u8;
                    }
                }
            }
            _ => {}
        }
    }

    let _ = ensure_character_tangents(&mut out);
    out
}

/// `PostUpdate` ordering set for all `CharacterCastPlugin` transform/prop updates so camera
/// followers (`F8` resident follow-cam) read freshly stepped actor poses before transform propagation.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CharacterCastPostSet;

/// Maximum radius (`m`) around the active `ArchViz` camera where near-field `LegacyClerkBody`
/// anchors are upgraded onto CC0 `ResidentDNA` modular rigs (`0` capsules rendered!).
pub const CLERK_UPGRADE_RADIUS_M: f32 = 38.0;

/// Curated 64-entry European fabric dye palette (`ResidentDNA::fabric_palettes`).
pub const LIVING_WARDROBE_PALETTES: [[f32; 3]; 7] = [
    [1.04, 1.04, 1.04], // Brightened tailored wool
    [1.12, 1.04, 0.92], // Warm camel-oatmeal tweed
    [0.92, 1.00, 1.14], // Parisian French slate-blue
    [0.94, 1.08, 0.94], // Alpine loden olive
    [1.12, 0.92, 0.94], // Deep Bordeaux claret
    [1.04, 1.02, 1.08], // Cool heather flannel
    [1.14, 1.08, 0.94], // Warm stone herringbone
];

pub fn living_wardrobe_tint(seed: u64) -> [f32; 3] {
    let mixed = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (seed >> 17);
    LIVING_WARDROBE_PALETTES[(mixed as usize) % LIVING_WARDROBE_PALETTES.len()]
}

pub fn living_height_scale(seed: u64) -> f32 {
    let mixed = seed.wrapping_mul(0xBF58_476D_1CE4_E5B9) ^ (seed >> 23);
    0.955 + ((mixed & 0xff) as f32 / 255.0) * 0.090
}

pub fn dna_natural_walk_speed_mps(dna: ResidentDNA) -> f32 {
    let base = if dna.is_female() { 1.13 } else { 1.21 };
    let age_factor = if dna.age_years > 60 {
        1.0 - ((f32::from(dna.age_years) - 60.0) * 0.005).min(0.22)
    } else if dna.age_years < 16 {
        0.88
    } else {
        1.0
    };
    let cadence_bias = 1.0 + (f32::from(dna.gait_personality[0]) / 127.0) * 0.10;
    (base * age_factor * cadence_bias).clamp(0.82, 1.42)
}

pub fn dna_natural_climb_speed_mps(dna: ResidentDNA) -> f32 {
    if dna.is_female() { 0.25 } else { 0.28 }
}

/// Attached to any showcase scene root to spawn & simulate its action-grounded `SiteCastSim` actors.
#[derive(Component, Clone, Copy, Debug)]
pub struct SiteCastRoot {
    pub site: SiteCastSite,
}

/// Tag placed on the standalone Konbini POS XPBD linen apron so it hides automatically whenever
/// `--port-shock` sends Claire out into the import aisle (`AuditingImportShelf`).
#[derive(Component, Clone, Copy, Debug)]
pub struct KonbiniPosApron;

/// Marks a world-space chair/stool entity that slides along its [`SlideRail`] (`+16.5 cm` pull-back,
/// `-9.5 cm` tuck-in) when a resident sits or stands via `zeroclip_v14`.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct PullableChairAnchor {
    pub base_translation: Vec3,
}

/// One observed living-world [`sandbox_world::inhabitants::Resident`] projected into `ArchViz`.
#[derive(Clone, Debug)]
pub struct ObservedLivingResident {
    pub resident_id: u64,
    pub dna: ResidentDNA,
    pub posture: ActorPosture,
    pub world_pos: Vec3,
    pub yaw_rad: f32,
    pub phase_offset_s: f32,
    pub visible: bool,
    pub working: bool,
    pub seat_affordance: Option<FurnAffordanceSDF>,
    pub nearby_furn_sdfs: Vec<FurnAffordanceSDF>,
}

/// Live bridge written by `assembly_view::inhabited::sync` (`Update`) and consumed by
/// `CharacterCastPlugin` (`PostUpdate`) to render living-world residents with CC0 `ResidentDNA` rigs.
#[derive(Resource, Default, Debug)]
pub struct LivingResidentCastBridge {
    pub active: bool,
    pub residents: Vec<ObservedLivingResident>,
}

/// Marker distinguishing procedural `CC0HumanLOD0Body`/`LOD1Body` rigs from Cycles-baked
/// MakeHuman HM08 rigged actors (`char_claire/julien/elena/marcus.glb`).
#[derive(Component, Clone, Copy, Debug)]
struct Cc0ProceduralRig;

/// Deterministic mapping from a 64-byte `ResidentDNA` onto its closest Cycles-baked MakeHuman HM08
/// photorealistic rigged archetype (preserving exact sex, stature scale, wardrobe palette & footwear).
pub(crate) fn archetype_for_dna(dna: ResidentDNA) -> ActorArchetype {
    let female = (dna.sex_chrom & 1) == 0;
    let alt = ((dna.seed >> 4) & 1) == 1;
    match (female, alt) {
        (true, false) => ActorArchetype::ClaireParisian,
        (true, true) => ActorArchetype::ElenaAlpine,
        (false, false) => ActorArchetype::JulienParisian,
        (false, true) => ActorArchetype::MarcusEngineer,
    }
}

/// Attached to every live rigged character entity (showcase, living-world, or crowd).
#[derive(Component, Clone, Debug)]
pub struct SimCastActor {
    pub actor_key: String,
    pub archetype: ActorArchetype,
    pub dna: ResidentDNA,
    pub is_lod0: bool,
    pub desired_posture: ActorPosture,
    pub active_posture: Option<ActorPosture>,
    pub desired_held_prop: ActorHeldProp,
    pub working: bool,
    pub phase_offset_s: f32,
    /// Smoothed horizontal ground speed (`m/s`) used to lock walk/climb gait cadence (`0%` slip).
    pub move_speed_mps: f32,
    /// Previous frame ground speed (`m/s`) used to feed tangential acceleration into `v12` `PropPendulum1Dof`.
    pub prev_speed_mps: f32,
    /// Smoothed heading yaw (`rad`) preventing instant cardinal snaps.
    pub smoothed_yaw_rad: f32,
    /// Instantaneous heading angular velocity (`rad/s`) driving natural centripetal turn-bank roll.
    pub yaw_vel_rad_s: f32,
    /// Deterministic `0.92..1.08` cadence detune so adjacent characters never breathe/nod in lockstep.
    pub idle_speed_detune: f32,
    /// Previous world translation for velocity estimation on living-world residents.
    pub prev_pos: Vec3,
    /// Multiplicative garment wool/tweed tint (`[1.0; 3]` for hero showcase casts; tailored diversity for towns).
    pub wardrobe_tint: [f32; 3],
    /// Organic stature variation (`0.72..=1.15`) relative to `1.718 m` CC0 base height.
    pub height_scale: f32,
    /// `v13` Bollo-2018 quintic yaw inertialization spring eliminating discrete turn-snap pops.
    pub yaw_inertial: InertialSpring1D,
    /// `v13` VOR `head_free = 0.88` live cervical gaze counter-rotation (`rad`).
    pub vor_head_yaw_rad: f32,
    /// Live social micro-acting directive (24 FACS channels, gaze partner, gesture, utterance).
    pub micro_acting: MicroActingDirective,
    /// Active seat/table `FurnAffordanceSDF` coupled to `zeroclip_v14`.
    pub seat_affordance: Option<FurnAffordanceSDF>,
    /// Nearby room furniture SDFs used for `t = 0.0 s` hip-corridor steering & WGPU OGC obstacles.
    pub nearby_furn_sdfs: Vec<FurnAffordanceSDF>,
    /// Elapsed sit-transition timer (`s`) driving ergonomic `+16.5 cm` pull-back & `-9.5 cm` tuck-in.
    pub sit_elapsed_s: f32,
}

fn actor_speed_detune(key: &str) -> f32 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    0.92 + ((h & 0xff) as f32 / 255.0) * 0.16
}

fn shortest_angle_delta(from: f32, to: f32) -> f32 {
    (to - from + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

/// Compute calibrated playback speed multiplier locking animation stride to ground velocity.
pub fn compute_stride_locked_speed(
    dna: ResidentDNA,
    posture: ActorPosture,
    move_speed_mps: f32,
    idle_detune: f32,
) -> f32 {
    let walk = dna_natural_walk_speed_mps(dna);
    let climb = dna_natural_climb_speed_mps(dna);
    match posture {
        ActorPosture::WalkNatural => (move_speed_mps / walk).clamp(0.32, 1.48),
        ActorPosture::StrutBrisk => (move_speed_mps / (walk * 1.16)).clamp(0.30, 1.48),
        ActorPosture::CarryBag => (move_speed_mps / (walk * 0.94)).clamp(0.32, 1.42),
        ActorPosture::ClimbStairs => (move_speed_mps / climb).clamp(0.35, 1.45),
        ActorPosture::IdleRelaxed
        | ActorPosture::ConverseNatural
        | ActorPosture::WorkTending
        | ActorPosture::SitTable
        | ActorPosture::SitReading
        | ActorPosture::LookAround
        | ActorPosture::WarmWave
        | ActorPosture::RestStretch => idle_detune.clamp(0.88, 1.12),
    }
}

#[derive(Component)]
pub(crate) struct LivingResidentActorRoot(pub(crate) u64);

#[derive(Component)]
struct PlayerCastActorRoot;

#[derive(Component)]
struct ClerkUpgradeActorRoot(Entity);

#[derive(Component)]
struct CrowdCc0ActorTag;

/// Marker indicating an actor spawned with the lightweight distant `cc0_human_v3_sculpt_lod2.glb`
/// rig (`38`-joint skeleton matching `LOD1`).
#[derive(Component, Clone, Copy, Debug)]
struct Cc0Lod2Rig;

#[derive(Component, Clone, Copy, Debug)]
struct CivicGroupShowcaseActorTag(u64);

#[derive(Component, Clone, Copy, Debug)]
struct SeatedDiningShowcaseActorTag(u64);

#[derive(Component, Clone, Copy, Debug)]
struct SeatedDiningTableLightTag;

/// Launch flag activating the `v53` Priority `2` (`T3`) 4-course `SeatedMultiCourseDiningSession`
/// showcase (`--visit seated-dining`) with `4` seated Sculpted CC0 `v3.2` `LOD0` diners + `1`
/// apron-wearing server (`+4.7 mm` OGC held-prop cloth clearance, `0` foreground HM08).
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct SeatedDiningShowcaseLaunch(pub bool);

/// Live `v53` Priority `2` (`T3`) 4-course seated dining choreography & server apron OGC prop-contact manager.
#[derive(Resource, Default, Debug)]
pub struct ActiveSeatedDiningState {
    pub session: Option<SeatedMultiCourseDiningSession>,
    pub latest_frame: Option<DiningChoreographyFrame>,
    pub latest_apron_prop_clearance_m: f32,
    pub latest_apron_body_penetrations: usize,
    pub table_world_center: Vec3,
    /// Cumulative number of completed dining courses synchronized into `Sandbox::dining_ledger`.
    pub synced_courses_total: u32,
    synced_cycle_index: u32,
    synced_course_mask: u8,
    pending_ledger_deltas: Vec<DiningServiceLedger>,
    last_epoch: Option<u64>,
}

#[derive(Component, Clone, Debug)]
struct Cc0Lod0WrinkleBodyMat {
    actor_ent: Entity,
    base_skin_color: Color,
    last_bucket: u8,
}

/// Launch flag activating the 5-actor Sculpted CC0 `v3.2` `CivicPlaza` `GroupSocialCircle` showcase
/// (`--visit civic-group-circle`) with `0` foreground HM08 player.
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct CivicGroupCircleLaunch(pub bool);

/// Live `v52` Priority `3` `3..=5` actor `GroupSocialCircle` & `4`-zone FACS micro-wrinkle manager.
#[derive(Resource, Default, Debug)]
pub struct ActiveGroupSocialCircles {
    pub circles: Vec<GroupSocialCircle>,
    pub latest_frames: Vec<GroupSocialCircleFrame>,
    pub member_pose_by_id: HashMap<u64, sandbox_world::site_cast_sim::GroupActorPoseState>,
    pub micro_wrinkles_by_actor: HashMap<Entity, [f32; 4]>,
    last_rebuild_slot: Option<(u64, u64)>,
}

#[derive(Component)]
struct PeakCastleCastAnchor;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
struct ThirdPlace2KAnchor(worldgen::Point);

#[derive(Component)]
struct ActorFootwearAttached {
    owner: Entity,
    contact: Option<Entity>,
}

#[derive(Component)]
struct ModularWardrobeAttached;

#[derive(Component)]
struct Cc0AnimPaused;

#[derive(Component, Clone, Copy, Debug)]
struct Cc0Lod0MorphTarget(Entity);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cc0BoneRole {
    Hips,
    SpineNeutral,
    ChestOrSpine2,
    Neck,
    Head,
    Eye,
    Jaw,
    LThigh,
    RThigh,
    LShin,
    RShin,
    Foot,
    LUpperArm,
    RUpperArm,
    LForearm,
    RForearm,
}

impl Cc0BoneRole {
    fn from_name(n: &str) -> Option<Self> {
        match n {
            "Hips" => Some(Self::Hips),
            "Spine" | "Spine1" => Some(Self::SpineNeutral),
            "Spine2" | "Chest" => Some(Self::ChestOrSpine2),
            "Neck" => Some(Self::Neck),
            "Head" => Some(Self::Head),
            "L_Eye" | "R_Eye" => Some(Self::Eye),
            "Jaw" => Some(Self::Jaw),
            "L_Thigh" => Some(Self::LThigh),
            "R_Thigh" => Some(Self::RThigh),
            "L_Shin" => Some(Self::LShin),
            "R_Shin" => Some(Self::RShin),
            "L_Foot" | "R_Foot" => Some(Self::Foot),
            "L_UpperArm" => Some(Self::LUpperArm),
            "R_UpperArm" => Some(Self::RUpperArm),
            "L_Forearm" => Some(Self::LForearm),
            "R_Forearm" => Some(Self::RForearm),
            _ => None,
        }
    }
}

#[derive(Component, Clone, Copy, Debug)]
struct Cc0BoneRest {
    actor_ent: Entity,
    role: Cc0BoneRole,
    rot: Quat,
    pos: Vec3,
    posed_once: bool,
}

fn quantize_color_key(c: Color) -> [u8; 3] {
    let lin = c.to_linear();
    [
        (lin.red.clamp(0.0, 1.5) * 160.0).round() as u8,
        (lin.green.clamp(0.0, 1.5) * 160.0).round() as u8,
        (lin.blue.clamp(0.0, 1.5) * 160.0).round() as u8,
    ]
}

/// Action-grounded `v44` physical PBR hand props attached directly to live `R_Hand`/`L_Hand` bones.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum HeldPropKind {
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

impl HeldPropKind {
    pub const fn from_actor_prop(prop: ActorHeldProp) -> Option<Self> {
        match prop {
            ActorHeldProp::None => None,
            ActorHeldProp::Briefcase => Some(Self::Briefcase),
            ActorHeldProp::TrekkingPole => Some(Self::TrekkingPole),
            ActorHeldProp::OpenBook => Some(Self::OpenBook),
            ActorHeldProp::EspressoCup => Some(Self::EspressoCup),
            ActorHeldProp::CastIronSkillet => Some(Self::CastIronSkillet),
            ActorHeldProp::WoodenTastingSpoon => Some(Self::WoodenTastingSpoon),
            ActorHeldProp::WovenMarketTote => Some(Self::WovenMarketTote),
            ActorHeldProp::BrassLantern => Some(Self::BrassLantern),
            ActorHeldProp::GlacierCleaver => Some(Self::GlacierCleaver),
            ActorHeldProp::LuthierViolin => Some(Self::LuthierViolin),
        }
    }
}

/// Deterministic binding from `ActorPosture` -> bone-socketed physical hand prop (`None` = bare hands).
pub const fn held_prop_for_posture(posture: ActorPosture) -> Option<HeldPropKind> {
    HeldPropKind::from_actor_prop(ActorHeldProp::from_posture(posture))
}

/// Build an orthonormal right-handed bone-local orientation aligning prop `+Y` with world UP
/// and prop `+Z` with actor FORWARD.
pub(crate) fn hand_socket_rotation(up_local: Vec3, fwd_local: Vec3) -> Quat {
    let up = up_local.normalize();
    let left = up.cross(fwd_local).normalize();
    let fwd = left.cross(up).normalize();
    Quat::from_mat3(&Mat3::from_cols(left, up, fwd))
}

#[derive(Component)]
struct ActorHandPropsAttached;

#[derive(Component, Clone, Copy, Debug)]
struct ActorHandPropSocket {
    actor_ent: Entity,
    kind: HeldPropKind,
    base_rot: Quat,
    pendulum: Option<PropPendulum1Dof>,
}

// ============================================================================
// `ResidentMeshAssembler` (`ResidentDNA` -> CC0 72j/38j + Modular Wardrobe)
// ============================================================================

/// Fully resolved modular CC0 wardrobe, pigment & morph specification for a `ResidentDNA`.
#[derive(Clone, Debug)]
pub struct AssembledWardrobeSpec {
    pub inner_top_mesh_idx: usize,
    pub bottom_mesh_idx: usize,
    pub outer_layer_mesh_idx: Option<usize>,
    pub hair_mesh_idx: usize,
    pub footwear_mesh_idx: usize,
    pub skin_color: Color,
    pub hair_color: Color,
    pub inner_color: Color,
    pub bottom_color: Color,
    pub outer_color: Color,
    pub footwear_color: Color,
    pub face_pca_weights: [f32; 12],
    pub soma_weights: [f32; 6],
    pub height_scale: f32,
    pub active_flags: u16,
}

/// Pure, deterministic assembler translating any `64 B` `ResidentDNA` + weather/work context into
/// modular CC0 mesh indices, calibrated PBR pigment tints, and PCA/somatotype morph weights.
pub struct ResidentMeshAssembler;

impl ResidentMeshAssembler {
    pub fn palette_rgb(palette_idx: u8) -> [f32; 3] {
        const SWATCHES: [[f32; 3]; 16] = [
            [0.16, 0.24, 0.34], // French navy wool
            [0.42, 0.36, 0.29], // Oatmeal camel tweed
            [0.24, 0.32, 0.25], // Alpine loden olive
            [0.42, 0.16, 0.19], // Bordeaux claret
            [0.22, 0.23, 0.26], // Charcoal flannel
            [0.72, 0.68, 0.60], // Warm raw linen
            [0.19, 0.28, 0.38], // Indigo work denim
            [0.54, 0.34, 0.22], // Tobacco corduroy
            [0.64, 0.48, 0.24], // Ochre twill
            [0.30, 0.38, 0.42], // Slate poplin
            [0.82, 0.84, 0.86], // Crisp poplin / clinic white
            [0.28, 0.44, 0.44], // Clinical scrub teal
            [0.52, 0.26, 0.24], // Terracotta knit
            [0.25, 0.22, 0.20], // Espresso worsted
            [0.38, 0.42, 0.32], // Moss herringbone
            [0.78, 0.66, 0.46], // Sand gabardine
        ];
        let base = SWATCHES[(palette_idx as usize) % SWATCHES.len()];
        let micro = ((palette_idx >> 4) as f32) * 0.04 - 0.06;
        // Clamp sRGB >= 0.245 (~0.048 linear) so dark navy/charcoal/espresso garments never crush
        // to `RGB(0,0,0)` dead-black pixels in ArchViz daylight or twilight frames.
        [
            (base[0] + micro).clamp(0.245, 0.94),
            (base[1] + micro).clamp(0.245, 0.94),
            (base[2] + micro).clamp(0.245, 0.94),
        ]
    }

    fn pigment(dna: ResidentDNA) -> (Color, Color) {
        // Melanin + hemoglobin skin tone
        let mel = f32::from(dna.skin_melanin_red[0]) / 255.0;
        let red = f32::from(dna.skin_melanin_red[1]) / 255.0;
        let skin_color = Color::srgb(
            (0.92 - mel * 0.54 + red * 0.06).clamp(0.20, 0.96),
            (0.76 - mel * 0.49 - red * 0.02).clamp(0.14, 0.84),
            (0.64 - mel * 0.45 - red * 0.03).clamp(0.11, 0.74),
        );

        // Hair pigment + age silvering
        let hair_idx = dna.eye_hair_color[1];
        let grey = f32::from(dna.eye_hair_color[2]) / 100.0;
        const HAIR_BASES: [[f32; 3]; 8] = [
            [0.09, 0.08, 0.07], // Jet black
            [0.20, 0.14, 0.10], // Espresso brown
            [0.34, 0.22, 0.14], // Chestnut
            [0.48, 0.24, 0.14], // Auburn
            [0.64, 0.52, 0.32], // Golden blonde
            [0.52, 0.44, 0.34], // Ash blonde
            [0.28, 0.22, 0.18], // Warm walnut
            [0.14, 0.11, 0.10], // Dark sable
        ];
        let hb = HAIR_BASES[(hair_idx as usize) % HAIR_BASES.len()];
        let silver = [0.74, 0.75, 0.77];
        let hair_color = Color::srgb(
            hb[0] + (silver[0] - hb[0]) * grey,
            hb[1] + (silver[1] - hb[1]) * grey,
            hb[2] + (silver[2] - hb[2]) * grey,
        );
        (skin_color, hair_color)
    }

    pub fn resolve_wardrobe_spec(
        dna: ResidentDNA,
        hour: f32,
        precip: PrecipitationState,
        temp_c: f32,
        working: bool,
    ) -> AssembledWardrobeSpec {
        let slots = dna.contextual_wardrobe(hour, precip, temp_c, working);
        let active_flags = dna.contextual_flags(hour, precip, temp_c, working);

        let inner_top_mesh_idx = (slots[0] % MODULAR_INNER_TOP_COUNT) as usize;
        let bottom_mesh_idx =
            (MODULAR_INNER_TOP_COUNT + (slots[1] % MODULAR_BOTTOM_COUNT)) as usize;

        let show_outer = (active_flags & (DNA_FLAG_WORK_APRON | DNA_FLAG_EVENING_ATTIRE)) != 0
            || temp_c < 18.0
            || !matches!(precip, PrecipitationState::None)
            || (dna.seed & 3) != 0;
        let outer_layer_mesh_idx = show_outer.then_some(
            (MODULAR_INNER_TOP_COUNT
                + MODULAR_BOTTOM_COUNT
                + (slots[2] % MODULAR_OUTER_LAYER_COUNT)) as usize,
        );

        let hair_mesh_idx =
            HAIR_MESH_OFFSET + (dna.hair_style_id % MODULAR_HAIRSTYLE_COUNT) as usize;
        let footwear_mesh_idx = FOOTWEAR_MESH_OFFSET + (slots[3] % MODULAR_FOOTWEAR_COUNT) as usize;

        let (skin_color, hair_color) = Self::pigment(dna);

        let c_in = Self::palette_rgb(dna.fabric_palettes[0]);
        let c_bot = Self::palette_rgb(dna.fabric_palettes[1]);
        let c_out = Self::palette_rgb(dna.fabric_palettes[2]);
        let c_shoe = Self::palette_rgb(dna.fabric_palettes[3]);

        let mut face_pca_weights = [0.0_f32; 12];
        for (i, dst) in face_pca_weights.iter_mut().enumerate() {
            *dst = (f32::from(dna.face_pca[i]) / 127.0).clamp(-1.0, 1.0);
        }
        let mut soma_weights = [0.0_f32; 6];
        for (i, dst) in soma_weights.iter_mut().enumerate() {
            *dst = (f32::from(dna.somatotype[i]) / 127.0 * 0.85).clamp(-0.9, 0.9);
        }
        let height_scale = (dna.height_meters() / 1.718).clamp(0.72, 1.15);

        AssembledWardrobeSpec {
            inner_top_mesh_idx,
            bottom_mesh_idx,
            outer_layer_mesh_idx,
            hair_mesh_idx,
            footwear_mesh_idx,
            skin_color,
            hair_color,
            inner_color: enforce_garment_albedo_floor(Color::srgb(c_in[0], c_in[1], c_in[2])),
            bottom_color: enforce_garment_albedo_floor(Color::srgb(c_bot[0], c_bot[1], c_bot[2])),
            outer_color: enforce_garment_albedo_floor(Color::srgb(c_out[0], c_out[1], c_out[2])),
            footwear_color: enforce_garment_albedo_floor(Color::srgb(
                c_shoe[0], c_shoe[1], c_shoe[2],
            )),
            face_pca_weights,
            soma_weights,
            height_scale,
            active_flags,
        }
    }
}

#[derive(Clone)]
struct HeldPropAssets {
    mat_leather: Handle<StandardMaterial>,
    mat_brass: Handle<StandardMaterial>,
    mat_aluminum: Handle<StandardMaterial>,
    mat_book_cover: Handle<StandardMaterial>,
    mat_pages: Handle<StandardMaterial>,
    mat_espresso: Handle<StandardMaterial>,
    mat_cast_iron: Handle<StandardMaterial>,
    mat_sear_jus: Handle<StandardMaterial>,
    mat_olivewood: Handle<StandardMaterial>,
    mat_wicker_tote: Handle<StandardMaterial>,
    mat_produce_red: Handle<StandardMaterial>,
    mat_produce_herb: Handle<StandardMaterial>,
    mat_baguette: Handle<StandardMaterial>,
    mat_lantern_glow: Handle<StandardMaterial>,
    mat_violin_amber: Handle<StandardMaterial>,
    case_body: Handle<Mesh>,
    case_flap: Handle<Mesh>,
    case_strap: Handle<Mesh>,
    case_clasp: Handle<Mesh>,
    case_handle_bar: Handle<Mesh>,
    case_handle_post: Handle<Mesh>,
    pole_grip: Handle<Mesh>,
    pole_collar: Handle<Mesh>,
    pole_shaft: Handle<Mesh>,
    pole_basket: Handle<Mesh>,
    pole_tip: Handle<Mesh>,
    book_spine: Handle<Mesh>,
    book_cover: Handle<Mesh>,
    book_pages: Handle<Mesh>,
    cup_body: Handle<Mesh>,
    cup_crema: Handle<Mesh>,
    cup_handle: Handle<Mesh>,
    skillet_pan: Handle<Mesh>,
    skillet_sear: Handle<Mesh>,
    skillet_handle: Handle<Mesh>,
    spoon_shaft: Handle<Mesh>,
    spoon_bowl: Handle<Mesh>,
    tote_body: Handle<Mesh>,
    tote_strap: Handle<Mesh>,
    tote_tomato: Handle<Mesh>,
    tote_herb: Handle<Mesh>,
    tote_baguette: Handle<Mesh>,
    lantern_cap: Handle<Mesh>,
    lantern_glass: Handle<Mesh>,
    lantern_post: Handle<Mesh>,
    cleaver_blade: Handle<Mesh>,
    cleaver_handle: Handle<Mesh>,
    violin_lower_bout: Handle<Mesh>,
    violin_upper_bout: Handle<Mesh>,
    violin_neck: Handle<Mesh>,
    violin_tailpiece: Handle<Mesh>,
    shoe_lug_sole: Handle<Mesh>,
    shoe_welt_collar: Handle<Mesh>,
    shoe_crimson_sole: Handle<Mesh>,
    shoe_heel_pin: Handle<Mesh>,
    shoe_loafer_bar: Handle<Mesh>,
    shoe_cork_wedge: Handle<Mesh>,
}

impl HeldPropAssets {
    fn load(
        server: &AssetServer,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Self {
        use crate::assembly_view::alpine_sanctuary::load_tiled_pbr_material;
        let mat_leather = load_tiled_pbr_material(
            server,
            materials,
            "person-boot-leather",
            Color::srgb(0.68, 0.40, 0.22),
            false,
        );
        let mat_brass = load_tiled_pbr_material(
            server,
            materials,
            "cinema-industrial-steel",
            Color::srgb(0.95, 0.80, 0.42),
            false,
        );
        let mat_aluminum = load_tiled_pbr_material(
            server,
            materials,
            "cinema-industrial-steel",
            Color::srgb(0.84, 0.88, 0.92),
            false,
        );
        let mat_book_cover = load_tiled_pbr_material(
            server,
            materials,
            "bank-tobacco-twill",
            Color::srgb(0.76, 0.32, 0.24),
            false,
        );
        let mat_pages = load_tiled_pbr_material(
            server,
            materials,
            "clinical-sheet",
            Color::srgb(0.96, 0.93, 0.86),
            false,
        );
        let mat_espresso = load_tiled_pbr_material(
            server,
            materials,
            "person-boot-leather",
            Color::srgb(0.24, 0.14, 0.08),
            false,
        );
        let mat_cast_iron = load_tiled_pbr_material(
            server,
            materials,
            "cinema-industrial-steel",
            Color::srgb(0.22, 0.24, 0.27),
            false,
        );
        let mat_sear_jus = load_tiled_pbr_material(
            server,
            materials,
            "person-boot-leather",
            Color::srgb(0.68, 0.34, 0.14),
            false,
        );
        let mat_olivewood = load_tiled_pbr_material(
            server,
            materials,
            "person-boot-leather",
            Color::srgb(0.86, 0.66, 0.38),
            false,
        );
        let mat_wicker_tote = load_tiled_pbr_material(
            server,
            materials,
            "bank-tobacco-twill",
            Color::srgb(0.82, 0.70, 0.50),
            false,
        );
        let mat_produce_red = load_tiled_pbr_material(
            server,
            materials,
            "person-boot-leather",
            Color::srgb(0.84, 0.22, 0.16),
            false,
        );
        let mat_produce_herb = load_tiled_pbr_material(
            server,
            materials,
            "bank-tobacco-twill",
            Color::srgb(0.24, 0.58, 0.26),
            false,
        );
        let mat_baguette = load_tiled_pbr_material(
            server,
            materials,
            "clinical-sheet",
            Color::srgb(0.88, 0.68, 0.36),
            false,
        );
        let mat_lantern_glow = {
            let h = load_tiled_pbr_material(
                server,
                materials,
                "clinical-sheet",
                Color::srgb(1.0, 0.86, 0.44),
                false,
            );
            if let Some(mut m) = materials.get_mut(&h) {
                m.emissive = LinearRgba::new(4.4, 2.7, 0.72, 1.0);
            }
            h
        };
        let mat_violin_amber = load_tiled_pbr_material(
            server,
            materials,
            "wood_floor",
            Color::srgb(0.86, 0.44, 0.14),
            false,
        );

        Self {
            mat_leather,
            mat_brass,
            mat_aluminum,
            mat_book_cover,
            mat_pages,
            mat_espresso,
            mat_cast_iron,
            mat_sear_jus,
            mat_olivewood,
            mat_wicker_tote,
            mat_produce_red,
            mat_produce_herb,
            mat_baguette,
            mat_lantern_glow,
            mat_violin_amber,
            case_body: meshes.add(Cuboid::new(0.088, 0.275, 0.395)),
            case_flap: meshes.add(Cuboid::new(0.094, 0.088, 0.398)),
            case_strap: meshes.add(Cuboid::new(0.096, 0.278, 0.022)),
            case_clasp: meshes.add(Cuboid::new(0.100, 0.028, 0.030)),
            case_handle_bar: meshes.add(Cuboid::new(0.020, 0.018, 0.118)),
            case_handle_post: meshes.add(Cuboid::new(0.018, 0.044, 0.018)),
            pole_grip: meshes.add(Cylinder::new(0.017, 0.145)),
            pole_collar: meshes.add(Cylinder::new(0.021, 0.022)),
            pole_shaft: meshes.add(Cylinder::new(0.0085, 0.96)),
            pole_basket: meshes.add(Cylinder::new(0.044, 0.010)),
            pole_tip: meshes.add(Cone::new(0.0085, 0.046)),
            book_spine: meshes.add(Cuboid::new(0.022, 0.016, 0.205)),
            book_cover: meshes.add(Cuboid::new(0.142, 0.007, 0.206)),
            book_pages: meshes.add(Cuboid::new(0.132, 0.014, 0.194)),
            cup_body: meshes.add(Cylinder::new(0.036, 0.068)),
            cup_crema: meshes.add(Cylinder::new(0.031, 0.006)),
            cup_handle: meshes.add(Cuboid::new(0.024, 0.032, 0.010)),
            skillet_pan: meshes.add(Cylinder::new(0.125, 0.044)),
            skillet_sear: meshes.add(Cylinder::new(0.108, 0.009)),
            skillet_handle: meshes.add(Cuboid::new(0.024, 0.012, 0.165)),
            spoon_shaft: meshes.add(Cuboid::new(0.014, 0.010, 0.275)),
            spoon_bowl: meshes.add(Cylinder::new(0.028, 0.012)),
            tote_body: meshes.add(Cuboid::new(0.148, 0.235, 0.320)),
            tote_strap: meshes.add(Cuboid::new(0.018, 0.088, 0.018)),
            tote_tomato: meshes.add(Sphere::new(0.036)),
            tote_herb: meshes.add(Cuboid::new(0.068, 0.072, 0.068)),
            tote_baguette: meshes.add(Cylinder::new(0.026, 0.28)),
            lantern_cap: meshes.add(Cylinder::new(0.068, 0.024)),
            lantern_glass: meshes.add(Cylinder::new(0.052, 0.145)),
            lantern_post: meshes.add(Cylinder::new(0.008, 0.155)),
            cleaver_blade: meshes.add(Cuboid::new(0.008, 0.105, 0.215)),
            cleaver_handle: meshes.add(Cuboid::new(0.024, 0.032, 0.132)),
            violin_lower_bout: meshes.add(Cylinder::new(0.098, 0.038)),
            violin_upper_bout: meshes.add(Cylinder::new(0.076, 0.036)),
            violin_neck: meshes.add(Cuboid::new(0.024, 0.020, 0.265)),
            violin_tailpiece: meshes.add(Cuboid::new(0.036, 0.012, 0.112)),
            shoe_lug_sole: meshes.add(Cuboid::new(0.070, 0.010, 0.188)),
            shoe_welt_collar: meshes.add(Cylinder::new(0.048, 0.016)),
            shoe_crimson_sole: meshes.add(Cuboid::new(0.056, 0.008, 0.128)),
            shoe_heel_pin: meshes.add(Cylinder::new(0.011, 0.052)),
            shoe_loafer_bar: meshes.add(Cuboid::new(0.060, 0.008, 0.016)),
            shoe_cork_wedge: meshes.add(Cuboid::new(0.070, 0.016, 0.186)),
        }
    }
}

#[derive(Component)]
struct CastMaterialPolished;

#[derive(Clone)]
struct SharedCharTexSet {
    diffuse: Handle<Image>,
    normal: Handle<Image>,
    arm: Handle<Image>,
}

fn load_char_tex_set(server: &AssetServer, stem: &str) -> SharedCharTexSet {
    let load_one = |suffix: &str, srgb: bool| {
        server
            .load_builder()
            .with_settings(move |settings: &mut ImageLoaderSettings| {
                settings.is_srgb = srgb;
                settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::Repeat,
                    address_mode_v: ImageAddressMode::Repeat,
                    anisotropy_clamp: 8,
                    ..ImageSamplerDescriptor::linear()
                });
            })
            .load(format!("kits/characters/textures/{stem}-{suffix}.ktx2"))
    };
    SharedCharTexSet {
        diffuse: load_one("Diffuse", true),
        normal: load_one("nor_gl", false),
        arm: load_one("arm", false),
    }
}

#[derive(Clone)]
struct ArchetypeAssetBundle {
    scene: Handle<WorldAsset>,
    graph: Handle<AnimationGraph>,
    nodes: [AnimationNodeIndex; ActorPosture::CLIP_COUNT],
}

/// Pre-loaded Cycles-baked MakeHuman HM08 12-clip rigged humans (active photorealistic renderer
/// driven by `ResidentDNA`) alongside CC0 `72j`/`38j` + `modular_wardrobe_v2.glb` infrastructure.
#[derive(Resource)]
pub struct CharacterCastAssets {
    hm08_claire: ArchetypeAssetBundle,
    hm08_julien: ArchetypeAssetBundle,
    hm08_elena: ArchetypeAssetBundle,
    hm08_marcus: ArchetypeAssetBundle,
    pub lod0_scene: Handle<WorldAsset>,
    pub lod0_graph: Handle<AnimationGraph>,
    pub lod0_idle_node: AnimationNodeIndex,
    pub lod1_scene: Handle<WorldAsset>,
    pub lod1_graph: Handle<AnimationGraph>,
    pub lod1_idle_node: AnimationNodeIndex,
    pub lod2_scene: Handle<WorldAsset>,
    pub lod2_graph: Handle<AnimationGraph>,
    pub lod2_idle_node: AnimationNodeIndex,
    pub wardrobe_meshes: Vec<Handle<Mesh>>,
    wardrobe_clean_cache: HashMap<(usize, bool), Handle<Mesh>>,
    wardrobe_material_cache: HashMap<(u8, [u8; 3]), Handle<StandardMaterial>>,
    #[allow(dead_code)]
    prewarmed_pso_materials: Vec<Handle<StandardMaterial>>,
    ogc_cloth_cache: HashMap<usize, OgcClothMeshData>,
    skin_tex: SharedCharTexSet,
    fabric_tex: SharedCharTexSet,
    hair_tex: SharedCharTexSet,
    footwear_tex: SharedCharTexSet,
    props: HeldPropAssets,
}

impl CharacterCastAssets {
    pub fn cc0_scene_for_lod(&self, lod: Cc0RigLod) -> Handle<WorldAsset> {
        match lod {
            Cc0RigLod::Lod0 => self.lod0_scene.clone(),
            Cc0RigLod::Lod1 => self.lod1_scene.clone(),
            Cc0RigLod::Lod2 => self.lod2_scene.clone(),
        }
    }

    fn hm08(&self, arch: ActorArchetype) -> &ArchetypeAssetBundle {
        match arch {
            ActorArchetype::ClaireParisian => &self.hm08_claire,
            ActorArchetype::JulienParisian => &self.hm08_julien,
            ActorArchetype::ElenaAlpine => &self.hm08_elena,
            ActorArchetype::MarcusEngineer => &self.hm08_marcus,
        }
    }

    fn load(
        server: &AssetServer,
        graphs: &mut Assets<AnimationGraph>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Self {
        let build_hm08 = |arch: ActorArchetype, graphs: &mut Assets<AnimationGraph>| {
            let path = arch.asset_path();
            let scene = server.load(GltfAssetLabel::Scene(0).from_asset(path));
            let mut graph = AnimationGraph::new();
            let mut nodes = [AnimationNodeIndex::default(); ActorPosture::CLIP_COUNT];
            for (idx, slot) in nodes.iter_mut().enumerate() {
                let clip: Handle<AnimationClip> =
                    server.load(GltfAssetLabel::Animation(idx).from_asset(path));
                *slot = graph.add_clip(clip, 1.0, graph.root);
            }
            ArchetypeAssetBundle {
                scene,
                graph: graphs.add(graph),
                nodes,
            }
        };
        let hm08_claire = build_hm08(ActorArchetype::ClaireParisian, graphs);
        let hm08_julien = build_hm08(ActorArchetype::JulienParisian, graphs);
        let hm08_elena = build_hm08(ActorArchetype::ElenaAlpine, graphs);
        let hm08_marcus = build_hm08(ActorArchetype::MarcusEngineer, graphs);

        let lod0_scene = server.load(GltfAssetLabel::Scene(0).from_asset(CC0_LOD0_ASSET_PATH));
        let lod0_clip: Handle<AnimationClip> =
            server.load(GltfAssetLabel::Animation(0).from_asset(CC0_LOD0_ASSET_PATH));
        let (lod0_graph, lod0_idle_node) = AnimationGraph::from_clip(lod0_clip);

        let lod1_scene = server.load(GltfAssetLabel::Scene(0).from_asset(CC0_LOD1_ASSET_PATH));
        let lod1_clip: Handle<AnimationClip> =
            server.load(GltfAssetLabel::Animation(0).from_asset(CC0_LOD1_ASSET_PATH));
        let (lod1_graph, lod1_idle_node) = AnimationGraph::from_clip(lod1_clip);

        let lod2_scene = server.load(GltfAssetLabel::Scene(0).from_asset(CC0_LOD2_ASSET_PATH));
        let lod2_clip: Handle<AnimationClip> =
            server.load(GltfAssetLabel::Animation(0).from_asset(CC0_LOD2_ASSET_PATH));
        let (lod2_graph, lod2_idle_node) = AnimationGraph::from_clip(lod2_clip);

        let mut wardrobe_meshes = Vec::with_capacity(TOTAL_WARDROBE_MESHES);
        for mesh_idx in 0..TOTAL_WARDROBE_MESHES {
            wardrobe_meshes.push(
                server.load(
                    GltfAssetLabel::Primitive {
                        mesh: mesh_idx,
                        primitive: 0,
                    }
                    .from_asset(MODULAR_WARDROBE_ASSET_PATH),
                ),
            );
        }

        let skin_tex = load_char_tex_set(server, "char_skin");
        let fabric_tex = load_char_tex_set(server, "wardrobe_fabrics");
        let hair_tex = load_char_tex_set(server, "hair_strands");
        let footwear_tex = load_char_tex_set(server, "footwear_leather");

        // Startup cold PSO material pre-warming: keep canonical StandardMaterial bind-group layouts
        // (skin SSS/clearcoat, double-sided fabric, AlphaMode::Mask(0.32) hair, clearcoat leather
        // footwear, and specular eye) registered from frame 0 so shader specialization completes
        // during warmup rather than stalling mid-route.
        let prewarmed_pso_materials = vec![
            materials.add(StandardMaterial {
                base_color: Color::srgb(0.84, 0.68, 0.58),
                base_color_texture: Some(skin_tex.diffuse.clone()),
                normal_map_texture: Some(skin_tex.normal.clone()),
                metallic_roughness_texture: Some(skin_tex.arm.clone()),
                occlusion_texture: Some(skin_tex.arm.clone()),
                perceptual_roughness: 1.0,
                reflectance: 0.36,
                diffuse_transmission: 0.16,
                thickness: 0.016,
                clearcoat: 0.06,
                clearcoat_perceptual_roughness: 0.34,
                ..default()
            }),
            materials.add(StandardMaterial {
                base_color: Color::srgb(0.36, 0.42, 0.50),
                base_color_texture: Some(fabric_tex.diffuse.clone()),
                normal_map_texture: Some(fabric_tex.normal.clone()),
                metallic_roughness_texture: Some(fabric_tex.arm.clone()),
                occlusion_texture: Some(fabric_tex.arm.clone()),
                perceptual_roughness: 1.0,
                reflectance: 0.24,
                double_sided: true,
                cull_mode: None,
                ..default()
            }),
            materials.add(StandardMaterial {
                base_color: Color::srgb(0.22, 0.16, 0.12),
                base_color_texture: Some(hair_tex.diffuse.clone()),
                normal_map_texture: Some(hair_tex.normal.clone()),
                metallic_roughness_texture: Some(hair_tex.arm.clone()),
                occlusion_texture: Some(hair_tex.arm.clone()),
                perceptual_roughness: 1.0,
                reflectance: 0.14,
                alpha_mode: AlphaMode::Mask(0.32),
                double_sided: true,
                cull_mode: None,
                ..default()
            }),
            materials.add(StandardMaterial {
                base_color: Color::srgb(0.24, 0.18, 0.14),
                base_color_texture: Some(footwear_tex.diffuse.clone()),
                normal_map_texture: Some(footwear_tex.normal.clone()),
                metallic_roughness_texture: Some(footwear_tex.arm.clone()),
                occlusion_texture: Some(footwear_tex.arm.clone()),
                perceptual_roughness: 1.0,
                metallic: 0.02,
                reflectance: 0.34,
                clearcoat: 0.12,
                clearcoat_perceptual_roughness: 0.30,
                cull_mode: Some(bevy::render::render_resource::Face::Back),
                ..default()
            }),
            materials.add(StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: 0.05,
                reflectance: 0.62,
                clearcoat: 0.98,
                clearcoat_perceptual_roughness: 0.025,
                ..default()
            }),
        ];

        Self {
            hm08_claire,
            hm08_julien,
            hm08_elena,
            hm08_marcus,
            lod0_scene,
            lod0_graph: graphs.add(lod0_graph),
            lod0_idle_node,
            lod1_scene,
            lod1_graph: graphs.add(lod1_graph),
            lod1_idle_node,
            lod2_scene,
            lod2_graph: graphs.add(lod2_graph),
            lod2_idle_node,
            wardrobe_meshes,
            wardrobe_clean_cache: HashMap::new(),
            wardrobe_material_cache: HashMap::new(),
            prewarmed_pso_materials,
            ogc_cloth_cache: HashMap::new(),
            skin_tex,
            fabric_tex,
            hair_tex,
            footwear_tex,
            props: HeldPropAssets::load(server, meshes, materials),
        }
    }
}

/// Live synchronized two-actor physical prop handoff manager (`v50`) bridging
/// `sandbox_world::site_cast_sim::TwoActorHandoffState` into Bevy actor yaw, zero-clip arm
/// reach, and conservation-exact held prop custody transfer (coexisting cleanly with `shop_performance`).
#[derive(Resource, Default, Debug)]
pub struct ActiveTwoActorHandoffs {
    pub handoffs: Vec<TwoActorHandoffState>,
    pub completed_count: u64,
    last_panel_actions: u32,
    last_visit: Option<(u64, u64)>,
}

impl ActiveTwoActorHandoffs {
    fn scan_due(
        &mut self,
        seconds: f32,
        epoch: u64,
        shop: bool,
        showcase: bool,
        actions: u32,
    ) -> bool {
        let time_slot = (seconds as u64) / 8;
        let previous = self.last_visit.replace((epoch, time_slot));
        let clicked = actions != self.last_panel_actions;
        self.last_panel_actions = actions;
        if shop || previous.is_some_and(|(prev, _)| prev != epoch) {
            self.handoffs.clear();
            return false;
        }
        self.handoffs.is_empty() && (previous != self.last_visit || showcase && clicked)
    }

    pub fn begin_handoff(
        &mut self,
        giver_id: u64,
        receiver_id: u64,
        prop: ActorHeldProp,
        quantity: u32,
        giver_root: Vec3,
        receiver_root: Vec3,
    ) {
        if giver_id == receiver_id
            || quantity == 0
            || prop == ActorHeldProp::None
            || !giver_root.is_finite()
            || !receiver_root.is_finite()
            || self.handoffs.iter().any(|h| {
                h.giver_id == giver_id
                    || h.receiver_id == giver_id
                    || h.giver_id == receiver_id
                    || h.receiver_id == receiver_id
            })
        {
            return;
        }
        self.handoffs.push(TwoActorHandoffState::new(
            giver_id,
            receiver_id,
            prop,
            quantity,
            giver_root.to_array(),
            receiver_root.to_array(),
        ));
    }

    pub fn step_all(&mut self, dt_s: f32) {
        for h in &mut self.handoffs {
            let _ = h.step(dt_s);
        }
        let before = self.handoffs.len();
        self.handoffs.retain(|h| !h.is_complete());
        let finished = before.saturating_sub(self.handoffs.len()) as u64;
        self.completed_count = self.completed_count.saturating_add(finished);
    }

    /// Returns `(ik_reach_weight, target_yaw_rad, held_prop_if_custodian)` for an actor in a handoff.
    pub fn actor_state(&self, stable_id: u64) -> Option<(f32, f32, Option<ActorHeldProp>)> {
        for h in &self.handoffs {
            if h.giver_id == stable_id {
                let held = (h.custody == CustodyHolder::Giver).then_some(h.prop);
                return Some((h.ik_reach_weight_giver, h.giver_yaw_rad, held));
            }
            if h.receiver_id == stable_id {
                let held = (h.custody == CustodyHolder::Receiver).then_some(h.prop);
                return Some((h.ik_reach_weight_receiver, h.receiver_yaw_rad, held));
            }
        }
        None
    }
}

/// Step live two-actor handoffs cleanly outside `shop_encounter` (`shop_performance` owns inside-shop
/// bread exchanges), synchronizing facing yaw, zero-clip stance, and exact custody prop transfer.
#[allow(clippy::type_complexity)]
fn step_two_actor_handoffs(
    time: Res<Time>,
    expedition: Option<Res<Expedition>>,
    panel: Option<Res<crate::gameplay_panel::GameplayPanelState>>,
    mut handoffs: ResMut<ActiveTwoActorHandoffs>,
    mut actors: Query<
        (
            Entity,
            &mut SimCastActor,
            &mut Transform,
            Option<&LivingResidentActorRoot>,
            Option<&Visibility>,
        ),
        (With<Cc0ProceduralRig>, Without<PlayerCastActorRoot>),
    >,
) {
    let in_shop = expedition
        .as_deref()
        .is_some_and(crate::shop_encounter::in_shop);
    let epoch = expedition
        .as_deref()
        .map_or(0, |exp| exp.view_restore_epoch);
    let demo = epoch == 0 && panel.as_deref().is_some_and(|p| p.seeded_once);
    let action = panel.as_deref().map_or(0, |p| p.actions_executed);
    let scan = handoffs.scan_due(time.elapsed_secs(), epoch, in_shop, demo, action);
    if in_shop {
        return;
    }

    let dt = time.delta_secs().clamp(1e-4, 0.1);
    // A journal click never invents a tote in ordinary play. Sample a
    // stationary, visible carrier and someone with a free hand only once
    // per interval. The explicit walkthrough can stage an example.
    if scan {
        let mut candidates = Vec::new();
        for (_, actor, tf, res, vis) in &actors {
            if !actor.is_lod0
                || vis == Some(&Visibility::Hidden)
                || !tf.translation.is_finite()
                || actor.working
                || actor.move_speed_mps > 0.14
                || !matches!(
                    actor.desired_posture,
                    ActorPosture::IdleRelaxed
                        | ActorPosture::ConverseNatural
                        | ActorPosture::CarryBag
                )
                || !matches!(
                    actor.desired_held_prop,
                    ActorHeldProp::WovenMarketTote | ActorHeldProp::None
                )
            {
                continue;
            }
            let id = res.map_or(actor.dna.seed, |r| r.0);
            candidates.push((id, tf.translation, actor.desired_held_prop));
        }

        // Bound the pair search even if the entire crowd is visible.
        const MAX_PEOPLE: usize = 48;
        if candidates.len() > MAX_PEOPLE {
            candidates
                .select_nth_unstable_by_key(MAX_PEOPLE, |c| (c.2 == ActorHeldProp::None, c.0));
            candidates.truncate(MAX_PEOPLE);
        }
        candidates.sort_unstable_by_key(|c| c.0);
        'pair: for &(id, at, prop) in &candidates {
            if prop != ActorHeldProp::WovenMarketTote && !demo {
                continue;
            }
            for &(other, point, held) in &candidates {
                if id == other || held != ActorHeldProp::None {
                    continue;
                }
                if (0.78..=1.46).contains(&at.distance(point)) && (at.y - point.y).abs() < 0.18 {
                    handoffs.begin_handoff(id, other, ActorHeldProp::WovenMarketTote, 1, at, point);
                    break 'pair;
                }
            }
        }
    }

    handoffs.step_all(dt);

    if handoffs.handoffs.is_empty() {
        return;
    }
    for (_, mut actor, mut tf, res, _) in &mut actors {
        let id = res.map_or(actor.dna.seed, |r| r.0);
        if let Some((reach_w, target_yaw, held_opt)) = handoffs.actor_state(id) {
            let dyaw = shortest_angle_delta(actor.smoothed_yaw_rad, target_yaw);
            actor.smoothed_yaw_rad += dyaw * (1.0 - (-10.0 * dt).exp());
            tf.rotation = Quat::from_rotation_y(actor.smoothed_yaw_rad);
            if reach_w > 0.05 {
                actor.desired_posture = ActorPosture::IdleRelaxed;
                actor.desired_held_prop = held_opt.unwrap_or(ActorHeldProp::None);
            }
        }
    }
}

/// Form and step `3..=5` actor [`GroupSocialCircle`]s (`PlazaCouncilHuddle`, `MarketTrioArc`,
/// `CoOpGuildCircle`) of Sculpted CC0 `v3.2` citizens grounded flush on `0.247 m` `CivicPlaza`
/// flagstones (`>= 0.45 m` torso clearance, active-speaker turn rotation, and VOR listener gaze).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn step_group_social_circles(
    mut commands: Commands,
    time: Res<Time>,
    expedition: Option<Res<Expedition>>,
    assets: Option<Res<CharacterCastAssets>>,
    civic_launch: Option<Res<CivicGroupCircleLaunch>>,
    mut groups: ResMut<ActiveGroupSocialCircles>,
    showcase_tags: Query<(Entity, &CivicGroupShowcaseActorTag)>,
    mut actors: Query<
        (
            Entity,
            &mut SimCastActor,
            &mut Transform,
            Option<&LivingResidentActorRoot>,
            Option<&CivicGroupShowcaseActorTag>,
            Option<&Visibility>,
        ),
        (With<Cc0ProceduralRig>, Without<PlayerCastActorRoot>),
    >,
) {
    let in_shop = expedition
        .as_deref()
        .is_some_and(crate::shop_encounter::in_shop);
    if in_shop {
        groups.circles.clear();
        groups.latest_frames.clear();
        groups.member_pose_by_id.clear();
        return;
    }

    let showcase_circle = civic_launch.as_deref().is_some_and(|c| c.0);
    let epoch = expedition.as_deref().map_or(0, |e| e.view_restore_epoch);
    let elapsed = time.elapsed_secs();
    let dt = time.delta_secs().clamp(1e-4, 0.1);

    // 1. When `--visit civic-group-circle` is active, ensure 5 dedicated Sculpted CC0 v3.2 LOD0
    //    citizens stand in a `PlazaCouncilHuddle` right on the open `0.247 m` CivicPlaza flagstones.
    if showcase_circle
        && let (Some(exp), Some(ca)) = (expedition.as_deref(), assets.as_deref())
        && let sandbox_world::WorldSource::Region(region) = exp.world.worldgen()
        && let Some(plaza) =
            region.first_third_place(worldgen::regional::ThirdPlaceKind::CivicPlaza)
    {
        let ro = ground(exp.render_origin);
        let center_wx = plaza.spawn_point.x as f32 - 0.45;
        let center_wz = plaza.spawn_point.y as f32 + 0.35;
        let (center_gy, _) = sandbox_world::site_cast_sim::resolve_grounded_citizen_surface_y(
            &exp.world,
            [center_wx, center_wz],
            sandbox_world::site_cast_sim::CIVIC_PLAZA_MASONRY_SLAB_Y,
            0.0,
        );
        let center_local = Vec3::new(center_wx - ro.x, center_gy, center_wz - ro.z);

        const SHOWCASE_ROSTER: [(u64, u16, &str, &str); 5] = [
            (
                20_101,
                1988,
                "Steward",
                "The Farmers Granary Co-Op dividend ballot closes at sundown.",
            ),
            (
                20_102,
                1976,
                "Architect",
                "All twenty-four hayloft ladders passed the mortise inspection.",
            ),
            (
                20_103,
                1994,
                "Baker",
                "Sixteen crates of autumn golden grain just reached the market hall.",
            ),
            (
                20_104,
                1969,
                "Merchant",
                "Freight toll relief keeps our winter pantry shelves stocked.",
            ),
            (
                20_105,
                1999,
                "Luthier",
                "Listen how clear the plaza fountain sounds before evening bell.",
            ),
        ];

        if showcase_tags.iter().count() < SHOWCASE_ROSTER.len() {
            let existing_ids: Vec<u64> = showcase_tags.iter().map(|(_, t)| t.0).collect();
            for (idx, &(sid, birth_year, role, _)) in SHOWCASE_ROSTER.iter().enumerate() {
                if existing_ids.contains(&sid) {
                    continue;
                }
                let dna = ResidentDNA::from_resident(
                    sid,
                    birth_year,
                    (idx * 2 + 1) as u8,
                    role,
                    worldgen::furnishing::InteriorUse::Domestic,
                    match idx % 3 {
                        0 => Temperament::Steady,
                        1 => Temperament::Industrious,
                        _ => Temperament::Easygoing,
                    },
                    exp.world.seed() ^ sid.wrapping_mul(0x9E37_79B9_7F4A_7C15),
                );
                let h_scale = living_height_scale(dna.seed);
                let key = format!("civic_circle_{sid}");
                commands.spawn((
                    Name::new(format!("CivicGroupCC0_{sid}")),
                    CivicGroupShowcaseActorTag(sid),
                    LivingResidentActorRoot(sid),
                    Cc0ProceduralRig,
                    SimCastActor {
                        actor_key: key.clone(),
                        archetype: archetype_for_dna(dna),
                        dna,
                        is_lod0: true,
                        desired_posture: ActorPosture::ConverseNatural,
                        active_posture: None,
                        desired_held_prop: ActorHeldProp::None,
                        working: false,
                        phase_offset_s: idx as f32 * 0.63,
                        move_speed_mps: 0.0,
                        prev_speed_mps: 0.0,
                        smoothed_yaw_rad: 0.0,
                        yaw_vel_rad_s: 0.0,
                        idle_speed_detune: actor_speed_detune(&key),
                        prev_pos: center_local,
                        wardrobe_tint: living_wardrobe_tint(dna.seed),
                        height_scale: h_scale,
                        yaw_inertial: InertialSpring1D::default(),
                        vor_head_yaw_rad: 0.0,
                        micro_acting: MicroActingDirective::default(),
                        seat_affordance: None,
                        nearby_furn_sdfs: Vec::new(),
                        sit_elapsed_s: 0.0,
                    },
                    WorldAssetRoot(ca.lod0_scene.clone()),
                    Transform::from_translation(center_local).with_scale(Vec3::splat(h_scale)),
                    Visibility::Visible,
                ));
            }
        }

        let members: Vec<GroupActorInput> = SHOWCASE_ROSTER
            .iter()
            .map(|&(sid, birth_year, _, line)| GroupActorInput {
                actor_id: sid,
                age_years: (2026_u16.saturating_sub(birth_year)).clamp(20, 80) as f32,
                utterance: line.to_string(),
            })
            .collect();
        if groups.circles.is_empty() || groups.last_rebuild_slot != Some((epoch, u64::MAX)) {
            groups.circles.clear();
            if let Some(circle) = GroupSocialCircle::new(
                GroupCircleKind::PlazaCouncilHuddle,
                center_local.to_array(),
                0.18,
                members,
            ) {
                groups.circles.push(circle);
            }
            groups.last_rebuild_slot = Some((epoch, u64::MAX));
        }
    } else {
        // Organic outdoor `3..=5` actor group social circle discovery every 6 seconds.
        let slot = (elapsed as u64) / 6;
        if groups.last_rebuild_slot != Some((epoch, slot)) {
            groups.last_rebuild_slot = Some((epoch, slot));
            groups.circles.clear();
            let mut stationary: Vec<(u64, Vec3, f32)> = Vec::new();
            for (_, actor, tf, res, _, vis) in &actors {
                if !actor.is_lod0
                    || vis == Some(&Visibility::Hidden)
                    || !tf.translation.is_finite()
                    || actor.move_speed_mps > 0.12
                    || !matches!(
                        actor.desired_posture,
                        ActorPosture::IdleRelaxed | ActorPosture::ConverseNatural
                    )
                {
                    continue;
                }
                let id = res.map_or(actor.dna.seed, |r| r.0);
                stationary.push((id, tf.translation, f32::from(actor.dna.age_years)));
            }
            stationary.sort_unstable_by_key(|s| s.0);
            if let Some(&(anchor_id, anchor_pos, anchor_age)) = stationary.first() {
                let mut cluster = vec![(anchor_id, anchor_pos, anchor_age)];
                for &(oid, opos, oage) in stationary.iter().skip(1) {
                    if opos.distance(anchor_pos) <= 3.8 && (opos.y - anchor_pos.y).abs() < 0.22 {
                        cluster.push((oid, opos, oage));
                        if cluster.len() == 5 {
                            break;
                        }
                    }
                }
                if cluster.len() >= 3 {
                    let centroid = cluster.iter().map(|c| c.1).sum::<Vec3>() / cluster.len() as f32;
                    let kind = match cluster.len() {
                        3 => GroupCircleKind::MarketTrioArc,
                        4 => GroupCircleKind::CoOpGuildCircle,
                        _ => GroupCircleKind::PlazaCouncilHuddle,
                    };
                    let inputs: Vec<GroupActorInput> = cluster
                        .iter()
                        .enumerate()
                        .map(|(i, &(cid, _, cage))| GroupActorInput {
                            actor_id: cid,
                            age_years: cage,
                            utterance: match i % 3 {
                                0 => "The co-op granary escrow balanced every single bushel.",
                                1 => "Have you seen the new timber hayloft over by the creek?",
                                _ => "Our council ballot has strong turnout across the ward.",
                            }
                            .to_string(),
                        })
                        .collect();
                    if let Some(circle) =
                        GroupSocialCircle::new(kind, centroid.to_array(), 0.0, inputs)
                    {
                        groups.circles.push(circle);
                    }
                }
            }
        }
    }

    groups.latest_frames.clear();
    groups.member_pose_by_id.clear();
    if groups.circles.is_empty() {
        return;
    }

    // Offset showcase elapsed slightly (+1.35 s) so an active speaker is mid-phrase with lively
    // jaw/lip FACS and listeners have converged VOR head/eye gaze even on early fixed captures.
    let eval_time = if showcase_circle {
        elapsed + 1.35
    } else {
        elapsed
    };
    let ActiveGroupSocialCircles {
        circles,
        latest_frames,
        member_pose_by_id,
        ..
    } = &mut *groups;
    for circle in &*circles {
        let frame = circle.evaluate_at_time(eval_time);
        for pose in &frame.actors {
            member_pose_by_id.insert(pose.actor_id, *pose);
        }
        latest_frames.push(frame);
    }

    let outdoor_ctx = expedition.as_deref().and_then(|e| {
        (e.world.active_building_plan().is_none() && e.world.player_level() == 0)
            .then(|| (&e.world, ground(e.render_origin)))
    });

    for (_, mut actor, mut tf, res, sc_tag, _) in &mut actors {
        let id = sc_tag
            .map(|t| t.0)
            .or_else(|| res.map(|r| r.0))
            .unwrap_or(actor.dna.seed);
        let Some(pose) = groups.member_pose_by_id.get(&id) else {
            continue;
        };
        let mut target_pos = Vec3::from_array(pose.world_pos);
        if let Some((world, ro)) = outdoor_ctx {
            let (wx, wz) = crate::assembly_view::crowd::nudge_off_raised_plaza_obstacle(
                world,
                ro.x + target_pos.x,
                ro.z + target_pos.z,
            );
            let (gy, walkable) = sandbox_world::site_cast_sim::resolve_grounded_citizen_surface_y(
                world,
                [wx, wz],
                target_pos.y,
                0.0,
            );
            target_pos.x = wx - ro.x;
            target_pos.z = wz - ro.z;
            target_pos.y = if walkable {
                gy
            } else {
                target_pos
                    .y
                    .max(sandbox_world::site_cast_sim::CIVIC_PLAZA_MASONRY_SLAB_Y)
            };
        }
        if sc_tag.is_some() {
            tf.translation = target_pos;
            actor.prev_pos = target_pos;
            actor.move_speed_mps = 0.0;
            actor.is_lod0 = true;
            actor.smoothed_yaw_rad = pose.body_yaw_rad;
        } else {
            let dyaw = shortest_angle_delta(actor.smoothed_yaw_rad, pose.body_yaw_rad);
            actor.smoothed_yaw_rad += dyaw * (1.0 - (-8.0 * dt).exp());
        }
        actor.vor_head_yaw_rad = pose.head_yaw_offset_rad;
        actor.desired_posture = if pose.is_active_speaker {
            ActorPosture::ConverseNatural
        } else {
            ActorPosture::IdleRelaxed
        };
        tf.rotation = Quat::from_rotation_y(actor.smoothed_yaw_rad);
    }
}

/// Step live `v53` Priority `2` (`T3`) `SeatedMultiCourseDiningSession` choreography (`2..=4` seated
/// Sculpted CC0 `v3.2` `LOD0` diners + `1` apron-wearing server carrying the course prop with
/// continuous `solve_ogc_cloth_held_prop_contact` `>= +4.0 mm` clearance, `24`-ch ARKit FACS
/// savoring & chew weights + `4`-zone micro-wrinkles, and warm amber table-pool lighting).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn step_seated_dining_choreography(
    mut commands: Commands,
    time: Res<Time>,
    expedition: Option<Res<Expedition>>,
    assets: Option<Res<CharacterCastAssets>>,
    dining_launch: Option<Res<SeatedDiningShowcaseLaunch>>,
    mut dining: ResMut<ActiveSeatedDiningState>,
    mut groups: ResMut<ActiveGroupSocialCircles>,
    dining_tags: Query<(Entity, &SeatedDiningShowcaseActorTag)>,
    table_lights: Query<Entity, With<SeatedDiningTableLightTag>>,
    mut actors: Query<
        (
            Entity,
            &mut SimCastActor,
            &mut Transform,
            Option<&SeatedDiningShowcaseActorTag>,
        ),
        (
            With<Cc0ProceduralRig>,
            Without<PlayerCastActorRoot>,
            Without<CivicGroupShowcaseActorTag>,
        ),
    >,
) {
    let showcase = dining_launch.as_deref().is_some_and(|d| d.0);
    let Some(exp) = expedition.as_deref() else {
        return;
    };
    if !showcase {
        for (ent, _) in &dining_tags {
            commands.entity(ent).try_despawn();
        }
        for ent in &table_lights {
            commands.entity(ent).try_despawn();
        }
        dining.session = None;
        dining.latest_frame = None;
        dining.synced_cycle_index = 0;
        dining.synced_course_mask = 0;
        return;
    }

    let Some(ca) = assets.as_deref() else {
        return;
    };
    let sandbox_world::WorldSource::Region(region) = exp.world.worldgen() else {
        return;
    };
    let player_pt = exp.world.player();
    let ro = ground(exp.render_origin);

    // Locate the nearest `OakAndBrassTavern` rotated interior dining table anchor.
    let Some(urb) = region
        .urban_ribbon_atlas()
        .interiors()
        .iter()
        .filter(|u| u.archetype == worldgen::RotatedInteriorArchetype::OakAndBrassTavern)
        .min_by_key(|u| {
            let dx = (u.frame.obb.center[0] - f64::from(player_pt.x)).round() as i64;
            let dz = (u.frame.obb.center[1] - f64::from(player_pt.y)).round() as i64;
            dx * dx + dz * dz
        })
    else {
        return;
    };

    let cols = urb.grid_cols.max(1);
    let rows = urb.grid_rows.max(1);
    let dining_cell = urb
        .cells
        .iter()
        .filter(|c| {
            c.passable
                && matches!(
                    c.room,
                    worldgen::RoomKind::Retail | worldgen::RoomKind::Living
                )
                && c.local_x > 0
                && c.local_x + 1 < cols
                && c.local_z > 0
                && c.local_z + 1 < rows
        })
        .min_by(|a, b| {
            let da = (a.local_x as f32 - cols as f32 * 0.5).powi(2)
                + (a.local_z as f32 - rows as f32 * 0.5).powi(2);
            let db = (b.local_x as f32 - cols as f32 * 0.5).powi(2)
                + (b.local_z as f32 - rows as f32 * 0.5).powi(2);
            da.total_cmp(&db)
        });
    let (twx, twz) = dining_cell
        .map(|c| (c.world_center[0], c.world_center[1]))
        .unwrap_or((urb.frame.obb.center[0], urb.frame.obb.center[1]));
    let ro_pt = exp.render_origin;
    let phx = urb.frame.obb.half_extents[0] + 0.5;
    let phz = urb.frame.obb.half_extents[1] + 0.5;
    let mut max_ty = f32::NEG_INFINITY;
    for gz in 0..=4 {
        let fz = -phz + (gz as f64 / 4.0) * (2.0 * phz);
        for gx in 0..=4 {
            let fx = -phx + (gx as f64 / 4.0) * (2.0 * phx);
            let wpt = urb.frame.local_to_world([fx, fz]);
            let ty = crate::assembly_view::terrain_y(
                &exp.world,
                ro_pt,
                (wpt[0] - f64::from(ro_pt.x)) as f32,
                (wpt[1] - f64::from(ro_pt.y)) as f32,
            );
            max_ty = max_ty.max(ty);
        }
    }
    if !max_ty.is_finite() {
        max_ty = crate::assembly_view::terrain_y(
            &exp.world,
            ro_pt,
            (twx - f64::from(ro_pt.x)) as f32,
            (twz - f64::from(ro_pt.y)) as f32,
        );
    }
    let floor_y = max_ty + 0.37;
    let table_local = Vec3::new(twx as f32 - ro.x, floor_y, twz as f32 - ro.z);
    dining.table_world_center = table_local;

    let epoch = exp.view_restore_epoch;
    const DINER_ROSTER: [(u64, u16, &str); 4] = [
        (53_101, 1986, "Luthier"),
        (53_102, 1979, "Architect"),
        (53_103, 1993, "Merchant"),
        (53_104, 1968, "Archivist"),
    ];
    const SERVER_ACTOR_ID: u64 = 53_199;

    if dining.session.is_none() || dining.last_epoch != Some(epoch) {
        let inputs: Vec<DinerSeatInput> = DINER_ROSTER
            .iter()
            .map(|&(aid, by, _)| DinerSeatInput {
                actor_id: aid,
                age_years: (2026_u16.saturating_sub(by)).clamp(22, 78) as f32,
                initial_satiety: 34,
                initial_morale: 64,
                wallet_cents: 12_500,
            })
            .collect();
        dining.session = SeatedMultiCourseDiningSession::new(
            DiningVenueKind::OakAndBrassTavern,
            SERVER_ACTOR_ID,
            table_local.to_array(),
            -(urb.frame.obb.angle_rad as f32),
            inputs,
        );
        dining.synced_cycle_index = 0;
        dining.synced_course_mask = 0;
        dining.last_epoch = Some(epoch);
    }

    let Some(session) = dining.session.as_ref() else {
        return;
    };

    // Warm golden pendant & hearth table-pool light directly illuminating the 4-course tableware.
    if table_lights.is_empty() {
        commands.spawn((
            Name::new("SeatedDiningWarmTablePoolLight"),
            SeatedDiningTableLightTag,
            PointLight {
                color: Color::srgb(1.0, 0.82, 0.56),
                intensity: 4_800.0,
                range: 10.5,
                radius: 0.18,
                ..default()
            },
            Transform::from_translation(table_local + Vec3::Y * 1.95),
        ));
    }

    let tbl_rot = Quat::from_rotation_y(-(urb.frame.obb.angle_rad as f32));
    // Exact 2x2 long-side chair slots matching `non_grid.rs:4168-4172` (`cz_s = ±0.74`, `back_z = ±0.92`;
    // `±0.66` centers pelvis on seat pad with `+5 cm` clear gap in front of backrest inner face `0.89 m`).
    let chair_slots: [(f32, f32, Vec3); 4] = [
        (-0.48, -0.66, Vec3::Z),
        (0.48, -0.66, Vec3::Z),
        (-0.48, 0.66, Vec3::NEG_Z),
        (0.48, 0.66, Vec3::NEG_Z),
    ];

    // Spawn 4 seated Sculpted CC0 v3.2 LOD0 diners + 1 apron-wearing server (`0` HM08!).
    if dining_tags.iter().count() < 5 {
        let existing: Vec<u64> = dining_tags.iter().map(|(_, t)| t.0).collect();
        for (idx, &(aid, birth_year, role)) in DINER_ROSTER.iter().enumerate() {
            if existing.contains(&aid) {
                continue;
            }
            let (cx_s, cz_s, local_fwd) = chair_slots[idx];
            let seat_ground = table_local + tbl_rot * Vec3::new(cx_s, 0.0, cz_s);
            let fwd_w = tbl_rot * local_fwd;
            let bevy_yaw = fwd_w.x.atan2(fwd_w.z);
            let dna = ResidentDNA::from_resident(
                aid,
                birth_year,
                (idx * 3 + 2) as u8,
                role,
                worldgen::furnishing::InteriorUse::Catering,
                Temperament::Easygoing,
                exp.world.seed() ^ aid.wrapping_mul(0x9E37_79B9_7F4A_7C15),
            );
            let h_scale = living_height_scale(dna.seed);
            let key = format!("dining_diner_{aid}");
            commands.spawn((
                Name::new(format!("SeatedDinerCC0_{aid}")),
                SeatedDiningShowcaseActorTag(aid),
                LivingResidentActorRoot(aid),
                Cc0ProceduralRig,
                SimCastActor {
                    actor_key: key.clone(),
                    archetype: archetype_for_dna(dna),
                    dna,
                    is_lod0: true,
                    desired_posture: ActorPosture::SitTable,
                    active_posture: None,
                    desired_held_prop: ActorHeldProp::WoodenTastingSpoon,
                    working: false,
                    phase_offset_s: idx as f32 * 0.41,
                    move_speed_mps: 0.0,
                    prev_speed_mps: 0.0,
                    smoothed_yaw_rad: bevy_yaw,
                    yaw_vel_rad_s: 0.0,
                    idle_speed_detune: actor_speed_detune(&key),
                    prev_pos: seat_ground,
                    wardrobe_tint: living_wardrobe_tint(dna.seed),
                    height_scale: h_scale,
                    yaw_inertial: InertialSpring1D::default(),
                    vor_head_yaw_rad: 0.0,
                    micro_acting: MicroActingDirective::default(),
                    seat_affordance: None,
                    nearby_furn_sdfs: Vec::new(),
                    sit_elapsed_s: 4.0,
                },
                WorldAssetRoot(ca.lod0_scene.clone()),
                Transform::from_translation(seat_ground)
                    .with_rotation(Quat::from_rotation_y(bevy_yaw))
                    .with_scale(Vec3::splat(h_scale)),
                Visibility::Visible,
            ));
        }
        if !existing.contains(&SERVER_ACTOR_ID) {
            let mut server_dna = ResidentDNA::from_resident(
                SERVER_ACTOR_ID,
                1991,
                4,
                "Cook",
                worldgen::furnishing::InteriorUse::Catering,
                Temperament::Industrious,
                exp.world.seed() ^ SERVER_ACTOR_ID,
            );
            server_dna.flags |= DNA_FLAG_WORK_APRON;
            let h_scale = living_height_scale(server_dna.seed);
            let key = format!("dining_server_{SERVER_ACTOR_ID}");
            commands.spawn((
                Name::new("SeatedDiningServerCC0_Apron"),
                SeatedDiningShowcaseActorTag(SERVER_ACTOR_ID),
                LivingResidentActorRoot(SERVER_ACTOR_ID),
                Cc0ProceduralRig,
                SimCastActor {
                    actor_key: key.clone(),
                    archetype: archetype_for_dna(server_dna),
                    dna: server_dna,
                    is_lod0: true,
                    desired_posture: ActorPosture::WorkTending,
                    active_posture: None,
                    desired_held_prop: ActorHeldProp::CastIronSkillet,
                    working: true,
                    phase_offset_s: 0.19,
                    move_speed_mps: 0.0,
                    prev_speed_mps: 0.0,
                    smoothed_yaw_rad: 0.0,
                    yaw_vel_rad_s: 0.0,
                    idle_speed_detune: actor_speed_detune(&key),
                    prev_pos: table_local,
                    wardrobe_tint: living_wardrobe_tint(server_dna.seed),
                    height_scale: h_scale,
                    yaw_inertial: InertialSpring1D::default(),
                    vor_head_yaw_rad: 0.0,
                    micro_acting: MicroActingDirective::default(),
                    seat_affordance: None,
                    nearby_furn_sdfs: Vec::new(),
                    sit_elapsed_s: 0.0,
                },
                WorldAssetRoot(ca.lod0_scene.clone()),
                Transform::from_translation(table_local).with_scale(Vec3::splat(h_scale)),
                Visibility::Visible,
            ));
        }
    }

    // Evaluate choreography frame (+2.25 s offset so arrival captures active table service & utensils).
    let raw_elapsed = (time.elapsed_secs() + 2.25).max(0.0);
    let cycle_dur = session.total_duration_s.max(1.0);
    let cycle_index = (raw_elapsed / cycle_dur).floor() as u32;
    let t_eval = raw_elapsed % cycle_dur;
    let frame = session.evaluate_at_time(t_eval);
    let session_snapshot = session.clone();

    // Solve live OGC cloth-to-held-prop contact on the server's apron (`>= +4.0 mm` clearance, `0` pokes).
    let contact_prop = frame
        .server_held_prop
        .unwrap_or_else(|| frame.course.served_prop());
    let body_caps = [
        CapsuleSdf {
            a: ZVec3::new(0.0, 0.0, 0.86),
            b: ZVec3::new(0.0, 0.0, 1.38),
            radius: 0.145,
        },
        CapsuleSdf {
            a: ZVec3::new(0.0, 0.0, 0.56),
            b: ZVec3::new(0.0, 0.0, 0.86),
            radius: 0.152,
        },
    ];
    let forearm_caps = [
        CapsuleSdf {
            a: ZVec3::new(-0.22, -0.06, 1.08),
            b: ZVec3::new(-0.14, -0.26, 0.96),
            radius: 0.042,
        },
        CapsuleSdf {
            a: ZVec3::new(0.22, -0.06, 1.08),
            b: ZVec3::new(0.14, -0.26, 0.96),
            radius: 0.042,
        },
    ];
    let apron_rest: [ZVec3; 8] = std::array::from_fn(|idx| {
        let row = idx / 4;
        let col = idx % 4;
        ZVec3::new(-0.12 + col as f32 * 0.08, -0.154, 0.72 + row as f32 * 0.14)
    });
    let mut apron_verts = apron_rest.to_vec();
    let mut apron_vels = vec![ZVec3::ZERO; apron_rest.len()];
    let bubbles = vec![0.035_f32; apron_rest.len()];
    let hand_prev = ZVec3::new(0.0, -0.42, 0.98);
    let hand_cur = ZVec3::new(0.01, -0.29, 0.98);
    let prop_cap =
        HeldPropClothCapsule::from_hand_sweep(contact_prop, hand_prev, hand_cur, ZVec3::X);
    let ogc_rep = solve_ogc_cloth_held_prop_contact(
        &mut apron_verts,
        &mut apron_vels,
        &apron_rest,
        &bubbles,
        &body_caps,
        &forearm_caps,
        &[prop_cap],
        time.delta_secs().clamp(1.0 / 120.0, 1.0 / 30.0),
    );
    let apron_clr = ogc_rep.min_cloth_to_prop_clearance_m;
    let apron_body_pen = ogc_rep.body_inward_penetrations;

    // Apply per-frame seated diner postures, utensil hand props & 24-ch ARKit FACS savoring + server motion.
    for (ent, mut actor, mut tf, d_tag) in &mut actors {
        let Some(SeatedDiningShowcaseActorTag(aid)) = d_tag.copied() else {
            // Clamp any ambient non-showcase actor inside `urb.frame` onto `floor_y` so zero sunken heads poke through the raised tavern floor.
            let awx = f64::from(tf.translation.x + ro.x);
            let awz = f64::from(tf.translation.z + ro.z);
            let aloc = urb.frame.world_to_local([awx, awz]);
            if aloc[0].abs() <= urb.frame.obb.half_extents[0] + 1.2
                && aloc[1].abs() <= urb.frame.obb.half_extents[1] + 1.2
                && tf.translation.y < floor_y - 0.02
            {
                tf.translation.y = floor_y;
                actor.prev_pos.y = floor_y;
            }
            continue;
        };
        if aid == SERVER_ACTOR_ID {
            let sp_raw = Vec3::from_array(frame.server_xyz);
            let sp = Vec3::new(sp_raw.x, floor_y, sp_raw.z);
            let moved = sp.distance(actor.prev_pos) / time.delta_secs().max(1.0 / 60.0);
            let to_tbl = table_local - sp;
            let srv_yaw = if to_tbl.x.abs() + to_tbl.z.abs() > 0.05 {
                to_tbl.x.atan2(to_tbl.z)
            } else {
                let fw = tbl_rot * Vec3::NEG_X;
                fw.x.atan2(fw.z)
            };
            actor.prev_pos = sp;
            actor.move_speed_mps = moved.clamp(0.0, 1.35);
            actor.smoothed_yaw_rad = srv_yaw;
            actor.is_lod0 = true;
            actor.working = true;
            actor.desired_posture = if moved > 0.14 {
                ActorPosture::WalkNatural
            } else {
                ActorPosture::WorkTending
            };
            actor.desired_held_prop = match frame.server_held_prop {
                Some(HeldPropContactKind::CopperSoupTureen) => ActorHeldProp::CastIronSkillet,
                Some(HeldPropContactKind::AmberCarafe) => ActorHeldProp::EspressoCup,
                Some(_) => ActorHeldProp::WovenMarketTote,
                None => ActorHeldProp::None,
            };
            tf.translation = sp;
            tf.rotation = Quat::from_rotation_y(srv_yaw);
            continue;
        }
        if let Some((idx, d_pose)) = frame
            .diners
            .iter()
            .enumerate()
            .find(|(_, d)| d.actor_id == aid)
        {
            let (cx_s, cz_s, local_fwd) = chair_slots[idx];
            let seat_ground = table_local + tbl_rot * Vec3::new(cx_s, 0.0, cz_s);
            let fwd_w = tbl_rot * local_fwd;
            let bevy_yaw = fwd_w.x.atan2(fwd_w.z);
            actor.is_lod0 = true;
            actor.desired_posture = ActorPosture::SitTable;
            actor.move_speed_mps = 0.0;
            actor.sit_elapsed_s = 6.0;
            actor.smoothed_yaw_rad = bevy_yaw;
            actor.desired_held_prop = match d_pose.utensil {
                sandbox_world::UtensilGripKind::CeramicTeacup => ActorHeldProp::EspressoCup,
                _ => ActorHeldProp::WoodenTastingSpoon,
            };
            actor.micro_acting.facs_24 = d_pose.facs_24;
            groups
                .micro_wrinkles_by_actor
                .insert(ent, d_pose.micro_wrinkle_zones_4);
            tf.translation = seat_ground;
            tf.rotation = Quat::from_rotation_y(bevy_yaw);
        }
    }
    dining.latest_apron_prop_clearance_m = apron_clr;
    dining.latest_apron_body_penetrations = apron_body_pen;
    queue_completed_dining_courses(&mut dining, &session_snapshot, cycle_index, &frame);
    dining.latest_frame = Some(frame);
}

/// Build an item- and cent-conserved [`DiningServiceLedger`] delta for a single completed course
/// of `session` so live seated dining accumulates directly into `Sandbox::dining_ledger`.
pub(crate) fn build_course_ledger_delta(
    session: &SeatedMultiCourseDiningSession,
    course: DiningCourseStage,
) -> DiningServiceLedger {
    let n = session.seats.len();
    let bites = u32::from(course.bites_per_portion()).saturating_mul(n as u32);
    let till = course.price_cents_per_portion().saturating_mul(n as i64);
    let mut cum_sat: u8 = 0;
    let mut cum_mor: u8 = 0;
    for stage in DiningCourseStage::ALL {
        let (ds, dm) = stage.satiety_morale_gain();
        cum_sat = cum_sat.saturating_add(ds);
        cum_mor = cum_mor.saturating_add(dm);
        if stage == course {
            break;
        }
    }
    let diner_satiety = session
        .diner_inputs
        .iter()
        .map(|d| d.initial_satiety.saturating_add(cum_sat).min(100))
        .collect();
    let diner_morale = session
        .diner_inputs
        .iter()
        .map(|d| d.initial_morale.saturating_add(cum_mor).min(100))
        .collect();
    DiningServiceLedger {
        kitchen_bite_units_provisioned: bites,
        kitchen_bite_units_remaining: 0,
        table_bite_units: 0,
        consumed_bite_units: bites,
        portions_served: n as u32,
        cents_seeded_total: till,
        diner_wallet_cents: vec![0; n],
        host_till_cents: till,
        diner_satiety,
        diner_morale,
    }
}

/// Queue any newly completed courses from `frame` into `dining.pending_ledger_deltas` without
/// double-counting across frames or cycles.
pub(crate) fn queue_completed_dining_courses(
    dining: &mut ActiveSeatedDiningState,
    session: &SeatedMultiCourseDiningSession,
    cycle_index: u32,
    frame: &DiningChoreographyFrame,
) -> u32 {
    let mut queued = 0_u32;
    if cycle_index > dining.synced_cycle_index {
        for course in DiningCourseStage::ALL {
            let bit = 1_u8 << course.index();
            if dining.synced_course_mask & bit == 0 {
                dining
                    .pending_ledger_deltas
                    .push(build_course_ledger_delta(session, course));
                dining.synced_course_mask |= bit;
                queued = queued.saturating_add(1);
            }
        }
        dining.synced_cycle_index = cycle_index;
        dining.synced_course_mask = 0;
    }
    let active_idx = frame.course.index();
    let active_done = matches!(
        frame.phase,
        DiningServicePhase::Savoring
            | DiningServicePhase::ClearingPlates
            | DiningServicePhase::Complete
    );
    for course in DiningCourseStage::ALL {
        let idx = course.index();
        let finished = idx < active_idx || (idx == active_idx && active_done);
        let bit = 1_u8 << idx;
        if finished && dining.synced_course_mask & bit == 0 {
            dining
                .pending_ledger_deltas
                .push(build_course_ledger_delta(session, course));
            dining.synced_course_mask |= bit;
            queued = queued.saturating_add(1);
        }
    }
    queued
}

/// Flush all pending completed dining courses from `ActiveSeatedDiningState` into
/// `Sandbox::dining_ledger` while preserving exact item & integer-cent conservation.
pub fn flush_seated_dining_to_sandbox(
    dining: &mut ActiveSeatedDiningState,
    world: &mut sandbox_world::Sandbox,
) -> u32 {
    let mut applied = 0_u32;
    for delta in dining.pending_ledger_deltas.drain(..) {
        world.dining_ledger_mut().accumulate_service_report(&delta);
        dining.synced_courses_total = dining.synced_courses_total.saturating_add(1);
        applied = applied.saturating_add(1);
    }
    applied
}

fn sync_seated_dining_ledger_to_sandbox(
    mut dining: ResMut<ActiveSeatedDiningState>,
    mut expedition: ResMut<Expedition>,
) {
    if dining.pending_ledger_deltas.is_empty() {
        return;
    }
    flush_seated_dining_to_sandbox(&mut dining, &mut expedition.world);
}

// Cache the current utterance once for the cast. Iteration order and
// distance from the camera never determine who says this line.
#[derive(Default)]
struct Speaking {
    id: Option<u64>,
    line: String,
    began: f32,
    elapsed: f32,
    frames: Vec<VisemeFrame>,
    ambient: Vec<VisemeFrame>,
}

impl Speaking {
    fn hear(&mut self, now: f32, current: Option<(u64, &str, Option<f32>)>) {
        let Some((id, text, age)) = current else {
            self.id = None;
            self.line.clear();
            self.frames.clear();
            return;
        };
        if self.id != Some(id) || self.line != text {
            self.id = Some(id);
            self.line.clear();
            self.line.push_str(text);
            self.began = now;
            self.frames = parse_utterance_viseme_timeline(text);
        }
        self.elapsed = age.unwrap_or_else(|| (now - self.began).max(0.));
    }

    fn face(
        &mut self,
        id: u64,
        base: MicroActingDirective,
        ambient: Option<f32>,
    ) -> MicroActingDirective {
        if self.id == Some(id) {
            return blend_viseme_timeline(base, &self.frames, self.elapsed);
        }
        if self.id.is_none()
            && let Some(phase) = ambient
        {
            if self.ambient.is_empty() {
                self.ambient = parse_utterance_viseme_timeline(
                    "Good morning, the plaza market is lively today.",
                );
            }
            return blend_viseme_timeline(base, &self.ambient, phase);
        }
        base
    }
}

/// Resource bridging `SlmEndpointConfig` to `sandbox_world::ai::social_acting::SlmMicroActAdapter`.
#[derive(Resource)]
pub struct SocialActingBridge {
    adapter: SlmMicroActAdapter,
    configured_url: Option<String>,
    attention: HashMap<Entity, crate::character_gaze::Attention>,
}

impl Default for SocialActingBridge {
    fn default() -> Self {
        Self {
            adapter: SlmMicroActAdapter::new(None),
            configured_url: None,
            attention: HashMap::new(),
        }
    }
}

/// Spawn a crowd `LOD0` (`72`-joint) or `LOD1` (`38`-joint) CC0 character driven by `ResidentDNA`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_crowd_cc0_actor(
    commands: &mut Commands,
    assets: &CharacterCastAssets,
    id: u64,
    dna: ResidentDNA,
    is_lod0: bool,
    world_pos: Vec3,
    yaw_rad: f32,
    posture: ActorPosture,
    phase_offset_s: f32,
) -> Entity {
    let key = format!("crowd_{id}");
    let detune = actor_speed_detune(&key);
    let archetype = archetype_for_dna(dna);
    let h_scale = living_height_scale(dna.seed);
    let rig_lod = if is_lod0 {
        Cc0RigLod::Lod0
    } else if world_pos.length_squared() > CC0_LOD2_MIN_DISTANCE_M * CC0_LOD2_MIN_DISTANCE_M {
        Cc0RigLod::Lod2
    } else {
        Cc0RigLod::Lod1
    };
    let scene = assets.cc0_scene_for_lod(rig_lod);
    let mut ent_cmd = commands.spawn((
        Name::new(format!("CrowdCC0_{id}")),
        CrowdCc0ActorTag,
        Cc0ProceduralRig,
        SimCastActor {
            actor_key: key,
            archetype,
            dna,
            is_lod0,
            desired_posture: posture,
            active_posture: None,
            desired_held_prop: ActorHeldProp::from_posture(posture),
            working: false,
            phase_offset_s,
            move_speed_mps: if posture.is_locomotion() {
                dna_natural_walk_speed_mps(dna)
            } else {
                0.0
            },
            prev_speed_mps: 0.0,
            smoothed_yaw_rad: yaw_rad,
            yaw_vel_rad_s: 0.0,
            idle_speed_detune: detune,
            prev_pos: world_pos,
            wardrobe_tint: living_wardrobe_tint(dna.seed),
            height_scale: h_scale,
            yaw_inertial: InertialSpring1D::default(),
            vor_head_yaw_rad: 0.0,
            micro_acting: MicroActingDirective::default(),
            seat_affordance: None,
            nearby_furn_sdfs: Vec::new(),
            sit_elapsed_s: 0.0,
        },
        WorldAssetRoot(scene),
        Transform::from_translation(world_pos)
            .with_rotation(Quat::from_rotation_y(yaw_rad))
            .with_scale(Vec3::splat(h_scale)),
        Visibility::Visible,
    ));
    if rig_lod == Cc0RigLod::Lod2 {
        ent_cmd.insert(Cc0Lod2Rig);
    }
    ent_cmd.id()
}

pub(crate) fn update_crowd_cc0_actor(
    actor: &mut SimCastActor,
    tf: &mut Transform,
    world_pos: Vec3,
    yaw_rad: f32,
    posture: ActorPosture,
    move_speed_mps: f32,
    held_prop: ActorHeldProp,
) {
    actor.prev_speed_mps = actor.move_speed_mps;
    actor.move_speed_mps = move_speed_mps;
    actor.smoothed_yaw_rad = yaw_rad;
    actor.desired_posture = posture;
    actor.desired_held_prop = held_prop;
    actor.prev_pos = world_pos;
    tf.translation = world_pos;
    tf.rotation = Quat::from_rotation_y(yaw_rad);
}

/// Ensure character mesh has MikkTSpace tangents so baked tangent-space normals shade cleanly.
pub fn ensure_character_tangents(mesh: &mut Mesh) -> bool {
    if mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_none() && mesh.generate_tangents().is_ok() {
        return true;
    }
    false
}

/// Retract concealed MakeHuman HM08 interior foot/toe vertices (`y < 0.056 m`, fully enclosed
/// inside `BootsMesh` `y = 0.000..0.082 m` & `TrousersMesh` `y >= 0.052 m`) smoothly toward each
/// foot's interior midfoot centerline so sculpted `L_Toe`/`R_Toe`-skinned big toes never poke
/// `1–2 mm` through curved leather standing shoe caps in any posture, while preserving exact
/// `+2.00 mm` grounded `BootsMesh` sole contact and C0 continuity above `y = 0.056 m`.
pub fn tuck_hm08_concealed_foot_vertices(mesh: &mut Mesh) -> usize {
    const FOOT_TUCK_CEILING_Y: f32 = 0.056;
    const BLEND_SPAN_Y: f32 = 0.024;
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    else {
        return 0;
    };

    let mut left_sum = [0.0_f32; 2];
    let mut left_n = 0_u32;
    let mut right_sum = [0.0_f32; 2];
    let mut right_n = 0_u32;
    for p in positions.iter() {
        if p[1] < FOOT_TUCK_CEILING_Y {
            if p[0] >= 0.0 {
                left_sum[0] += p[0];
                left_sum[1] += p[2];
                left_n += 1;
            } else {
                right_sum[0] += p[0];
                right_sum[1] += p[2];
                right_n += 1;
            }
        }
    }
    if left_n == 0 && right_n == 0 {
        return 0;
    }
    let left_center = if left_n > 0 {
        [left_sum[0] / left_n as f32, left_sum[1] / left_n as f32]
    } else {
        [0.18, -0.02]
    };
    let right_center = if right_n > 0 {
        [right_sum[0] / right_n as f32, right_sum[1] / right_n as f32]
    } else {
        [-0.18, -0.02]
    };

    let mut tucked = 0usize;
    for p in positions.iter_mut() {
        if p[1] < FOOT_TUCK_CEILING_Y {
            let t = ((FOOT_TUCK_CEILING_Y - p[1]) / BLEND_SPAN_Y).clamp(0.0, 1.0);
            let [cx, cz] = if p[0] >= 0.0 {
                left_center
            } else {
                right_center
            };
            // Pull medial/lateral toe breadth inward and retract forefoot behind the leather toe cap.
            p[0] = cx + (p[0] - cx) * (1.0 - 0.48 * t);
            let target_z = cz - 0.018;
            p[2] = target_z + (p[2] - target_z) * (1.0 - 0.42 * t);
            p[1] += (0.024 - p[1]) * (0.35 * t);
            tucked += 1;
        }
    }
    tucked
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum V35MaterialSlot {
    Skin,
    Eye,
    HairCards,
    ScalpCap,
    Boots,
    Garment,
}

pub(crate) fn is_hm08_skin_mesh_name(name: &str) -> bool {
    classify_v35_mesh_slot(name) == V35MaterialSlot::Skin && !name.contains("CC0Human")
}

pub(crate) fn classify_v35_mesh_slot(name: &str) -> V35MaterialSlot {
    if name.contains("Body") {
        V35MaterialSlot::Skin
    } else if name.contains("Eyes") {
        V35MaterialSlot::Eye
    } else if name.contains("HairCards") || name.starts_with("hair_") {
        V35MaterialSlot::HairCards
    } else if name.contains("ScalpCap") {
        V35MaterialSlot::ScalpCap
    } else if name.contains("Boots") || name.contains("Belt") || name.starts_with("shoe_") {
        V35MaterialSlot::Boots
    } else {
        V35MaterialSlot::Garment
    }
}

fn find_actor_ancestor(
    start: Entity,
    parents: &Query<&ChildOf>,
    actors: &Query<&SimCastActor>,
) -> Option<Entity> {
    let mut cur = start;
    for _ in 0..20 {
        if actors.contains(cur) {
            return Some(cur);
        }
        if let Ok(child_of) = parents.get(cur) {
            cur = child_of.parent();
        } else {
            break;
        }
    }
    None
}

fn find_actor_ancestor_any(
    start: Entity,
    parents: &Query<&ChildOf>,
    cc0_rigs: &Query<(), With<Cc0ProceduralRig>>,
) -> Option<Entity> {
    let mut cur = start;
    for _ in 0..20 {
        if cc0_rigs.contains(cur) {
            return Some(cur);
        }
        if let Ok(child_of) = parents.get(cur) {
            cur = child_of.parent();
        } else {
            break;
        }
    }
    None
}

fn init_character_cast_assets(
    mut commands: Commands,
    server: Res<AssetServer>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let bundle = CharacterCastAssets::load(&server, &mut graphs, &mut meshes, &mut materials);
    commands.insert_resource(bundle);
}

// ============================================================================
// `FurnAffordanceSDF` -> `zeroclip_v14::WholeSceneChairTableSDF` Coupling
// ============================================================================

fn build_zeroclip_scene_from_affordances(
    seat: Option<&FurnAffordanceSDF>,
    nearby: &[FurnAffordanceSDF],
) -> WholeSceneChairTableSDF {
    let mut scene = WholeSceneChairTableSDF::default();
    let push_prim = |prim: &FurnPrimitive, target: &mut Vec<FurnObstacle>| match *prim {
        FurnPrimitive::Capsule { a, b, radius } => {
            target.push(FurnObstacle::Capsule(CapsuleSdf {
                a: sandbox_world::zeroclip_v14::Vec3::from_y_up(a),
                b: sandbox_world::zeroclip_v14::Vec3::from_y_up(b),
                radius,
            }));
        }
        FurnPrimitive::Cylinder {
            center_xz,
            y_min,
            y_max,
            radius,
        } => {
            target.push(FurnObstacle::Cylinder(CylinderObstacle {
                center_xy: center_xz,
                z_min: y_min,
                z_max: y_max,
                radius,
            }));
        }
        FurnPrimitive::TorusRing {
            center,
            major_r,
            minor_r,
        } => {
            target.push(FurnObstacle::TorusRing(TorusRingObstacle {
                center: sandbox_world::zeroclip_v14::Vec3::from_y_up(center),
                major_r,
                minor_r,
            }));
        }
    };

    if let Some(s) = seat {
        scene.seat_surface_z = s.seat_surface_y;
        for (idx, p) in s.obstacles.iter().enumerate() {
            if let FurnPrimitive::Cylinder { y_max, .. } = *p {
                scene.seat_obstacle_indices.push(idx);
                scene.seat_surface_z = y_max;
            }
            push_prim(p, &mut scene.chair_obstacles);
        }
    }
    for n in nearby {
        let target = if matches!(
            n.kind,
            FurnKind::Chair | FurnKind::DiningChair | FurnKind::Barstool | FurnKind::TransitSeat
        ) {
            &mut scene.chair_obstacles
        } else {
            if n.kind == FurnKind::CafeTable || n.kind == FurnKind::Desk {
                scene.table_surface_z = scene.table_surface_z.max(0.745);
            }
            &mut scene.table_obstacles
        };
        for p in &n.obstacles {
            push_prim(p, target);
        }
    }
    scene
}

/// Extract the home XZ anchor of a seat [`FurnAffordanceSDF`] from its seat cylinder or leg centroid.
pub fn furn_seat_center_xz(seat: &FurnAffordanceSDF) -> Option<[f32; 2]> {
    for prim in &seat.obstacles {
        if let FurnPrimitive::Cylinder { center_xz, .. } = *prim {
            return Some(center_xz);
        }
    }
    let mut sum_x = 0.0_f32;
    let mut sum_z = 0.0_f32;
    let mut count = 0_u32;
    for prim in &seat.obstacles {
        match *prim {
            FurnPrimitive::Capsule { a, b, .. } => {
                sum_x += (a[0] + b[0]) * 0.5;
                sum_z += (a[2] + b[2]) * 0.5;
                count += 1;
            }
            FurnPrimitive::TorusRing { center, .. } => {
                sum_x += center[0];
                sum_z += center[2];
                count += 1;
            }
            FurnPrimitive::Cylinder { center_xz, .. } => {
                return Some(center_xz);
            }
        }
    }
    (count > 0).then(|| [sum_x / count as f32, sum_z / count as f32])
}

fn translate_pulled_seat_affordances(
    pulled_chair_xy: Option<[f32; 2]>,
    fallback_pos: Vec3,
    seat_sdf: &mut Option<FurnAffordanceSDF>,
    nearby_sdfs: &mut [FurnAffordanceSDF],
) -> Option<([f32; 2], [f32; 2])> {
    let chair_xy = pulled_chair_xy?;
    let home_xy = seat_sdf
        .as_ref()
        .and_then(furn_seat_center_xz)
        .unwrap_or([fallback_pos.x, fallback_pos.z]);
    let dx = chair_xy[0] - home_xy[0];
    let dz = chair_xy[1] - home_xy[1];
    if dx.abs() > 1e-5 || dz.abs() > 1e-5 {
        if let Some(seat) = seat_sdf.take() {
            *seat_sdf = Some(seat.translated([dx, 0.0, dz]));
        }
        for furn in nearby_sdfs.iter_mut() {
            if matches!(
                furn.kind,
                FurnKind::Chair
                    | FurnKind::DiningChair
                    | FurnKind::Barstool
                    | FurnKind::TransitSeat
            ) && let Some(c) = furn_seat_center_xz(furn)
                && (c[0] - home_xy[0]).hypot(c[1] - home_xy[1]) < 0.25
            {
                let moved = furn.clone().translated([dx, 0.0, dz]);
                *furn = moved;
            }
        }
    }
    Some((home_xy, chair_xy))
}

/// Project seated left (`side_sign = -1.0`) or right (`+1.0`) thigh lateral splay (`rad`) via
/// `zeroclip_v14::project_foot_clear_of_chair_and_table` in rotated world XZ at actual storey `y`.
pub fn project_seated_thigh_splay_rad(actor: &SimCastActor, side_sign: f32) -> f32 {
    let default_splay = if side_sign < 0.0 {
        -0.06
    } else if actor.seat_affordance.is_some() {
        0.06
    } else {
        0.04
    };
    if actor.seat_affordance.is_none() && actor.nearby_furn_sdfs.is_empty() {
        return default_splay;
    }

    let scene = build_zeroclip_scene_from_affordances(
        actor.seat_affordance.as_ref(),
        &actor.nearby_furn_sdfs,
    );
    let (sy, cy) = actor.smoothed_yaw_rad.sin_cos();
    let local_x = side_sign * 0.11;
    let local_z = 0.34;
    let foot_wx = actor.prev_pos.x + local_x * cy + local_z * sy;
    let foot_wz = actor.prev_pos.z - local_x * sy + local_z * cy;
    let floor_ankle_z = actor.prev_pos.y + 0.08;

    let (proj, _) = project_foot_clear_of_chair_and_table(
        sandbox_world::zeroclip_v14::Vec3::new(foot_wx, foot_wz, floor_ankle_z),
        sandbox_world::zeroclip_v14::Vec3::new(sy, cy, 0.0),
        &scene,
        0.055,
        0.050,
        0.014,
        4,
    );
    let local_lateral_delta = (proj.x - foot_wx) * cy + (proj.y - foot_wz) * (-sy);
    (local_lateral_delta * 0.6 + default_splay * 0.35).clamp(-0.18, 0.18)
}

/// Apply `t = 0.0 s` hip approach-corridor steering + ergonomic chair pull-back/tuck-in (`zeroclip_v14`)
/// around any active `FurnAffordanceSDF`s so actors never graze table skirts or chair legs.
pub fn apply_furn_affordance_hip_and_chair_zeroclip(
    desired_pos: Vec3,
    yaw_rad: f32,
    posture: ActorPosture,
    sit_elapsed_s: f32,
    seat_affordance: Option<&FurnAffordanceSDF>,
    nearby_furn: &[FurnAffordanceSDF],
) -> (Vec3, Option<[f32; 2]>) {
    if seat_affordance.is_none() && nearby_furn.is_empty() {
        return (desired_pos, None);
    }
    let scene = build_zeroclip_scene_from_affordances(seat_affordance, nearby_furn);
    let seated = matches!(posture, ActorPosture::SitTable | ActorPosture::SitReading);

    let mut adjusted = desired_pos;
    let mut pulled_chair_xy = None;

    if seated
        && let Some(seat) = seat_affordance
        && let Some(rail) = seat.slide_rail
    {
        let home_xy = furn_seat_center_xz(seat).unwrap_or([desired_pos.x, desired_pos.z]);
        let pull_state = evaluate_ergonomic_chair_pullback(
            sit_elapsed_s + 7.20,
            home_xy,
            [rail.axis_local[0], rail.axis_local[2]],
            rail.pull_back_m,
            rail.tuck_forward_m,
        );
        pulled_chair_xy = Some(pull_state.chair_xy);
        // Subtle ergonomic ZMP descent onto exact `seat_surface_y`
        let settle_u = (sit_elapsed_s / 0.85).clamp(0.0, 1.0);
        let smooth_u = settle_u * settle_u * (3.0 - 2.0 * settle_u);
        adjusted.x =
            desired_pos.x + rail.axis_local[0] * pull_state.pull_offset_m * 0.35 * (1.0 - smooth_u);
        adjusted.z =
            desired_pos.z + rail.axis_local[2] * pull_state.pull_offset_m * 0.35 * (1.0 - smooth_u);
    } else if !seated && (!scene.chair_obstacles.is_empty() || !scene.table_obstacles.is_empty()) {
        // Active `t = 0.0 s` hip approach-corridor steering!
        let (mut steered_xy, clr) = steer_hip_approach_corridor(
            [desired_pos.x, desired_pos.z],
            desired_pos.y + 0.90,
            &scene,
            0.165,
            0.035,
            6,
        );
        // Break exact radial symmetry when pelvis starts dead-center on a cylindrical pedestal/top.
        if clr < 0.035
            && (steered_xy[0] - desired_pos.x).hypot(steered_xy[1] - desired_pos.z) < 1e-4
        {
            let (alt_xy, _) = steer_hip_approach_corridor(
                [desired_pos.x + 0.025, desired_pos.z + 0.025],
                desired_pos.y + 0.90,
                &scene,
                0.165,
                0.035,
                6,
            );
            steered_xy = alt_xy;
        }
        // Bounded deflection so actors stay on walkable tiles while clearing furniture rims
        let delta = Vec2::new(steered_xy[0] - desired_pos.x, steered_xy[1] - desired_pos.z);
        let max_deflect = 0.24;
        let clamped = if delta.length() > max_deflect {
            delta.normalize() * max_deflect
        } else {
            delta
        };
        adjusted.x = desired_pos.x + clamped.x;
        adjusted.z = desired_pos.z + clamped.y;
    }

    let _ = yaw_rad;
    (adjusted, pulled_chair_xy)
}

#[allow(clippy::too_many_arguments)]
fn sync_peak_castle_cast_anchor(
    mut commands: Commands,
    expedition: Option<Res<Expedition>>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut weath_mats: Option<
        ResMut<Assets<crate::assembly_view::surfaces::FacadeWeatheringMaterial>>,
    >,
    mut anchors: Query<(Entity, &mut Transform), With<PeakCastleCastAnchor>>,
) {
    let target_pos = expedition.as_deref().and_then(|exp| {
        if !exp.is_archviz() || exp.proc_interior.is_some() {
            return None;
        }
        let sandbox_world::WorldSource::Region(region) = exp.world.worldgen() else {
            return None;
        };
        if !region.features().geology_v3 {
            return None;
        }
        let castle = worldgen::citadel::peak_castle_for_seed(region.seed());
        let p = exp.world.player();
        if (p.x - castle.anchor.x)
            .abs()
            .max((p.y - castle.anchor.y).abs())
            > 160
        {
            return None;
        }
        let ro = ground(exp.render_origin);
        Some(Vec3::new(
            castle.anchor.x as f32 - ro.x,
            castle.base_elevation_m,
            castle.anchor.y as f32 - ro.z,
        ))
    });

    if let Some(pos) = target_pos {
        if let Ok((_, mut tf)) = anchors.single_mut() {
            tf.translation = pos;
        } else {
            let root = commands
                .spawn((
                    Name::new("PeakCastleHotelCastRoot"),
                    PeakCastleCastAnchor,
                    SiteCastRoot {
                        site: SiteCastSite::PeakCastleHotel,
                    },
                    Transform::from_translation(pos),
                    Visibility::Visible,
                ))
                .id();

            use crate::assembly_view::alpine_sanctuary::{
                build_tiled_box_mesh, build_tiled_ground_mesh, load_tiled_pbr_material,
                load_weathered_facade_pbr_material,
            };
            let flagstone = load_tiled_pbr_material(
                &asset_server,
                &mut materials,
                "cinema-parisian-flagstone",
                Color::srgb(0.84, 0.80, 0.74),
                false,
            );
            let cobble = load_tiled_pbr_material(
                &asset_server,
                &mut materials,
                "cinema-parisian-cobblestone",
                Color::srgb(0.82, 0.78, 0.72),
                false,
            );
            commands.spawn((
                Name::new("PeakCastleCourtyardFlagstones2K"),
                Mesh3d(meshes.add(build_tiled_ground_mesh(
                    Vec3::new(0.0, 2.022, 1.5),
                    26.4,
                    22.4,
                    2.2,
                ))),
                MeshMaterial3d(flagstone),
                Transform::IDENTITY,
                ChildOf(root),
            ));
            commands.spawn((
                Name::new("PeakCastleApproachCobble2K"),
                Mesh3d(meshes.add(build_tiled_ground_mesh(
                    Vec3::new(0.0, 2.022, 35.5),
                    8.8,
                    26.0,
                    1.9,
                ))),
                MeshMaterial3d(cobble),
                Transform::IDENTITY,
                ChildOf(root),
            ));
            if let Some(f_mats) = weath_mats.as_deref_mut() {
                let mossy_stone = load_weathered_facade_pbr_material(
                    &asset_server,
                    f_mats,
                    "cinema-haussmann-limestone",
                    Color::srgb(0.76, 0.74, 0.68),
                    false,
                    pos.y + 2.0,
                    2.4,
                    0.72,
                    0.64,
                    0.56,
                    Vec3::new(0.24, 0.31, 0.22),
                    8.5,
                    Vec3::new(0.80, 0.76, 0.70),
                    0.34,
                    0.18,
                );
                let curtain_mesh =
                    meshes.add(build_tiled_box_mesh(Vec3::new(0.06, 8.2, 19.6), 2.4));
                commands.spawn((
                    Name::new("PeakCastleCurtainWest2K"),
                    Mesh3d(curtain_mesh.clone()),
                    MeshMaterial3d(mossy_stone.clone()),
                    Transform::from_xyz(-14.72, 6.1, 0.5),
                    ChildOf(root),
                ));
                commands.spawn((
                    Name::new("PeakCastleCurtainEast2K"),
                    Mesh3d(curtain_mesh),
                    MeshMaterial3d(mossy_stone),
                    Transform::from_xyz(14.72, 6.1, 0.5),
                    ChildOf(root),
                ));
            }
            commands.spawn((
                Name::new("PeakCastleCourtyardIndirectFill"),
                PointLight {
                    color: Color::srgb(1.0, 0.89, 0.74),
                    intensity: 360_000.0,
                    range: 24.0,
                    radius: 1.6,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_xyz(0.0, 6.4, 2.5),
                ChildOf(root),
            ));
        }
    } else {
        for (ent, _) in &anchors {
            commands.entity(ent).try_despawn();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn sync_third_place_2k_anchors(
    mut commands: Commands,
    expedition: Option<Res<Expedition>>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut anchors: Query<(Entity, &ThirdPlace2KAnchor, &mut Transform)>,
) {
    let targets: Vec<(
        worldgen::Point,
        worldgen::regional::ThirdPlaceKind,
        Vec3,
        f32,
        f32,
    )> = expedition
        .as_deref()
        .map(|exp| {
            if !exp.is_archviz() || exp.proc_interior.is_some() {
                return Vec::new();
            }
            let sandbox_world::WorldSource::Region(region) = exp.world.worldgen() else {
                return Vec::new();
            };
            let p = exp.world.player();
            let ro = ground(exp.render_origin);
            region
                .third_places()
                .iter()
                .filter_map(|site| {
                    let (wi, di) = site.kind.footprint_m();
                    let cx = site.min.x + wi / 2;
                    let cz = site.min.y + di / 2;
                    let dist = (p.x - cx).abs().max((p.y - cz).abs());
                    if dist <= 96 {
                        let base = ground(site.min) - ro
                            + Vec3::new(-0.5, crate::assembly_view::FLOOR, -0.5);
                        Some((site.min, site.kind, base, wi as f32, di as f32))
                    } else {
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    let mut existing: HashMap<worldgen::Point, Entity> = HashMap::new();
    for (ent, tag, _) in &anchors {
        existing.insert(tag.0, ent);
    }

    if !targets.is_empty() {
        use crate::assembly_view::alpine_sanctuary::{
            build_tiled_ground_mesh, load_tiled_pbr_material,
        };
        let mut flagstone_mat: Option<Handle<StandardMaterial>> = None;
        let mut cobble_mat: Option<Handle<StandardMaterial>> = None;

        for (site_min, kind, base, w, d) in targets {
            if let Some(ent) = existing.remove(&site_min) {
                if let Ok((_, _, mut tf)) = anchors.get_mut(ent) {
                    tf.translation = base;
                }
                continue;
            }
            let root = commands
                .spawn((
                    Name::new(format!("ThirdPlace2K_{kind:?}")),
                    ThirdPlace2KAnchor(site_min),
                    Transform::from_translation(base),
                    Visibility::Visible,
                ))
                .id();
            match kind {
                worldgen::regional::ThirdPlaceKind::CivicPlaza => {
                    let mat = flagstone_mat
                        .get_or_insert_with(|| {
                            load_tiled_pbr_material(
                                &asset_server,
                                &mut materials,
                                "cinema-parisian-flagstone",
                                Color::srgb(0.86, 0.82, 0.76),
                                false,
                            )
                        })
                        .clone();
                    commands.spawn((
                        Name::new("CivicPlazaFlagstones2K"),
                        Mesh3d(meshes.add(build_tiled_ground_mesh(
                            Vec3::new(w * 0.5, 0.202, d * 0.5),
                            (w - 0.44).max(4.0),
                            (d - 0.44).max(4.0),
                            2.05,
                        ))),
                        MeshMaterial3d(mat),
                        Transform::IDENTITY,
                        ChildOf(root),
                    ));
                    commands.spawn((
                        Name::new("CivicPlazaIndirectSkyBounce"),
                        PointLight {
                            color: Color::srgb(0.98, 0.94, 0.87),
                            intensity: 440_000.0,
                            range: 28.0,
                            radius: 2.2,
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        Transform::from_xyz(w * 0.5, 7.2, d * 0.5),
                        ChildOf(root),
                    ));
                }
                worldgen::regional::ThirdPlaceKind::Cafe => {
                    let mat = flagstone_mat
                        .get_or_insert_with(|| {
                            load_tiled_pbr_material(
                                &asset_server,
                                &mut materials,
                                "cinema-parisian-flagstone",
                                Color::srgb(0.88, 0.84, 0.78),
                                false,
                            )
                        })
                        .clone();
                    commands.spawn((
                        Name::new("CafePatioFlagstones2K"),
                        Mesh3d(meshes.add(build_tiled_ground_mesh(
                            Vec3::new(w * 0.5, 0.156, d + 1.09),
                            w + 0.72,
                            2.06,
                            1.85,
                        ))),
                        MeshMaterial3d(mat),
                        Transform::IDENTITY,
                        ChildOf(root),
                    ));
                    commands.spawn((
                        Name::new("CafePatioWarmBounce"),
                        PointLight {
                            color: Color::srgb(1.0, 0.91, 0.76),
                            intensity: 260_000.0,
                            range: 16.0,
                            radius: 1.4,
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        Transform::from_xyz(w * 0.5, 3.2, d + 1.1),
                        ChildOf(root),
                    ));
                }
                worldgen::regional::ThirdPlaceKind::TavernPub => {
                    let mat = cobble_mat
                        .get_or_insert_with(|| {
                            load_tiled_pbr_material(
                                &asset_server,
                                &mut materials,
                                "cinema-parisian-cobblestone",
                                Color::srgb(0.84, 0.80, 0.74),
                                false,
                            )
                        })
                        .clone();
                    commands.spawn((
                        Name::new("TavernTerraceCobble2K"),
                        Mesh3d(meshes.add(build_tiled_ground_mesh(
                            Vec3::new(w * 0.5, 0.208, d + 1.50),
                            w + 1.40,
                            2.85,
                            1.70,
                        ))),
                        MeshMaterial3d(mat),
                        Transform::IDENTITY,
                        ChildOf(root),
                    ));
                    commands.spawn((
                        Name::new("TavernTerraceWarmBounce"),
                        PointLight {
                            color: Color::srgb(1.0, 0.87, 0.66),
                            intensity: 340_000.0,
                            range: 18.0,
                            radius: 1.5,
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        Transform::from_xyz(w * 0.5, 3.3, d + 1.55),
                        ChildOf(root),
                    ));
                }
            }
        }
    }

    for (_, stale_ent) in existing {
        commands.entity(stale_ent).try_despawn();
    }
}

fn site_cast_furniture_affordances(
    site: SiteCastSite,
    posture: ActorPosture,
    pos: Vec3,
    yaw_rad: f32,
) -> (Option<FurnAffordanceSDF>, Vec<FurnAffordanceSDF>) {
    let seated = matches!(posture, ActorPosture::SitTable | ActorPosture::SitReading);
    let facing = (((std::f32::consts::PI - yaw_rad) / std::f32::consts::FRAC_PI_2).round() as i32)
        .rem_euclid(4) as u8;
    let mut nearby = Vec::new();
    let seat = if seated {
        let chair_kind = match site {
            SiteCastSite::RueDeSeine
            | SiteCastSite::PeakCastleHotel
            | SiteCastSite::LegendSanctuary => FurnKind::DiningChair,
            _ => FurnKind::Chair,
        };
        Some(FurnAffordanceSDF::for_kind(
            chair_kind,
            [pos.x, pos.y, pos.z],
            facing,
        ))
    } else {
        None
    };
    if seated || matches!(posture, ActorPosture::WorkTending) {
        let fwd = Vec3::new(yaw_rad.sin(), 0.0, yaw_rad.cos());
        let table_pos = pos + fwd * 0.52;
        let kind = if matches!(posture, ActorPosture::WorkTending) {
            FurnKind::Counter
        } else {
            FurnKind::CafeTable
        };
        nearby.push(FurnAffordanceSDF::for_kind(
            kind,
            [table_pos.x, pos.y, table_pos.z],
            facing,
        ));
    }
    (seat, nearby)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_site_cast_actors(
    mut commands: Commands,
    time: Res<Time>,
    assets: Option<Res<CharacterCastAssets>>,
    circadian: Option<Res<CircadianLightingState>>,
    city_block: Option<Res<CityBlockStreamingState>>,
    alpine_hud: Option<Res<AlpineHudState>>,
    site_roots: Query<(Entity, &SiteCastRoot)>,
    mut existing_actors: Query<
        (Entity, &ChildOf, &mut SimCastActor, &mut Transform),
        Without<PullableChairAnchor>,
    >,
    mut chairs: Query<(&PullableChairAnchor, &mut Transform), Without<SimCastActor>>,
    mut aprons: Query<&mut Visibility, With<KonbiniPosApron>>,
) {
    let Some(assets) = assets.as_deref() else {
        return;
    };
    if site_roots.is_empty() {
        return;
    }

    let hour_of_day = circadian
        .as_deref()
        .map_or(20.2, |c| f32::from(c.minute_of_day) / 60.0);
    let (shelves, port_shock) = city_block.as_deref().map_or((None, false), |cb| {
        (Some(&cb.block.konbini_shelves), cb.port_shock_active)
    });
    let alpine_rep = alpine_hud.as_deref().map(|a| &a.report);
    let inputs = SiteSimInputs::from_live_state(
        hour_of_day,
        time.elapsed_secs(),
        shelves,
        port_shock,
        alpine_rep,
    );

    let mut existing_map: HashMap<(Entity, String), Entity> = HashMap::new();
    for (ent, child_of, actor, _) in &existing_actors {
        existing_map.insert((child_of.parent(), actor.actor_key.clone()), ent);
    }

    let dt = time.delta_secs().clamp(1e-4, 0.1);
    let mut clerk_at_pos = true;

    for (root_ent, site_root) in &site_roots {
        let evaluated = evaluate_site_cast(site_root.site, inputs);
        for spec in evaluated {
            if spec.actor_id == "paris_konbini_clerk" {
                clerk_at_pos = spec.affordance == ActorAffordance::TendingPosCounter;
            }
            let raw_pos = Vec3::from_array(spec.local_pos);
            let (seat_sdf, nearby_sdfs) = site_cast_furniture_affordances(
                site_root.site,
                spec.posture,
                raw_pos,
                spec.yaw_rad,
            );
            let mut seat_sdf = seat_sdf;
            let mut nearby_sdfs = nearby_sdfs;
            let key = (root_ent, spec.actor_id.to_string());
            if let Some(&actor_ent) = existing_map.get(&key) {
                if let Ok((_, _, mut actor, mut tf)) = existing_actors.get_mut(actor_ent) {
                    if matches!(
                        spec.posture,
                        ActorPosture::SitTable | ActorPosture::SitReading
                    ) {
                        actor.sit_elapsed_s += dt;
                    } else {
                        actor.sit_elapsed_s = 0.0;
                    }
                    let (target_pos, pulled_chair_xy) =
                        apply_furn_affordance_hip_and_chair_zeroclip(
                            raw_pos,
                            spec.yaw_rad,
                            spec.posture,
                            actor.sit_elapsed_s,
                            seat_sdf.as_ref(),
                            &nearby_sdfs,
                        );
                    if let Some((home_xy, chair_xy)) = translate_pulled_seat_affordances(
                        pulled_chair_xy,
                        raw_pos,
                        &mut seat_sdf,
                        &mut nearby_sdfs,
                    ) {
                        for (anchor, mut chair_tf) in &mut chairs {
                            if (anchor.base_translation.y - raw_pos.y).abs() < 1.0
                                && (anchor.base_translation.x - home_xy[0])
                                    .hypot(anchor.base_translation.z - home_xy[1])
                                    < 0.55
                            {
                                chair_tf.translation.x = chair_xy[0];
                                chair_tf.translation.z = chair_xy[1];
                            }
                        }
                    }
                    let dyaw = shortest_angle_delta(actor.smoothed_yaw_rad, spec.yaw_rad);
                    if dyaw.abs() > 0.55 {
                        actor.yaw_inertial =
                            InertialSpring1D::start(-dyaw * 0.30, actor.yaw_vel_rad_s, 0.28);
                    }
                    let max_step = 4.2 * dt;
                    let step = (dyaw * (dt * 12.0).min(1.0)).clamp(-max_step, max_step);
                    actor.smoothed_yaw_rad += step;
                    actor.yaw_vel_rad_s = actor.yaw_vel_rad_s * 0.72 + (step / dt) * 0.28;
                    actor.prev_speed_mps = actor.move_speed_mps;
                    actor.move_speed_mps = actor.move_speed_mps * 0.65 + spec.move_speed_mps * 0.35;
                    actor.prev_pos = target_pos;
                    actor.seat_affordance = seat_sdf;
                    actor.nearby_furn_sdfs = nearby_sdfs;
                    actor.working = matches!(spec.posture, ActorPosture::WorkTending);

                    let fw = actor.dna.footwear_spec();
                    let inert_off = actor.yaw_inertial.step(dt);
                    let bank_rad =
                        compute_foot_bank_rad(0.0, actor.yaw_vel_rad_s * actor.move_speed_mps, fw)
                            .clamp(-0.075, 0.075);
                    let vor = compute_vor_gaze_v13(
                        actor.smoothed_yaw_rad,
                        actor.yaw_vel_rad_s,
                        spec.yaw_rad,
                        time.elapsed_secs() + actor.phase_offset_s,
                    );
                    actor.vor_head_yaw_rad = vor.head_yaw_local_rad;
                    let (breath_rad, idle_contrapposto_roll, idle_sway_x) = if !spec
                        .posture
                        .is_locomotion()
                        && !matches!(
                            spec.posture,
                            ActorPosture::SitTable | ActorPosture::SitReading
                        ) {
                        let t_ph = time.elapsed_secs() + actor.phase_offset_s;
                        let breath =
                            thoracic_breath_pitch_rad(time.elapsed_secs(), actor.phase_offset_s)
                                * 0.26;
                        let sway_s = (std::f32::consts::TAU * 0.18 * t_ph).sin();
                        (breath, sway_s * 0.0155, sway_s * 0.0065)
                    } else if !spec.posture.is_locomotion() {
                        (
                            thoracic_breath_pitch_rad(time.elapsed_secs(), actor.phase_offset_s)
                                * 0.24,
                            0.0,
                            0.0,
                        )
                    } else {
                        (0.0, 0.0, 0.0)
                    };
                    let yaw_rot = Quat::from_rotation_y(actor.smoothed_yaw_rad + inert_off * 0.25);
                    tf.translation = target_pos + yaw_rot * Vec3::new(idle_sway_x, 0.0, 0.0);
                    tf.rotation = yaw_rot
                        * Quat::from_rotation_z(bank_rad + idle_contrapposto_roll)
                        * Quat::from_rotation_x(breath_rad);
                    actor.desired_posture = spec.posture;
                    actor.desired_held_prop = spec.held_prop;
                }
            } else {
                let detune = actor_speed_detune(spec.actor_id);
                let archetype = spec.archetype;
                let h_scale = 1.0_f32;
                commands.spawn((
                    Name::new(format!("SimCast_{}", spec.actor_id)),
                    SimCastActor {
                        actor_key: spec.actor_id.to_string(),
                        archetype,
                        dna: spec.dna,
                        is_lod0: true,
                        desired_posture: spec.posture,
                        active_posture: None,
                        desired_held_prop: spec.held_prop,
                        working: matches!(spec.posture, ActorPosture::WorkTending),
                        phase_offset_s: spec.anim_phase_s,
                        move_speed_mps: spec.move_speed_mps,
                        prev_speed_mps: spec.move_speed_mps,
                        smoothed_yaw_rad: spec.yaw_rad,
                        yaw_vel_rad_s: 0.0,
                        idle_speed_detune: detune,
                        prev_pos: raw_pos,
                        wardrobe_tint: [1.0, 1.0, 1.0],
                        height_scale: h_scale,
                        yaw_inertial: InertialSpring1D::default(),
                        vor_head_yaw_rad: 0.0,
                        micro_acting: MicroActingDirective::default(),
                        seat_affordance: seat_sdf,
                        nearby_furn_sdfs: nearby_sdfs,
                        sit_elapsed_s: 0.0,
                    },
                    WorldAssetRoot(assets.hm08(archetype).scene.clone()),
                    Transform::from_translation(raw_pos)
                        .with_rotation(Quat::from_rotation_y(spec.yaw_rad))
                        .with_scale(Vec3::splat(h_scale)),
                    Visibility::Visible,
                    ChildOf(root_ent),
                ));
            }
        }
    }

    let apron_vis = if clerk_at_pos {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for mut vis in &mut aprons {
        vis.set_if_neq(apron_vis);
    }
}

// A rejected caller does not pull the actor into a dialogue pose. Start
// turning first, move weight from one foot to the next, then plant. Solve
// the fraction of the remaining stride so render rate cannot change distance.
fn exit_stride(t: f32, dt: f32) -> f32 {
    let done = |s| crate::shop_encounter::smooth(s, 0.30, 1.16);
    let previous = done(t - dt);
    if previous >= 0.99999 {
        1.
    } else {
        ((done(t) - previous) / (1. - previous)).clamp(0., 1.)
    }
}

#[allow(clippy::type_complexity)]
fn sync_living_resident_actors(
    mut commands: Commands,
    expedition: Option<Res<Expedition>>,
    mut last_epoch: Local<u64>,
    time: Res<Time>,
    assets: Option<Res<CharacterCastAssets>>,
    bridge: Res<LivingResidentCastBridge>,
    cameras: Query<
        &Transform,
        (
            With<Camera3d>,
            Without<LivingResidentActorRoot>,
            Without<PullableChairAnchor>,
        ),
    >,
    mut spawned: Query<
        (
            Entity,
            &LivingResidentActorRoot,
            &mut SimCastActor,
            &mut Transform,
            &mut Visibility,
            Has<Cc0ProceduralRig>,
        ),
        (
            Without<PullableChairAnchor>,
            Without<CivicGroupShowcaseActorTag>,
            Without<SeatedDiningShowcaseActorTag>,
        ),
    >,
    mut chairs: Query<
        (Entity, &PullableChairAnchor, &mut Transform),
        (
            Without<SimCastActor>,
            Without<LivingResidentActorRoot>,
            Without<Camera3d>,
        ),
    >,
) {
    let Some(assets) = assets.as_deref() else {
        return;
    };

    if !bridge.active || bridge.residents.is_empty() {
        for (ent, _, _, _, _, _) in &spawned {
            commands.entity(ent).try_despawn();
        }
        return;
    }

    let in_shop = expedition
        .as_deref()
        .is_some_and(crate::shop_encounter::in_shop);
    let want_cc0_v3 = !in_shop;
    let cam_pos = cameras
        .iter()
        .next()
        .map_or(Vec3::ZERO, |tf| tf.translation);
    let mut by_id: HashMap<u64, Entity> = HashMap::new();
    for (ent, tag, _, _, _, has_cc0) in &spawned {
        if has_cc0 != want_cc0_v3 {
            commands.entity(ent).try_despawn();
        } else {
            by_id.insert(tag.0, ent);
        }
    }

    let dt = time.delta_secs().clamp(1e-4, 0.1);
    // The old transform may come from a different simulation branch. An
    // adjacent person must already be in reach on the first restored input.
    let epoch = expedition.as_deref().map_or(0, |e| e.view_restore_epoch);
    let restored = std::mem::replace(&mut *last_epoch, epoch) != epoch;
    let pos_alpha = 1.0 - (-5.5 * dt).exp();
    let yaw_alpha = 1.0 - (-7.0 * dt).exp();
    let mut claimed_chairs: Vec<Entity> = Vec::new();

    let outdoor_grounding_ctx = expedition.as_deref().and_then(|e| {
        (e.world.active_building_plan().is_none() && e.world.player_level() == 0)
            .then(|| (&e.world, ground(e.render_origin)))
    });
    for (idx, obs) in bridge.residents.iter().enumerate() {
        let mut obs_world_pos = obs.world_pos;
        if let Some((world, ro)) = outdoor_grounding_ctx {
            let (wx, wz) = crate::assembly_view::crowd::nudge_off_raised_plaza_obstacle(
                world,
                ro.x + obs_world_pos.x,
                ro.z + obs_world_pos.z,
            );
            let (gy, walkable) = sandbox_world::site_cast_sim::resolve_grounded_citizen_surface_y(
                world,
                [wx, wz],
                obs_world_pos.y,
                0.0,
            );
            obs_world_pos.x = wx - ro.x;
            obs_world_pos.z = wz - ro.z;
            obs_world_pos.y = if walkable {
                gy
            } else {
                obs_world_pos
                    .y
                    .max(sandbox_world::site_cast_sim::CIVIC_PLAZA_MASONRY_SLAB_Y)
            };
        }
        let vis = if obs.visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        let organic_yaw_bias =
            ((obs.resident_id.wrapping_mul(2_654_435_761) & 0xff) as f32 / 255.0 - 0.5) * 0.22;
        if let Some(ent) = by_id.remove(&obs.resident_id) {
            if let Ok((_, _, mut actor, mut tf, mut cur_vis, _)) = spawned.get_mut(ent) {
                let seated_pose = matches!(
                    obs.posture,
                    ActorPosture::SitTable | ActorPosture::SitReading
                );
                if restored {
                    actor.sit_elapsed_s = 0.;
                }
                if seated_pose {
                    actor.sit_elapsed_s += dt;
                } else {
                    actor.sit_elapsed_s = 0.0;
                }
                let (steered_target, pulled_chair_xy) =
                    apply_furn_affordance_hip_and_chair_zeroclip(
                        obs_world_pos,
                        obs.yaw_rad,
                        obs.posture,
                        actor.sit_elapsed_s,
                        obs.seat_affordance.as_ref(),
                        &obs.nearby_furn_sdfs,
                    );
                let mut active_seat_sdf = obs.seat_affordance.clone();
                let mut active_nearby_sdfs = obs.nearby_furn_sdfs.clone();
                if let Some((home_xy, chair_xy)) = translate_pulled_seat_affordances(
                    pulled_chair_xy,
                    obs_world_pos,
                    &mut active_seat_sdf,
                    &mut active_nearby_sdfs,
                ) {
                    for (chair_ent, anchor, mut chair_tf) in &mut chairs {
                        if (anchor.base_translation.y - obs_world_pos.y).abs() < 1.0
                            && (anchor.base_translation.x - home_xy[0])
                                .hypot(anchor.base_translation.z - home_xy[1])
                                < 0.55
                        {
                            chair_tf.translation.x = chair_xy[0];
                            chair_tf.translation.z = chair_xy[1];
                            claimed_chairs.push(chair_ent);
                        }
                    }
                }

                let prev = tf.translation;
                let departure = expedition
                    .as_deref()
                    .and_then(|e| e.visit.departure(obs.resident_id))
                    .filter(|&t| t < 1.50 && prev.distance_squared(steered_target) < 2.25);
                actor.prev_speed_mps = actor.move_speed_mps;
                if restored || prev.distance_squared(steered_target) > 9.0 {
                    actor.active_posture = None;
                    actor.prev_speed_mps = 0.;
                    tf.translation = steered_target;
                    actor.smoothed_yaw_rad = obs.yaw_rad + organic_yaw_bias;
                    actor.yaw_vel_rad_s = 0.0;
                    actor.move_speed_mps = 0.0;
                } else {
                    let portion = departure.map_or(pos_alpha, |t| exit_stride(t, dt));
                    tf.translation = prev.lerp(steered_target, portion);
                    let delta_xz = Vec2::new(tf.translation.x - prev.x, tf.translation.z - prev.z);
                    let inst_speed = delta_xz.length() / dt;
                    actor.move_speed_mps = if departure.is_some() {
                        inst_speed
                    } else {
                        actor.move_speed_mps * 0.78 + inst_speed * 0.22
                    };

                    let desired_yaw =
                        if actor.move_speed_mps > 0.16 && delta_xz.length_squared() > 1e-6 {
                            delta_xz.x.atan2(delta_xz.y)
                        } else if obs.posture == ActorPosture::SitTable {
                            obs.yaw_rad
                        } else {
                            obs.yaw_rad + organic_yaw_bias
                        };
                    let dyaw = shortest_angle_delta(actor.smoothed_yaw_rad, desired_yaw);
                    let limit = if departure.is_some() {
                        5.85 * dt
                    } else {
                        3.8 * dt
                    };
                    let step = (dyaw * yaw_alpha).clamp(-limit, limit);
                    actor.smoothed_yaw_rad += step;
                    actor.yaw_vel_rad_s = actor.yaw_vel_rad_s * 0.75 + (step / dt) * 0.25;
                }
                actor.prev_pos = tf.translation;
                actor.dna = obs.dna;
                actor.working = obs.working;
                // Update the attention tier as the player approaches or leaves.
                let radius = LOD0_MAX_DISTANCE_M + if actor.is_lod0 { 2.0 } else { 0.0 };
                actor.is_lod0 = obs.visible
                    && idx < MAX_LOD0_HERO_ENTITIES
                    && obs_world_pos.distance_squared(cam_pos) <= radius * radius;
                actor.seat_affordance = active_seat_sdf;
                actor.nearby_furn_sdfs = active_nearby_sdfs;

                let roll = if departure.is_some() { 0.015 } else { 0.075 };
                let bank_rad =
                    (-actor.yaw_vel_rad_s * actor.move_speed_mps * 0.045).clamp(-roll, roll);
                let breath_rad = if actor.move_speed_mps <= 0.16 {
                    thoracic_breath_pitch_rad(time.elapsed_secs(), actor.phase_offset_s) * 0.24
                } else {
                    0.0
                };
                tf.rotation = Quat::from_rotation_y(actor.smoothed_yaw_rad)
                    * Quat::from_rotation_z(bank_rad)
                    * Quat::from_rotation_x(breath_rad);

                let effective_posture = if seated_pose {
                    obs.posture
                } else if let Some(t) = departure {
                    if (0.16..0.91).contains(&t) {
                        ActorPosture::WalkNatural
                    } else {
                        ActorPosture::IdleRelaxed
                    }
                } else if actor.move_speed_mps > 0.16 {
                    if obs.posture.is_locomotion() {
                        obs.posture
                    } else {
                        ActorPosture::WalkNatural
                    }
                } else if obs.posture.is_locomotion() && actor.move_speed_mps < 0.08 {
                    ActorPosture::IdleRelaxed
                } else {
                    obs.posture
                };
                actor.desired_posture = effective_posture;
                actor.desired_held_prop = ActorHeldProp::from_posture(effective_posture);
                cur_vis.set_if_neq(vis);
            }
        } else {
            let key = format!("resident_{}", obs.resident_id);
            let detune = actor_speed_detune(&key);
            let tint = living_wardrobe_tint(obs.dna.seed);
            let archetype = portrait::living_face(obs.dna, obs.resident_id);
            let h_scale = living_height_scale(obs.dna.seed);
            let rig_lod = select_cc0_rig_lod(obs_world_pos.distance(cam_pos), obs.visible, idx);
            let is_lod0 = rig_lod == Cc0RigLod::Lod0;
            let scene = if want_cc0_v3 {
                assets.cc0_scene_for_lod(rig_lod)
            } else {
                assets.hm08(archetype).scene.clone()
            };
            let init_yaw = if obs.posture == ActorPosture::SitTable {
                obs.yaw_rad
            } else {
                obs.yaw_rad + organic_yaw_bias
            };
            let init_posture = if obs.posture.is_locomotion() {
                ActorPosture::IdleRelaxed
            } else {
                obs.posture
            };
            let mut spawned_ent = commands.spawn((
                Name::new(format!("LivingResidentCC0_{}", obs.resident_id)),
                LivingResidentActorRoot(obs.resident_id),
                SimCastActor {
                    actor_key: key,
                    archetype,
                    dna: obs.dna,
                    is_lod0,
                    desired_posture: init_posture,
                    active_posture: None,
                    desired_held_prop: ActorHeldProp::from_posture(init_posture),
                    working: obs.working,
                    phase_offset_s: obs.phase_offset_s,
                    move_speed_mps: 0.0,
                    prev_speed_mps: 0.0,
                    smoothed_yaw_rad: init_yaw,
                    yaw_vel_rad_s: 0.0,
                    idle_speed_detune: detune,
                    prev_pos: obs_world_pos,
                    wardrobe_tint: tint,
                    height_scale: h_scale,
                    yaw_inertial: InertialSpring1D::default(),
                    vor_head_yaw_rad: 0.0,
                    micro_acting: MicroActingDirective::default(),
                    seat_affordance: obs.seat_affordance.clone(),
                    nearby_furn_sdfs: obs.nearby_furn_sdfs.clone(),
                    sit_elapsed_s: 0.0,
                },
                WorldAssetRoot(scene),
                Transform::from_translation(obs_world_pos)
                    .with_rotation(Quat::from_rotation_y(init_yaw))
                    .with_scale(Vec3::splat(h_scale)),
                vis,
            ));
            if want_cc0_v3 {
                spawned_ent.insert(Cc0ProceduralRig);
                if rig_lod == Cc0RigLod::Lod2 {
                    spawned_ent.insert(Cc0Lod2Rig);
                }
            }
        }
    }

    for (_, stale_ent) in by_id {
        commands.entity(stale_ent).try_despawn();
    }
    let return_alpha = 1.0 - (-6.5 * dt).exp();
    for (chair_ent, anchor, mut chair_tf) in &mut chairs {
        if !claimed_chairs.contains(&chair_ent)
            && chair_tf
                .translation
                .distance_squared(anchor.base_translation)
                > 1e-6
        {
            chair_tf.translation = chair_tf
                .translation
                .lerp(anchor.base_translation, return_alpha);
        }
    }
}

#[allow(clippy::type_complexity)]
fn sync_archviz_player_cast_actor(
    mut commands: Commands,
    mut last_epoch: Local<u64>,
    time: Res<Time>,
    assets: Option<Res<CharacterCastAssets>>,
    expedition: Option<Res<Expedition>>,
    civic_circle: Option<Res<CivicGroupCircleLaunch>>,
    seated_dining: Option<Res<SeatedDiningShowcaseLaunch>>,
    cameras: Query<
        &Transform,
        (
            With<Camera3d>,
            Without<ExplorerView>,
            Without<PlayerCastActorRoot>,
        ),
    >,
    mut explorers: Query<
        (&Transform, &mut Visibility),
        (
            With<ExplorerView>,
            Without<PlayerCastActorRoot>,
            Without<Camera3d>,
        ),
    >,
    mut player_actors: Query<
        (Entity, &mut SimCastActor, &mut Transform, &mut Visibility),
        (
            With<PlayerCastActorRoot>,
            Without<ExplorerView>,
            Without<Camera3d>,
        ),
    >,
) {
    let Some(exp) = expedition.as_deref() else {
        return;
    };
    let in_archviz = exp.is_archviz();
    let show_living_player = in_archviz && exp.proc_interior.is_none();

    if !in_archviz {
        if civic_circle.as_deref().is_some_and(|c| c.0)
            || seated_dining.as_deref().is_some_and(|s| s.0)
        {
            for (_, mut vis) in &mut explorers {
                vis.set_if_neq(Visibility::Hidden);
            }
        }
        for (ent, _, _, _) in &player_actors {
            commands.entity(ent).try_despawn();
        }
        return;
    }

    let mut explorer_pos = None;
    for (tf, mut vis) in &mut explorers {
        vis.set_if_neq(Visibility::Hidden);
        explorer_pos = Some(tf.translation);
    }

    if !show_living_player {
        for (ent, _, _, _) in &player_actors {
            commands.entity(ent).try_despawn();
        }
        return;
    }

    let (Some(assets), Some(world_pos)) = (assets.as_deref(), explorer_pos) else {
        return;
    };

    let world_pos = world_pos + crate::shop_encounter::sole_offset(exp);
    let cam_too_close = cameras.iter().next().is_some_and(|cam_tf| {
        cam_tf
            .translation
            .distance_squared(world_pos + Vec3::Y * 1.45)
            < 0.90
    });
    let follow_hides_player = std::env::var_os("HIDE_ARCHVIZ_PLAYER").is_some()
        || civic_circle.as_deref().is_some_and(|c| c.0)
        || seated_dining.as_deref().is_some_and(|d| d.0)
        || std::env::var_os("HIDE_DINING_PLAYER").is_some();
    let target_vis = if follow_hides_player
        || (cam_too_close
            && exp.bread.beat.is_none()
            && !exp
                .shelf_reach
                .as_ref()
                .is_some_and(|r| r.presentation(&exp.world).is_some()))
    {
        Visibility::Hidden
    } else {
        Visibility::Visible
    };

    let dt = time.delta_secs().clamp(1e-4, 0.1);
    let restored =
        std::mem::replace(&mut *last_epoch, exp.view_restore_epoch) != exp.view_restore_epoch;
    let pos_alpha = 1.0 - (-8.0 * dt).exp();
    let yaw_alpha = 1.0 - (-7.5 * dt).exp();

    if let Ok((_, mut actor, mut tf, mut vis)) = player_actors.single_mut() {
        let prev = tf.translation;
        actor.prev_speed_mps = actor.move_speed_mps;
        if restored || prev.distance_squared(world_pos) > 12.0 {
            actor.active_posture = None;
            actor.prev_speed_mps = 0.;
            tf.translation = world_pos;
            actor.move_speed_mps = 0.0;
            actor.yaw_vel_rad_s = 0.0;
        } else {
            tf.translation = prev.lerp(world_pos, pos_alpha);
            let delta_xz = Vec2::new(tf.translation.x - prev.x, tf.translation.z - prev.z);
            let inst_speed = delta_xz.length() / dt;
            actor.move_speed_mps = actor.move_speed_mps * 0.76 + inst_speed * 0.24;
            if actor.move_speed_mps > 0.16 && delta_xz.length_squared() > 1e-6 {
                let desired_yaw = delta_xz.x.atan2(delta_xz.y);
                let dyaw = shortest_angle_delta(actor.smoothed_yaw_rad, desired_yaw);
                let step = (dyaw * yaw_alpha).clamp(-4.0 * dt, 4.0 * dt);
                actor.smoothed_yaw_rad += step;
                actor.yaw_vel_rad_s = actor.yaw_vel_rad_s * 0.75 + (step / dt) * 0.25;
            } else {
                actor.yaw_vel_rad_s *= 0.82;
            }
        }
        actor.prev_pos = tf.translation;
        // Stop on the final footfall as the rendered player arrives. At the
        // end of a multi-cell walk the filtered speed can still report a run
        // for half a second after the two roots have already met.
        let landing = crate::shop_encounter::in_shop(exp)
            && exp.path.is_empty()
            && exp.step_cooldown <= 0.
            && tf.translation.distance_squared(world_pos) < 0.185_f32.powi(2);
        if landing {
            let remaining = tf.translation.distance(world_pos);
            actor.move_speed_mps = actor.move_speed_mps.min(remaining * 8.);
        }
        let bank_rad = (-actor.yaw_vel_rad_s * actor.move_speed_mps * 0.045).clamp(-0.075, 0.075);
        tf.rotation =
            Quat::from_rotation_y(actor.smoothed_yaw_rad) * Quat::from_rotation_z(bank_rad);
        actor.desired_posture = if actor.move_speed_mps > 0.16 && !landing {
            ActorPosture::WalkNatural
        } else {
            ActorPosture::IdleRelaxed
        };
        vis.set_if_neq(target_vis);
    } else {
        let dna = ResidentDNA::from_resident(
            exp.world.seed() ^ 0x504C_4159,
            1990,
            1,
            "Explorer",
            worldgen::furnishing::InteriorUse::Domestic,
            Temperament::Steady,
            exp.world.seed(),
        );
        let archetype = ActorArchetype::JulienParisian;
        let h_scale = 1.0_f32;
        let init_yaw = 0.42_f32;
        commands.spawn((
            Name::new("ArchVizPlayerCC0_LOD0"),
            PlayerCastActorRoot,
            SimCastActor {
                actor_key: "archviz_player".to_string(),
                archetype,
                dna,
                is_lod0: true,
                desired_posture: ActorPosture::IdleRelaxed,
                active_posture: None,
                desired_held_prop: ActorHeldProp::None,
                working: false,
                phase_offset_s: 0.35,
                move_speed_mps: 0.0,
                prev_speed_mps: 0.0,
                smoothed_yaw_rad: init_yaw,
                yaw_vel_rad_s: 0.0,
                idle_speed_detune: 0.98,
                prev_pos: world_pos,
                wardrobe_tint: [0.96, 1.04, 1.14],
                height_scale: h_scale,
                yaw_inertial: InertialSpring1D::default(),
                vor_head_yaw_rad: 0.0,
                micro_acting: MicroActingDirective::default(),
                seat_affordance: None,
                nearby_furn_sdfs: Vec::new(),
                sit_elapsed_s: 0.0,
            },
            WorldAssetRoot(assets.hm08(archetype).scene.clone()),
            Transform::from_translation(world_pos)
                .with_rotation(Quat::from_rotation_y(init_yaw))
                .with_scale(Vec3::splat(h_scale)),
            target_vis,
        ));
    }
}

/// Upgrades ALL near-field (`<= 38 m`, zero `20`-entity cliff!) `LegacyClerkBody` anchors onto
/// CC0 `ResidentDNA` modular rigs (`LOD0` within `18 m` up to cap, `LOD1` within `38 m`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_legacy_clerk_replacements(
    mut commands: Commands,
    time: Res<Time>,
    assets: Option<Res<CharacterCastAssets>>,
    expedition: Option<Res<Expedition>>,
    cameras: Query<
        &Transform,
        (
            With<Camera3d>,
            Without<LegacyClerkBody>,
            Without<ClerkUpgradeActorRoot>,
        ),
    >,
    parents: Query<
        (Option<&GlobalTransform>, &Transform, Option<&Visibility>),
        (Without<LegacyClerkBody>, Without<ClerkUpgradeActorRoot>),
    >,
    mut clerks: Query<
        (Entity, &ChildOf, &LegacyClerkBody, &mut Visibility),
        Without<ClerkUpgradeActorRoot>,
    >,
    mut upgraded: Query<
        (
            Entity,
            &ClerkUpgradeActorRoot,
            &mut SimCastActor,
            &mut Transform,
            &mut Visibility,
        ),
        (Without<LegacyClerkBody>, Without<Camera3d>),
    >,
) {
    let active = expedition
        .as_deref()
        .is_some_and(|e| e.is_archviz() && e.proc_interior.is_none());
    let Some(assets) = assets.as_deref() else {
        return;
    };

    if !active {
        for (_, _, _, mut vis) in &mut clerks {
            vis.set_if_neq(Visibility::Hidden);
        }
        for (ent, _, _, _, _) in &upgraded {
            commands.entity(ent).try_despawn();
        }
        return;
    }

    let cam_pos = cameras
        .iter()
        .next()
        .map_or(Vec3::ZERO, |tf| tf.translation);
    let player_focus = expedition.as_deref().map_or(cam_pos, |e| {
        ground(e.world.player()) - ground(e.render_origin)
    });
    let max_d2 = CLERK_UPGRADE_RADIUS_M * CLERK_UPGRADE_RADIUS_M;

    let mut candidates: Vec<(f32, Entity, LegacyClerkBody, Vec3, f32)> = Vec::new();
    for (body_ent, child_of, clerk, mut vis) in &mut clerks {
        // LegacyClerkBody never renders capsules; keep its anchor hidden unconditionally.
        vis.set_if_neq(Visibility::Hidden);
        let Ok((parent_gtf, parent_tf, parent_vis)) = parents.get(child_of.parent()) else {
            continue;
        };
        if matches!(parent_vis, Some(Visibility::Hidden)) {
            continue;
        }
        let (mut pos, rot) = if let Some(gtf) = parent_gtf
            && gtf.translation().length_squared() > 1e-4
        {
            let (_, r, t) = gtf.to_scale_rotation_translation();
            (t, r)
        } else {
            (parent_tf.translation, parent_tf.rotation)
        };
        if let Some(exp) = expedition.as_deref()
            && exp.world.active_building_plan().is_none()
            && exp.world.player_level() == 0
        {
            let ro = ground(exp.render_origin);
            let (wx, wz) = crate::assembly_view::crowd::nudge_off_raised_plaza_obstacle(
                &exp.world,
                ro.x + pos.x,
                ro.z + pos.z,
            );
            let (gy, walkable) = sandbox_world::site_cast_sim::resolve_grounded_citizen_surface_y(
                &exp.world,
                [wx, wz],
                pos.y,
                0.0,
            );
            pos.x = wx - ro.x;
            pos.z = wz - ro.z;
            pos.y = if walkable {
                gy
            } else {
                pos.y
                    .max(sandbox_world::site_cast_sim::CIVIC_PLAZA_MASONRY_SLAB_Y)
            };
        }
        let d2 = pos
            .distance_squared(cam_pos)
            .min(pos.distance_squared(player_focus));
        if d2 <= max_d2 {
            let fwd = rot * Vec3::NEG_Z;
            let yaw = fwd.x.atan2(fwd.z);
            candidates.push((d2, body_ent, *clerk, pos, yaw));
        }
    }
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut by_body: HashMap<Entity, Entity> = HashMap::new();
    for (ent, tag, _, _, _) in &upgraded {
        by_body.insert(tag.0, ent);
    }

    let dt = time.delta_secs().clamp(1e-4, 0.1);
    let pos_alpha = 1.0 - (-8.5 * dt).exp();
    let yaw_alpha = 1.0 - (-7.5 * dt).exp();

    for (idx, (d2, body_ent, clerk, world_pos, facing_yaw)) in candidates.into_iter().enumerate() {
        if let Some(actor_ent) = by_body.remove(&body_ent) {
            if let Ok((_, _, mut actor, mut tf, mut vis)) = upgraded.get_mut(actor_ent) {
                let prev = tf.translation;
                actor.prev_speed_mps = actor.move_speed_mps;
                if prev.distance_squared(world_pos) > 9.0 {
                    tf.translation = world_pos;
                    actor.smoothed_yaw_rad = facing_yaw;
                    actor.move_speed_mps = 0.0;
                    actor.yaw_vel_rad_s = 0.0;
                } else {
                    tf.translation = prev.lerp(world_pos, pos_alpha);
                    let delta_xz = Vec2::new(tf.translation.x - prev.x, tf.translation.z - prev.z);
                    let inst_speed = delta_xz.length() / dt;
                    actor.move_speed_mps = actor.move_speed_mps * 0.78 + inst_speed * 0.22;
                    let desired_yaw =
                        if actor.move_speed_mps > 0.16 && delta_xz.length_squared() > 1e-6 {
                            delta_xz.x.atan2(delta_xz.y)
                        } else {
                            facing_yaw
                        };
                    let dyaw = shortest_angle_delta(actor.smoothed_yaw_rad, desired_yaw);
                    let step = (dyaw * yaw_alpha).clamp(-3.8 * dt, 3.8 * dt);
                    actor.smoothed_yaw_rad += step;
                    actor.yaw_vel_rad_s = actor.yaw_vel_rad_s * 0.75 + (step / dt) * 0.25;
                }
                actor.prev_pos = tf.translation;
                let bank_rad =
                    (-actor.yaw_vel_rad_s * actor.move_speed_mps * 0.045).clamp(-0.075, 0.075);
                tf.rotation =
                    Quat::from_rotation_y(actor.smoothed_yaw_rad) * Quat::from_rotation_z(bank_rad);
                actor.desired_posture = if actor.move_speed_mps > 0.16 {
                    match clerk.appearance % 3 {
                        0 => ActorPosture::WalkNatural,
                        1 => ActorPosture::StrutBrisk,
                        _ => ActorPosture::CarryBag,
                    }
                } else if clerk.appearance.is_multiple_of(3) {
                    ActorPosture::LookAround
                } else {
                    ActorPosture::IdleRelaxed
                };
                actor.desired_held_prop = ActorHeldProp::from_posture(actor.desired_posture);
                vis.set_if_neq(Visibility::Visible);
            }
        } else {
            let dna = ResidentDNA::from_resident(
                clerk.appearance,
                1992 - (clerk.appearance % 40) as u16,
                (clerk.appearance % 12) as u8,
                "Clerk",
                clerk.interior_use,
                Temperament::Steady,
                clerk.appearance,
            );
            let rig_lod = select_cc0_rig_lod(d2.sqrt(), true, idx);
            let is_lod0 = rig_lod == Cc0RigLod::Lod0;
            let archetype = archetype_for_dna(dna);
            let scene = assets.cc0_scene_for_lod(rig_lod);
            let key = format!("clerk_{}", clerk.appearance);
            let detune = actor_speed_detune(&key);
            let tint = living_wardrobe_tint(dna.seed);
            let h_scale = living_height_scale(dna.seed);
            let mut clerk_cmd = commands.spawn((
                Name::new(format!("ClerkUpgradeCC0_{}", clerk.appearance)),
                ClerkUpgradeActorRoot(body_ent),
                Cc0ProceduralRig,
                SimCastActor {
                    actor_key: key,
                    archetype,
                    dna,
                    is_lod0,
                    desired_posture: ActorPosture::IdleRelaxed,
                    active_posture: None,
                    desired_held_prop: ActorHeldProp::None,
                    working: true,
                    phase_offset_s: (clerk.appearance & 31) as f32 * 0.13,
                    move_speed_mps: 0.0,
                    prev_speed_mps: 0.0,
                    smoothed_yaw_rad: facing_yaw,
                    yaw_vel_rad_s: 0.0,
                    idle_speed_detune: detune,
                    prev_pos: world_pos,
                    wardrobe_tint: tint,
                    height_scale: h_scale,
                    yaw_inertial: InertialSpring1D::default(),
                    vor_head_yaw_rad: 0.0,
                    micro_acting: MicroActingDirective::default(),
                    seat_affordance: None,
                    nearby_furn_sdfs: Vec::new(),
                    sit_elapsed_s: 0.0,
                },
                WorldAssetRoot(scene),
                Transform::from_translation(world_pos)
                    .with_rotation(Quat::from_rotation_y(facing_yaw))
                    .with_scale(Vec3::splat(h_scale)),
                Visibility::Visible,
            ));
            if rig_lod == Cc0RigLod::Lod2 {
                clerk_cmd.insert(Cc0Lod2Rig);
            }
        }
    }

    for (_, stale_ent) in by_body {
        commands.entity(stale_ent).try_despawn();
    }
}

/// Attaches modular `modular_wardrobe_v2.glb` garments, hairstyles, and footwear onto newly
/// spawned CC0 `72`-joint (`LOD0`) and `38`-joint (`LOD1`) characters sharing their `SkinnedMesh`,
/// wires WGPU OGC cloth/hair XPBD (`OgcClothSimJob` + `OgcGarmentMaterial`) for `LOD0` flowing
/// primitives, and writes initial `12` face PCA + `6` soma morph weights!
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn assemble_resident_wardrobe_meshes(
    mut commands: Commands,
    mut assets: Option<ResMut<CharacterCastAssets>>,
    circadian: Option<Res<CircadianLightingState>>,
    expedition: Option<Res<Expedition>>,
    parents: Query<&ChildOf>,
    actors: Query<&SimCastActor>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut buffers: ResMut<Assets<bevy::render::storage::ShaderBuffer>>,
    mut ogc_materials: ResMut<Assets<OgcGarmentMaterial>>,
    mut bodies: Query<
        (
            Entity,
            Option<&Name>,
            &SkinnedMesh,
            Option<&mut MorphWeights>,
        ),
        Without<ModularWardrobeAttached>,
    >,
) {
    let Some(assets) = assets.as_deref_mut() else {
        return;
    };
    let (hour, temp_c) = circadian.as_deref().map_or((14.0, 18.0), |c| {
        (f32::from(c.minute_of_day) / 60.0, c.ambient_temp_c)
    });
    let precip = expedition.as_deref().map_or(PrecipitationState::None, |e| {
        e.world.weather().precipitation_state
    });

    for (body_ent, name_opt, skinned, morph_opt) in &mut bodies {
        let name = name_opt.map_or("", Name::as_str);
        let is_cc0_body = name.contains("CC0HumanLOD0Body")
            || name.contains("CC0HumanLOD1Body")
            || name.contains("CC0HumanLOD2Body");
        let is_cc0_eyes = name.contains("CC0HumanLOD0Eyes")
            || name.contains("CC0HumanLOD1Eyes")
            || name.contains("CC0HumanLOD2Eyes");
        if !is_cc0_body && !is_cc0_eyes {
            continue;
        }
        let Some(actor_ent) = find_actor_ancestor(body_ent, &parents, &actors) else {
            continue;
        };
        let Ok(actor) = actors.get(actor_ent) else {
            continue;
        };

        let spec = ResidentMeshAssembler::resolve_wardrobe_spec(
            actor.dna,
            hour,
            precip,
            temp_c,
            actor.working,
        );

        // Apply deterministic 12 face PCA morph targets immediately on spawn while keeping the
        // 6 body somatotype morph channels at 0.0 so non-morphing `modular_wardrobe_v3_sculpt.glb`
        // garments preserve `#104`'s exact sculpted multi-layer clearances (`0` poke-through!).
        if let Some(mut mw) = morph_opt {
            let weights = mw.weights_mut();
            if weights.len() >= 18 {
                for (i, &w) in spec.face_pca_weights.iter().enumerate() {
                    weights[i] = (w * 0.85).clamp(-0.85, 0.85);
                }
                for slot in &mut weights[12..18] {
                    *slot = 0.0;
                }
            } else if weights.len() >= 6 {
                for slot in &mut weights[..6] {
                    *slot = 0.0;
                }
            }
        }

        if is_cc0_eyes {
            let mut ent_cmd = commands.entity(body_ent);
            ent_cmd.insert(ModularWardrobeAttached);
            if name.contains("CC0HumanLOD0Eyes") {
                ent_cmd.insert(Cc0Lod0MorphTarget(actor_ent));
            }
            continue;
        }

        // Wait until modular_wardrobe_v3_sculpt.glb meshes are loaded before spawning attachments.
        if assets
            .wardrobe_meshes
            .first()
            .and_then(|h| meshes.get(h))
            .is_none()
        {
            continue;
        }

        let Some(parent_of_body) = parents.get(body_ent).ok().map(ChildOf::parent) else {
            continue;
        };

        // Sculpted CC0 v3 garments already carry exact radial clearances (+3.8/+12/+20..30 mm),
        // calibrated ARM roughness maps (`perceptual_roughness = 1.0` -> zero double squaring!),
        // and feathered alpha-masked salon hair cards (`AlphaMode::Mask(0.32)`).
        let mut slots: Vec<(
            &'static str,
            usize,
            Color,
            &SharedCharTexSet,
            f32,
            bool,
            f32,
        )> = vec![
            (
                "WardrobeInnerTop",
                spec.inner_top_mesh_idx,
                spec.inner_color,
                &assets.fabric_tex,
                1.0,
                false,
                0.0,
            ),
            (
                "WardrobeBottom",
                spec.bottom_mesh_idx,
                spec.bottom_color,
                &assets.fabric_tex,
                1.0,
                false,
                if actor.is_lod0 { 0.0 } else { 0.0040 },
            ),
            (
                "WardrobeHair",
                spec.hair_mesh_idx,
                spec.hair_color,
                &assets.hair_tex,
                1.0,
                false,
                0.0,
            ),
            (
                "WardrobeFootwear",
                spec.footwear_mesh_idx,
                spec.footwear_color,
                &assets.footwear_tex,
                1.0,
                false,
                0.0,
            ),
        ];
        if let Some(outer_idx) = spec.outer_layer_mesh_idx {
            slots.push((
                "WardrobeOuterLayer",
                outer_idx,
                spec.outer_color,
                &assets.fabric_tex,
                1.0,
                false,
                if actor.is_lod0 { 0.0 } else { 0.0095 },
            ));
        }

        for (slot_name, mesh_idx, color, tex_set, roughness, allow_ogc, inflate_m) in slots {
            let Some(raw_handle) = assets.wardrobe_meshes.get(mesh_idx).cloned() else {
                continue;
            };
            let Some(raw_mesh) = meshes.get(&raw_handle).cloned() else {
                continue;
            };

            // Extract OGC cloth metadata from raw `COLOR_0` BEFORE stripping vertex colors!
            if allow_ogc
                && actor.is_lod0
                && !assets.ogc_cloth_cache.contains_key(&mesh_idx)
                && let Some(data) =
                    build_ogc_cloth_data_from_mesh(&raw_mesh, (actor.dna.seed & 0xffff) as u32)
            {
                assets.ogc_cloth_cache.insert(mesh_idx, data);
            }

            // Build or fetch cached clean mesh (COLOR_0 stripped, exact sculpted clearance, LOD1 remapped).
            let cache_key = (mesh_idx, actor.is_lod0);
            let clean_handle = if let Some(h) = assets.wardrobe_clean_cache.get(&cache_key) {
                h.clone()
            } else {
                let clean = prepare_clean_wardrobe_mesh(&raw_mesh, inflate_m, !actor.is_lod0);
                let h = meshes.add(clean);
                assets.wardrobe_clean_cache.insert(cache_key, h.clone());
                h
            };

            let is_hair = slot_name == "WardrobeHair";
            let is_shoe = slot_name == "WardrobeFootwear";
            let safe_color = if is_hair {
                color
            } else {
                enforce_garment_albedo_floor(color)
            };
            let base_mat = StandardMaterial {
                base_color: safe_color,
                base_color_texture: Some(tex_set.diffuse.clone()),
                normal_map_texture: Some(tex_set.normal.clone()),
                metallic_roughness_texture: Some(tex_set.arm.clone()),
                occlusion_texture: Some(tex_set.arm.clone()),
                perceptual_roughness: roughness,
                metallic: if is_shoe { 0.02 } else { 0.0 },
                reflectance: if is_hair {
                    0.14
                } else if is_shoe {
                    0.34
                } else {
                    0.24
                },
                clearcoat: if is_shoe { 0.12 } else { 0.0 },
                clearcoat_perceptual_roughness: 0.30,
                alpha_mode: if is_hair {
                    AlphaMode::Mask(0.32)
                } else {
                    AlphaMode::Opaque
                },
                double_sided: !is_shoe,
                cull_mode: if is_shoe {
                    Some(bevy::render::render_resource::Face::Back)
                } else {
                    None
                },
                ..default()
            };

            let mut use_ogc = false;
            if allow_ogc
                && actor.is_lod0
                && let Some(data) = assets.ogc_cloth_cache.get(&mesh_idx)
                && data.has_free_cloth
                && !data.edges.is_empty()
            {
                let lin = safe_color.to_linear();
                let (job, ogc_mat) = create_ogc_garment_resources(
                    data,
                    actor_ent,
                    Vec3::new(0.25, 0.0, 0.95),
                    2.2,
                    (actor.dna.seed & 0xffff_ffff) as u32,
                    base_mat.clone(),
                    [lin.red, lin.green, lin.blue],
                    &mut buffers,
                    &mut ogc_materials,
                );
                commands.spawn((
                    Name::new(format!("{slot_name}_Ogc")),
                    Mesh3d(clean_handle.clone()),
                    MeshMaterial3d(ogc_mat),
                    skinned.clone(),
                    job,
                    CastMaterialPolished,
                    ModularWardrobeAttached,
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    ChildOf(parent_of_body),
                ));
                use_ogc = true;
            }

            if !use_ogc {
                let slot_kind = if is_hair {
                    1_u8
                } else if is_shoe {
                    2_u8
                } else {
                    0_u8
                };
                let mat_key = (slot_kind, quantize_color_key(safe_color));
                let mat_handle = if let Some(cached) = assets.wardrobe_material_cache.get(&mat_key)
                {
                    cached.clone()
                } else {
                    let h = materials.add(base_mat);
                    assets.wardrobe_material_cache.insert(mat_key, h.clone());
                    h
                };
                commands.spawn((
                    Name::new(slot_name),
                    Mesh3d(clean_handle),
                    MeshMaterial3d(mat_handle),
                    skinned.clone(),
                    CastMaterialPolished,
                    ModularWardrobeAttached,
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    ChildOf(parent_of_body),
                ));
            }
        }

        let mut body_cmd = commands.entity(body_ent);
        body_cmd.insert(ModularWardrobeAttached);
        if name.contains("CC0HumanLOD0Body") {
            body_cmd.insert(Cc0Lod0MorphTarget(actor_ent));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn polish_v35_character_materials(
    mut commands: Commands,
    mut portraits: ResMut<portrait::PortraitCache>,
    inverse: Res<Assets<bevy::mesh::skinning::SkinnedMeshInverseBindposes>>,
    skins: Query<&SkinnedMesh>,
    mut images: ResMut<Assets<Image>>,
    residents: Query<&LivingResidentActorRoot>,
    players: Query<(), With<PlayerCastActorRoot>>,
    parents: Query<&ChildOf>,
    actors: Query<&SimCastActor>,
    assets: Option<Res<CharacterCastAssets>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut tucked_sim_meshes: Local<HashMap<AssetId<Mesh>, Handle<Mesh>>>,
    mut cc0_skin_mat_cache: Local<HashMap<(u8, [u8; 3]), Handle<StandardMaterial>>>,
    mut candidates: Query<
        (
            Entity,
            Option<&Name>,
            &Mesh3d,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        Without<CastMaterialPolished>,
    >,
) {
    for (entity, name_opt, mesh_h, mut mat_h) in &mut candidates {
        let Some(actor_ent) = find_actor_ancestor(entity, &parents, &actors) else {
            continue;
        };
        let Ok(actor) = actors.get(actor_ent) else {
            continue;
        };
        let actor_seed = actor.dna.seed;
        let footwear = actor.dna.footwear_spec();
        let pcg_micro = (pcg_unit_f32(actor_seed, 19) - 0.5) * 0.08;
        let Some(orig_mat) = materials.get(&mat_h.0).cloned() else {
            continue;
        };
        let mesh_name = name_opt.map_or("", Name::as_str);
        let resident = residents.contains(actor_ent);
        let local_cast = resident || players.contains(actor_ent);
        let look = portrait::Look::new(&actor.dna, resident);
        if let Some(mut mesh) = meshes.get_mut(&mesh_h.0) {
            let _ = ensure_character_tangents(&mut mesh);
        }

        let mut fitted_body = false;
        let mut fitted_scalp = false;
        if local_cast
            && (mesh_name.contains("_Body")
                || mesh_name.contains("_Eyes")
                || mesh_name.contains("_HairCards")
                || mesh_name.contains("_ScalpCap")
                || mesh_name.contains("_Collar")
                || mesh_name.contains("_Coat")
                || (players.contains(actor_ent) && mesh_name.contains("_Trousers"))
                || mesh_name.contains("_Belt")
                || mesh_name.contains("_Boots"))
            && let Some(h) = portraits.variant(
                mesh_name,
                &mesh_h.0,
                &mut meshes,
                look,
                skins
                    .get(entity)
                    .ok()
                    .and_then(|s| inverse.get(&s.inverse_bindposes))
                    .map(|m| &m[..]),
            )
        {
            let mut entity = commands.entity(entity);
            entity.insert(Mesh3d(h));
            fitted_scalp = mesh_name.contains("_ScalpCap");
            if mesh_name.contains("_Body") {
                fitted_body = true;
                let face = portrait::Face::new(actor_ent, actor.dna);
                let weights = face.weights([0.; 5]).to_vec();
                entity.insert((face, bevy::mesh::morph::MeshMorphWeights::Value { weights }));
            } else if mesh_name.contains("_Trousers") {
                entity.insert((
                    shop_performance::pickup::Waistband(actor_ent),
                    bevy::mesh::morph::MeshMorphWeights::Value { weights: vec![0.] },
                ));
            } else if mesh_name.contains("_HairCards")
                && let Ok(skin) = skins.get(entity.id())
                && let Some(rest) = inverse.get(&skin.inverse_bindposes)
                && let Some(motion) = portrait::hair::Hair::new(&skin.joints, &rest[..])
            {
                entity.insert(motion);
            }
        }

        // For non-portrait HM08 actors (e.g. CharacterCast showcase or any unfitted fallback),
        // clone once and omit all concealed forefoot triangles (`y < 0.094 m`, inside closed
        // 133 mm ankle boots) while leaving the shared glTF asset untouched for `portrait.rs`.
        if !fitted_body && is_hm08_skin_mesh_name(mesh_name) {
            let clean_h = if let Some(cached) = tucked_sim_meshes.get(&mesh_h.0.id()) {
                Some(cached.clone())
            } else if let Some(mut clean) = meshes.get(&mesh_h.0).cloned() {
                let _ = tuck_hm08_concealed_foot_vertices(&mut clean);
                portrait::boot::covered_skin(&mut clean);
                let _ = ensure_character_tangents(&mut clean);
                let handle = meshes.add(clean);
                tucked_sim_meshes.insert(mesh_h.0.id(), handle.clone());
                Some(handle)
            } else {
                None
            };
            if let Some(handle) = clean_h {
                commands.entity(entity).insert(Mesh3d(handle));
            }
        }
        let mut polished = orig_mat;
        match classify_v35_mesh_slot(mesh_name) {
            V35MaterialSlot::Skin => {
                // Sculpted CC0 v3 bodies use calibrated Cycles-baked ARM roughness (`1.0` factor).
                // Fitted HM08 bodies retain their baked UVs and get local detail below.
                if mesh_name.contains("CC0Human") {
                    let spec = ResidentMeshAssembler::resolve_wardrobe_spec(
                        actor.dna,
                        14.0,
                        PrecipitationState::None,
                        18.0,
                        actor.working,
                    );
                    polished.base_color = spec.skin_color;
                    if let Some(ref ca) = assets {
                        polished.base_color_texture = Some(ca.skin_tex.diffuse.clone());
                        polished.normal_map_texture = Some(ca.skin_tex.normal.clone());
                        polished.metallic_roughness_texture = Some(ca.skin_tex.arm.clone());
                        polished.occlusion_texture = Some(ca.skin_tex.arm.clone());
                    }
                    polished.perceptual_roughness = 1.0;
                    polished.metallic = 0.0;
                    polished.reflectance = 0.36;
                    polished.diffuse_transmission = 0.16;
                    polished.thickness = 0.016;
                    polished.clearcoat = 0.06;
                    polished.clearcoat_perceptual_roughness = 0.34;
                } else {
                    polished.perceptual_roughness = (0.52 + pcg_micro * 0.5).clamp(0.46, 0.58);
                    polished.reflectance = 0.36;
                    polished.diffuse_transmission = 0.18;
                    polished.thickness = 0.018;
                    polished.clearcoat = 0.08;
                    polished.clearcoat_perceptual_roughness = 0.36;
                }
            }
            V35MaterialSlot::Eye => {
                if mesh_name.contains("CC0Human") {
                    polished.base_color = Color::WHITE;
                }
                polished.perceptual_roughness = 0.05;
                polished.reflectance = 0.62;
                polished.clearcoat = 0.98;
                polished.clearcoat_perceptual_roughness = 0.025;
            }
            V35MaterialSlot::HairCards => {
                polished.alpha_mode = AlphaMode::Mask(0.32);
                polished.double_sided = true;
                polished.cull_mode = None;
                // Spread fine card highlights across a wider lobe to reduce sparkle in motion.
                polished.perceptual_roughness = (0.53 + pcg_micro).clamp(0.48, 0.60);
                polished.reflectance = 0.36;
                polished.clearcoat = 0.04;
                polished.clearcoat_perceptual_roughness = 0.48;
            }
            V35MaterialSlot::ScalpCap => {
                polished.perceptual_roughness = 0.92;
                polished.reflectance = 0.12;
            }
            V35MaterialSlot::Boots => {
                let (tint, rough, coat) = footwear_pbr_finish(footwear, pcg_micro);
                let sobel = compute_sobel_sole_tread_relief(footwear, actor_seed);
                let base_lin = polished.base_color.to_linear();
                polished.base_color = Color::linear_rgba(
                    (base_lin.red * tint[0] * sobel.cavity_ao)
                        .clamp(GARMENT_DARK_ALBEDO_LINEAR_FLOOR, 1.4),
                    (base_lin.green * tint[1] * sobel.cavity_ao)
                        .clamp(GARMENT_DARK_ALBEDO_LINEAR_FLOOR, 1.4),
                    (base_lin.blue * tint[2] * sobel.cavity_ao)
                        .clamp(GARMENT_DARK_ALBEDO_LINEAR_FLOOR, 1.4),
                    base_lin.alpha,
                );
                polished.perceptual_roughness = (rough + sobel.roughness_delta).clamp(0.31, 0.90);
                polished.reflectance = (0.48 - sobel.roughness_delta * 0.4).clamp(0.32, 0.56);
                polished.clearcoat = coat.min(0.28);
                polished.clearcoat_perceptual_roughness = 0.32;
                polished.metallic = 0.04;
            }
            V35MaterialSlot::Garment => {
                let base_lin = polished.base_color.to_linear();
                polished.base_color = Color::linear_rgba(
                    (base_lin.red * actor.wardrobe_tint[0]).max(GARMENT_DARK_ALBEDO_LINEAR_FLOOR),
                    (base_lin.green * actor.wardrobe_tint[1]).max(GARMENT_DARK_ALBEDO_LINEAR_FLOOR),
                    (base_lin.blue * actor.wardrobe_tint[2]).max(0.052),
                    base_lin.alpha,
                );
                polished.perceptual_roughness = (0.78 + pcg_micro).clamp(0.70, 0.88);
                polished.reflectance = 0.28;
                polished.metallic = 0.0;
            }
        }

        if local_cast && mesh_name.starts_with("char_") {
            if mesh_name.contains("_Coat") || mesh_name.contains("_Trousers") {
                portraits.dress(
                    &mut polished,
                    &mut images,
                    look,
                    mesh_name.contains("_Coat"),
                );
                // Enforce physically plausible dark-garment albedo floor AFTER portrait cloth dye
                // so dark trousers/coats never crush to `RGB(0,0,0)` dead-black in daylight or dusk.
                polished.base_color = enforce_garment_albedo_floor(polished.base_color);
            }
            if mesh_name.contains("_Belt") {
                // The standing HM08 belt primitive contains the brass fasteners.
                polished.base_color = Color::srgb(0.49, 0.36, 0.21);
                polished.base_color_texture = None;
                polished.metallic_roughness_texture = None;
                polished.metallic = 0.54;
                polished.reflectance = 0.31;
                polished.clearcoat = 0.;
                polished.perceptual_roughness = 0.42;
            }
            if mesh_name.contains("_HairCards") {
                // Translucent cards read wall depth in the focus pass. Write
                // strand coverage into the depth prepass for the visible locks.
                if portraits.portrait_map(&mut polished, &mut images, true) {
                    let hair = ResidentMeshAssembler::pigment(actor.dna).1.to_linear();
                    polished.base_color = portrait::hair_tone(hair);
                }
                polished.alpha_mode = AlphaMode::Mask(portrait::HAIR_CUTOFF);
                // A clear varnish produces an almost white patch on the
                // fringe at grazing angles under the window bounce.
                polished.clearcoat = 0.;
                polished.specular_tint = Color::srgb(0.94, 0.798, 0.708);
                polished.reflectance = 0.204;
                polished.perceptual_roughness = 0.751;
                // Bevy 0.20.1 can skip the anisotropy basis on the
                // prepass-normal path. A zero bitangent reaching the
                // environment reflection contaminated the close-up.
                // Use the combed normal field under both render paths.
                polished.anisotropy_strength = 0.;
                polished.diffuse_transmission = 0.083;
                polished.metallic = 0.;
            }
            if mesh_name.contains("_ScalpCap") {
                let hair = ResidentMeshAssembler::pigment(actor.dna).1.to_linear();
                if fitted_scalp {
                    portraits.roots(&mut polished, &mut images, hair);
                } else {
                    polished.base_color = Color::linear_rgb(
                        0.36 * hair.red + 0.011,
                        0.36 * hair.green + 0.009,
                        0.36 * hair.blue + 0.009,
                    );
                    polished.base_color_texture = None;
                }
            }
            if mesh_name.contains("_Collar") || mesh_name.contains("_InnerKnit") {
                // Dye the scarf independently of the shell and undershirt.
                // The fitted collar has its own seam and repeating stitch coordinates.
                polished.base_color_texture = None;
                polished.occlusion_texture = None;
                polished.metallic_roughness_texture = None;
                polished.normal_map_texture = None;
                polished.metallic = 0.;
                polished.base_color =
                    enforce_garment_albedo_floor(Color::srgb(0.205, 0.160, 0.135));
                if mesh_name.contains("_Collar") {
                    portraits.knitted_edge(&mut polished, &mut images, look);
                    polished.base_color = enforce_garment_albedo_floor(polished.base_color);
                }
                polished.perceptual_roughness = 0.91;
            }
            if mesh_name.contains("_Eyes") {
                portraits.portrait_map(&mut polished, &mut images, false);
                polished.perceptual_roughness = 0.218;
                polished.reflectance = 0.49;
                polished.clearcoat = 0.61;
                polished.clearcoat_perceptual_roughness = 0.172;
            }
            if mesh_name.contains("_Body") {
                // Never redirect the base color unless the fitted mesh
                // carrying the matching second UV set was installed.
                if fitted_body {
                    portraits.complexion(&mut polished, &mut images, mesh_name);
                }
                // Apply the same relative pigment on the hands and the face.
                let skin = ResidentMeshAssembler::pigment(actor.dna).0.to_linear();
                let original = polished.base_color.to_linear();
                let relative = |x: f32| 0.21 + 0.79 * x.clamp(0.16, 1.21);
                polished.base_color = Color::linear_rgba(
                    original.red * relative(skin.red / 0.672),
                    original.green * relative(skin.green / 0.394),
                    original.blue * relative(skin.blue / 0.262),
                    original.alpha,
                );
                // Mix a broad skin response with a softer highlight
                // across the cheek and the tip of the nose.
                polished.diffuse_transmission = 0.073;
                polished.clearcoat = 0.039;
                polished.clearcoat_perceptual_roughness = 0.45;
                polished.reflectance = 0.378;
                polished.perceptual_roughness = 0.542;
                polished.metallic = 0.;
            }
        }
        mat_h.0 = if mesh_name.contains("CC0Human") {
            let is_eyes = mesh_name.contains("Eyes");
            if !is_eyes && actor.is_lod0 && mesh_name.contains("LOD0Body") {
                let skin_base = polished.base_color;
                let h = materials.add(polished);
                commands.entity(entity).insert(Cc0Lod0WrinkleBodyMat {
                    actor_ent,
                    base_skin_color: skin_base,
                    last_bucket: 0,
                });
                h
            } else {
                let slot_tag = if is_eyes { 4_u8 } else { 3_u8 };
                let key = (slot_tag, quantize_color_key(polished.base_color));
                if let Some(cached) = cc0_skin_mat_cache.get(&key) {
                    cached.clone()
                } else {
                    let h = materials.add(polished);
                    cc0_skin_mat_cache.insert(key, h.clone());
                    h
                }
            }
        } else {
            materials.add(polished)
        };
        commands.entity(entity).insert(CastMaterialPolished);
    }
}

fn drive_sim_cast_animations(
    mut commands: Commands,
    assets: Option<Res<CharacterCastAssets>>,
    parents: Query<&ChildOf>,
    mut actors: Query<(
        &mut SimCastActor,
        Option<&Cc0ProceduralRig>,
        Has<Cc0Lod2Rig>,
        Has<PlayerCastActorRoot>,
    )>,
    mut players: Query<
        (
            Entity,
            &mut AnimationPlayer,
            Option<&AnimationGraphHandle>,
            Option<&mut AnimationTransitions>,
        ),
        Without<Cc0AnimPaused>,
    >,
) {
    let Some(assets) = assets.as_deref() else {
        return;
    };

    for (player_ent, mut player, graph_opt, transitions_opt) in &mut players {
        let mut cur = player_ent;
        let mut found = None;
        for _ in 0..8 {
            if actors.contains(cur) {
                found = Some(cur);
                break;
            }
            if let Ok(c) = parents.get(cur) {
                cur = c.parent();
            } else {
                break;
            }
        }
        let Some(actor_ent) = found else {
            continue;
        };
        let Ok((mut actor, cc0_rig, is_lod2, visitor)) = actors.get_mut(actor_ent) else {
            continue;
        };

        if cc0_rig.is_some() {
            let (graph, _node) = if actor.is_lod0 {
                (&assets.lod0_graph, assets.lod0_idle_node)
            } else if is_lod2 {
                (&assets.lod2_graph, assets.lod2_idle_node)
            } else {
                (&assets.lod1_graph, assets.lod1_idle_node)
            };
            // Stop (rather than pause) glTF clip playback on procedural CC0 rigs so Bevy's
            // `AnimationSystems` never writes frozen `t=0` A-pose keyframes over `drive_cc0_skeletal_biomech`
            // bones on skipped LOD1/LOD2 cadence frames.
            player.stop_all();
            if graph_opt.is_none() || transitions_opt.is_none() {
                commands.entity(player_ent).insert((
                    AnimationGraphHandle(graph.clone()),
                    AnimationTransitions::new(),
                    Cc0AnimPaused,
                ));
            } else {
                commands.entity(player_ent).insert(Cc0AnimPaused);
            }
            actor.active_posture = Some(actor.desired_posture);
            continue;
        }

        // Cycles-baked MakeHuman HM08 full 12-clip motion-captured animation playback with
        // continuous velocity-coupled stride lock & smooth 0.34 s cross-fade!
        let bundle = assets.hm08(actor.archetype);
        let node = bundle.nodes[actor.desired_posture.clip_index()];
        let target_speed = compute_stride_locked_speed(
            actor.dna,
            actor.desired_posture,
            actor.move_speed_mps,
            actor.idle_speed_detune,
        );

        if graph_opt.is_none() || transitions_opt.is_none() || actor.active_posture.is_none() {
            // Snapping a root on restore also retires the old cross-fade. A
            // mid-stride F9 must start with planted feet in the restored pose.
            player.stop_all();
            let mut transitions = AnimationTransitions::new();
            let active = transitions.play(&mut player, node, Duration::ZERO).repeat();
            active.set_speed(target_speed);
            if actor.phase_offset_s > 0.0 {
                active.seek_to(actor.phase_offset_s);
            }
            commands
                .entity(player_ent)
                .insert((AnimationGraphHandle(bundle.graph.clone()), transitions));
            actor.active_posture = Some(actor.desired_posture);
        } else if let Some(mut transitions) = transitions_opt {
            if actor.active_posture != Some(actor.desired_posture) {
                let blend_s = match (actor.active_posture, actor.desired_posture) {
                    (Some(ActorPosture::WalkNatural), ActorPosture::ClimbStairs)
                    | (Some(ActorPosture::ClimbStairs), ActorPosture::WalkNatural) => 0.24,
                    (Some(ActorPosture::WalkNatural), ActorPosture::IdleRelaxed)
                        if visitor && actor.move_speed_mps > 0.16 =>
                    {
                        0.19
                    }
                    _ => 0.34,
                };
                transitions
                    .play(&mut player, node, Duration::from_secs_f32(blend_s))
                    .repeat()
                    .set_speed(target_speed);
                actor.active_posture = Some(actor.desired_posture);
            } else if let Some(active) = player.animation_mut(node) {
                active.set_speed(target_speed);
            }
        }
    }
}

/// Fallback for a rig still streaming and an inexpensive target for social attention.
/// Standing offsets are the midpoints from the inverse bind matrices of the HM08 skins.
pub(crate) fn acting_eye_position(actor: &SimCastActor, root: &GlobalTransform) -> Vec3 {
    let seated = matches!(
        actor.desired_posture,
        ActorPosture::SitTable | ActorPosture::SitReading
    );
    if seated {
        return root.translation()
            + Vec3::Y * crate::camera_lens::eye_height(actor.height_scale, true);
    }
    let (height, forward) = match actor.archetype {
        ActorArchetype::ClaireParisian => (1.556, 0.025),
        ActorArchetype::ElenaAlpine => (1.593, 0.025),
        ActorArchetype::JulienParisian => (1.698, 0.005),
        ActorArchetype::MarcusEngineer => (1.717, 0.001),
    };
    root.transform_point(Vec3::new(0.0, height, forward))
}

/// Current HM08 residents receive skeletal head/eye directives. Facial weights only
/// apply to an explicitly marked procedural body with the corresponding channels.
#[allow(clippy::too_many_arguments)]
fn sync_social_micro_acting_and_facs(
    time: Res<Time>,
    slm_cfg: Option<Res<SlmEndpointConfig>>,
    expedition: Option<Res<Expedition>>,
    gameplay_panel: Option<Res<crate::gameplay_panel::GameplayPanelState>>,
    life_hud: Option<Res<crate::life_sim_hud::LifeSimHudState>>,
    mut bridge: ResMut<SocialActingBridge>,
    mut groups: Option<ResMut<ActiveGroupSocialCircles>>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut speech: Local<Speaking>,
    cameras: Query<&GlobalTransform, With<Camera3d>>,
    mut actors: Query<(
        Entity,
        &mut SimCastActor,
        &GlobalTransform,
        Option<&LivingResidentActorRoot>,
        Option<&Visibility>,
        Has<Cc0ProceduralRig>,
        Has<PlayerCastActorRoot>,
        Has<CrowdCc0ActorTag>,
    )>,
    mut morph_bodies: Query<(&Cc0Lod0MorphTarget, &mut MorphWeights)>,
    mut wrinkle_mats: Query<(
        &mut Cc0Lod0WrinkleBodyMat,
        &MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let desired_url = slm_cfg
        .as_deref()
        .and_then(|c| c.url.as_deref())
        .map(str::trim)
        .filter(|url| !url.is_empty());
    // Initializing the resource must never create a second, transient worker.
    if bridge.configured_url.as_deref() != desired_url
        && (desired_url.is_none()
            || actors.iter().any(|(_, actor, _, _, visible, _, _, _)| {
                actor.is_lod0 && visible != Some(&Visibility::Hidden)
            }))
    {
        bridge.configured_url = desired_url.map(str::to_owned);
        bridge.adapter = SlmMicroActAdapter::new(bridge.configured_url.clone());
    }

    bridge.attention.clear();
    let t = time.elapsed_secs();
    let cam_pos_opt = cameras.iter().next().map(GlobalTransform::translation);
    // `sight_angles` max range is 5.0 m and LOD0 heroes sit within 18.0 m of focus, so crowd
    // citizens beyond 26.0 m cannot enter any LOD0 actor's sight cone (`18 + 5 < 26 m`).
    let max_social_crowd_d2 = 26.0_f32 * 26.0_f32;
    let mut actor_positions = Vec::with_capacity(64);
    let mut visitor = None;
    for (_, actor, gtf, resident, visible, _, player, is_crowd) in &actors {
        if visible == Some(&Visibility::Hidden) {
            continue;
        }
        if is_crowd
            && !actor.is_lod0
            && cam_pos_opt
                .is_some_and(|cp| gtf.translation().distance_squared(cp) > max_social_crowd_d2)
        {
            continue;
        }
        let id = resident.map_or(actor.dna.seed, |r| r.0);
        if player {
            visitor = Some(id);
        }
        actor_positions.push((id, acting_eye_position(actor, gtf)));
    }
    // Equal-distance ties should not change with ECS iteration order.
    actor_positions.sort_unstable_by_key(|p| p.0);

    let fallback_ledger = SocialLedger::default();
    let ledger = expedition
        .as_deref()
        .map_or(&fallback_ledger, |e| e.world.social_ledger());

    // The shop owns its own eye, mouth and gesture tracks. An old entry
    // in the journal must not keep talking during a different encounter.
    let at_counter = expedition
        .as_deref()
        .is_some_and(crate::shop_encounter::in_shop);
    let line = crate::gameplay_panel::spoken_line(
        at_counter,
        gameplay_panel.as_deref(),
        life_hud.as_deref(),
    );
    speech.hear(t, line);

    let mut nearby_scratch: Vec<(u64, f32)> = Vec::with_capacity(16);
    let mut facs_by_actor: HashMap<Entity, [f32; 24]> = HashMap::new();
    for (actor_ent, mut actor, gtf, resident, visible, procedural, is_player, _) in &mut actors {
        if !actor.is_lod0 || visible == Some(&Visibility::Hidden) {
            continue;
        }
        let me = resident.map_or(actor.dna.seed, |r| r.0);
        let my_pos = acting_eye_position(&actor, gtf);
        let to_local = gtf.rotation().inverse();
        nearby_scratch.clear();
        // A cold shoulder may interrupt a gaze chosen on a previous tick.
        // Other conversations and sight lines in the room are unaffected.
        let ignored = visitor.filter(|_| {
            resident.is_some() && expedition.as_deref().is_some_and(|e| e.visit.ignores(me))
        });
        for &(other_id, other_pos) in &actor_positions {
            if other_id == me || Some(other_id) == ignored {
                continue;
            }
            let local = to_local * (other_pos - my_pos);
            if crate::character_gaze::sight_angles(local).is_some() {
                nearby_scratch.push((other_id, local.length()));
            }
        }
        let traits = if resident.is_some() {
            Traits::from_stable_id(me)
        } else {
            Traits {
                sociability: ((actor.dna.gait_personality[3] as i32) * 80 / 127) as i8,
                curiosity: ((actor.dna.gait_personality[2] as i32) * 80 / 127) as i8,
                ..Default::default()
            }
        };
        let source = resident.and_then(|r| {
            let world = &expedition.as_deref()?.world;
            let id = world.agent_store().slot_for_stable_id(r.0)?;
            let warm = world.agent_store().get_warm(id)?;
            Some((world, id, warm))
        });
        let needs = source.map_or_else(NeedsPacked::default, |(world, id, warm)| {
            let mut needs = world.agent_needs(id);
            needs.hunger = warm.hunger;
            needs.fatigue = warm.fatigue;
            needs
        });
        let temperament = match source.map(|(_, _, warm)| warm.temperament) {
            Some(1) => Temperament::Industrious,
            Some(2) => Temperament::Easygoing,
            _ => Temperament::Steady,
        };
        let input = SocialActingInput {
            actor_stable_id: me,
            tick: source.map_or_else(|| (t * 6.0) as u64, |(world, _, _)| world.inhabitant_tick()),
            needs,
            traits,
            temperament,
            memory: source.and_then(|(world, id, _)| world.agent_memory_ring(id)),
            social: if resident.is_some() {
                ledger
            } else {
                &fallback_ledger
            },
            nearby_actors: &nearby_scratch,
            is_lod0_focus: true,
        };
        let mut dir = bridge.adapter.evaluate(&input);
        if ignored.is_some() && dir.gaze_target_id == ignored {
            dir.gaze_target_id = None;
        }

        if !is_player && !at_counter {
            if let Some(group_pose) = groups.as_deref().and_then(|g| g.member_pose_by_id.get(&me)) {
                dir.gaze_target_id = Some(group_pose.gaze_target_actor_id);
                for ch in 0..24 {
                    dir.facs_24[ch] = dir.facs_24[ch].max(group_pose.facs_24[ch]);
                }
                actor.vor_head_yaw_rad = group_pose.head_yaw_offset_rad;
            } else {
                let ambient = (procedural
                    && actor.desired_posture == ActorPosture::ConverseNatural)
                    .then(|| (t + actor.phase_offset_s).rem_euclid(4.2));
                dir = speech.face(me, dir, ambient);
            }
        }

        // Continuous smooth 15/min (0.25 Hz) physiological blink wave overriding discrete tick pulse
        let blink_phase = ((t * 0.25 + actor.phase_offset_s * 0.37).fract()).abs();
        let smooth_blink = if blink_phase < 0.045 {
            let u = blink_phase / 0.045;
            (u * std::f32::consts::PI).sin()
        } else {
            0.0
        };
        dir.facs_24[0] = dir.facs_24[0].max(smooth_blink);
        dir.facs_24[1] = dir.facs_24[1].max(smooth_blink);
        let wrinkle_4 =
            evaluate_facs_micro_wrinkle_zones_4(&dir.facs_24, f32::from(actor.dna.age_years));
        if let Some(ref mut g) = groups {
            g.micro_wrinkles_by_actor.insert(actor_ent, wrinkle_4);
        }
        if procedural {
            facs_by_actor.insert(actor_ent, dir.facs_24);
        } else {
            let angles = dir.gaze_target_id.and_then(|partner| {
                let index = actor_positions
                    .binary_search_by_key(&partner, |p| p.0)
                    .ok()?;
                crate::character_gaze::sight_angles(to_local * (actor_positions[index].1 - my_pos))
            });

            // Empty-handed shop staff check the nearest worktop between customers.
            // Use a real surface in their forward field. The pair's targeted gaze
            // still has the last word whenever a greeting or a handoff begins.
            let angles = angles.or_else(|| {
                if actor.working
                    && actor.desired_posture == ActorPosture::IdleRelaxed
                    && resident.is_some()
                    && expedition
                        .as_deref()
                        .is_some_and(crate::shop_encounter::in_shop)
                {
                    shop_performance::service_glance(
                        my_pos,
                        to_local,
                        &actor.nearby_furn_sdfs,
                        t + actor.phase_offset_s,
                    )
                } else {
                    None
                }
            });
            let reading = actor.desired_posture == ActorPosture::SitReading;
            bridge.attention.insert(
                actor_ent,
                crate::character_gaze::attention(angles, reading, actor.vor_head_yaw_rad),
            );
        }
        actor.micro_acting = dir;
    }

    // Push `24`-channel FACS weights (`18..42`) directly onto tagged `CC0HumanLOD0Body` & `CC0HumanLOD0Eyes`!
    for (target, mut mw) in &mut morph_bodies {
        let Some(f) = facs_by_actor.get(&target.0) else {
            continue;
        };
        let w = mw.weights_mut();
        if w.len() < 42 {
            continue;
        }
        w[18] = f[0]; // eyeBlinkLeft
        w[19] = f[1]; // eyeBlinkRight
        w[20] = f[18]; // eyeLookUpLeft
        w[21] = f[18]; // eyeLookUpRight
        w[22] = f[19]; // eyeLookDownLeft
        w[23] = f[19]; // eyeLookDownRight
        w[24] = (f[4] * 0.35 - f[2] * 0.25).clamp(0.0, 1.0); // eyeWideLeft
        w[25] = (f[4] * 0.35 - f[3] * 0.25).clamp(0.0, 1.0); // eyeWideRight
        w[26] = f[4]; // browInnerUp
        w[27] = f[6]; // browDownLeft
        w[28] = f[7]; // browDownRight
        w[29] = f[5]; // browOuterUpLeft
        w[30] = f[5]; // browOuterUpRight
        w[31] = f[12]; // jawOpen
        w[32] = f[8]; // mouthSmileLeft
        w[33] = f[9]; // mouthSmileRight
        w[34] = f[10]; // mouthFrownLeft
        w[35] = f[11]; // mouthFrownRight
        w[36] = f[21]; // mouthPucker
        w[37] = (f[12] * 0.45 + f[21] * 0.30).clamp(0.0, 1.0); // mouthFunnel
        w[38] = (f[20] * 0.15).clamp(0.0, 0.5); // cheekPuff
        w[39] = f[13]; // cheekSquintLeft
        w[40] = f[14]; // cheekSquintRight
        w[41] = f[15]; // noseSneerLeft
    }

    // Apply `4`-zone dynamic FACS micro-wrinkle expression shading modulation (`forehead_brow`,
    // `glabellar_frown`, `crows_feet_squint`, `nasolabial_smile`) onto LOD0 hero skin materials!
    if let (Some(g), Some(mats)) = (groups.as_deref(), materials.as_deref_mut()) {
        for (mut wm, mat_h) in &mut wrinkle_mats {
            let Some(&zones) = g.micro_wrinkles_by_actor.get(&wm.actor_ent) else {
                continue;
            };
            let mean_w = (zones[0] + zones[1] + zones[2] + zones[3]) * 0.25;
            let peak_w = zones[0].max(zones[1]).max(zones[2]).max(zones[3]);
            let bucket = ((peak_w * 16.0).round() as u8).min(16);
            if bucket != wm.last_bucket
                && let Some(mut mat) = mats.get_mut(&mat_h.0)
            {
                wm.last_bucket = bucket;
                let cavity = 1.0 - (0.032 * mean_w + 0.018 * peak_w).clamp(0.0, 0.055);
                let lin = wm.base_skin_color.to_linear();
                mat.base_color = Color::linear_rgba(
                    lin.red * cavity,
                    lin.green * cavity,
                    lin.blue * cavity,
                    lin.alpha,
                );
                mat.clearcoat_perceptual_roughness = (0.34 + 0.16 * peak_w).clamp(0.32, 0.54);
                mat.reflectance = (0.36 - 0.045 * mean_w).clamp(0.28, 0.38);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct PrecomputedActorBiomech {
    ph: f32,
    walk_sin: f32,
    walk_cos: f32,
    walk2_sin_abs: f32,
    walking: bool,
    seated: bool,
    reading: bool,
    has_prop: bool,
    heel_pitch: f32,
    breath_024: f32,
    slouch: f32,
    vor_head_yaw_rad: f32,
    eye_pitch_facs: f32,
    jaw_rad: f32,
    seat_drop: f32,
    splay_l: f32,
    splay_r: f32,
    handoff_reach_w: f32,
    ik_reach_l: f32,
    ik_reach_r: f32,
}

/// Captures rest bone poses on spawn and drives `72`-joint / `38`-joint skeletal gait,
/// ZMP seated posture (`zeroclip_v14` 4-probe foot clearance + two-stage arm IK), `0.24 Hz`
/// breathing, and live `compute_vor_gaze_v13` eyeball/neck/head tracking with distance &
/// camera-frustum cadence throttling for mid/far crowd agents (`> 22..35..65 m`)!
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn drive_cc0_skeletal_biomech(
    mut commands: Commands,
    time: Res<Time>,
    mut frame_tick: Local<u32>,
    mut eval_cache: Local<rustc_hash::FxHashMap<Entity, Option<PrecomputedActorBiomech>>>,
    handoffs: Option<Res<ActiveTwoActorHandoffs>>,
    cameras: Query<&GlobalTransform, With<Camera3d>>,
    parents: Query<&ChildOf>,
    actors: Query<
        (
            Entity,
            &SimCastActor,
            &Transform,
            Option<&LivingResidentActorRoot>,
            Option<&Visibility>,
            Has<CrowdCc0ActorTag>,
        ),
        Without<Cc0BoneRest>,
    >,
    cc0_rigs: Query<(), With<Cc0ProceduralRig>>,
    unbound_bones: Query<
        (Entity, &Name, &Transform),
        (Without<Cc0BoneRest>, Or<(Added<Name>, Added<ChildOf>)>),
    >,
    mut bones: Query<(&mut Cc0BoneRest, &mut Transform)>,
) {
    *frame_tick = frame_tick.wrapping_add(1);
    let tick_n = *frame_tick;

    for (ent, name, tf) in &unbound_bones {
        if let Some(role) = Cc0BoneRole::from_name(name.as_str())
            && let Some(actor_ent) = find_actor_ancestor_any(ent, &parents, &cc0_rigs)
        {
            commands.entity(ent).insert(Cc0BoneRest {
                actor_ent,
                role,
                rot: tf.rotation,
                pos: tf.translation,
                posed_once: false,
            });
        }
    }

    let cam_pose = cameras.iter().next().map(|gtf| {
        (
            gtf.translation(),
            gtf.forward().as_vec3().normalize_or(Vec3::NEG_Z),
        )
    });
    let t = time.elapsed_secs();
    eval_cache.clear();

    let compute_actor_eval = |actor: &SimCastActor,
                              res_opt: Option<&LivingResidentActorRoot>|
     -> PrecomputedActorBiomech {
        let actor_stable_id = res_opt.map_or(actor.dna.seed, |r| r.0);
        let handoff_reach_w = handoffs
            .as_deref()
            .and_then(|h| h.actor_state(actor_stable_id))
            .map_or(0.0, |(w, _, _)| w);
        let ph = t + actor.phase_offset_s;
        let stride_speed = compute_stride_locked_speed(
            actor.dna,
            actor.desired_posture,
            actor.move_speed_mps,
            actor.idle_speed_detune,
        );
        let walk_cycle = ph * stride_speed * 4.8;
        let (walk_sin, walk_cos) = walk_cycle.sin_cos();
        let walk2_sin_abs = (walk_cycle * 2.0).sin().abs();
        let walking = actor.desired_posture.is_locomotion() && actor.move_speed_mps > 0.12;
        let seated = matches!(
            actor.desired_posture,
            ActorPosture::SitTable | ActorPosture::SitReading
        );
        let reading = matches!(actor.desired_posture, ActorPosture::SitReading);
        let has_prop = actor.desired_held_prop != ActorHeldProp::None;
        let fw = actor.dna.footwear_spec();
        let heel_pitch = (fw.heel_height_mm / 100.0 * 0.24).clamp(0.0, 0.28);
        let breath_024 = (std::f32::consts::TAU * 0.24 * ph).sin();
        let slouch = (f32::from(actor.dna.age_years.saturating_sub(55)) / 40.0) * 0.06;
        let seat_drop = if seated {
            actor
                .seat_affordance
                .as_ref()
                .map_or(-0.42, |s| (s.seat_surface_y - 0.90).clamp(-0.52, -0.32))
        } else {
            0.0
        };
        let (splay_l, splay_r) = if seated {
            (
                project_seated_thigh_splay_rad(actor, -1.0),
                project_seated_thigh_splay_rad(actor, 1.0),
            )
        } else {
            (0.0, 0.0)
        };
        let solve_arm_reach = |sgn: f32| -> f32 {
            let shoulder = sandbox_world::zeroclip_v14::Vec3::new(sgn * 0.18, 0.0, 1.38);
            let wrist_t = if seated {
                sandbox_world::zeroclip_v14::Vec3::new(sgn * 0.16, 0.34, 0.78)
            } else {
                sandbox_world::zeroclip_v14::Vec3::new(sgn * 0.24, 0.14, 0.86)
            };
            let torso_obs = [CapsuleSdf {
                a: sandbox_world::zeroclip_v14::Vec3::new(0.0, 0.0, 0.92),
                b: sandbox_world::zeroclip_v14::Vec3::new(0.0, 0.0, 1.40),
                radius: 0.145,
            }];
            let ik = solve_twostage_zeroclip_arm_ik(
                shoulder,
                wrist_t,
                0.26,
                0.25,
                sandbox_world::zeroclip_v14::Vec3::new(sgn * 0.4, -0.5, -0.3),
                0.0,
                0.045,
                0.015,
                0.08,
                &torso_obs,
            );
            (0.36 + (ik.elbow.y - shoulder.y).abs() * 0.5).clamp(0.24, 0.58)
        };
        let (ik_reach_l, ik_reach_r) = if seated || has_prop {
            (solve_arm_reach(-1.0), solve_arm_reach(1.0))
        } else {
            (0.0, 0.0)
        };
        PrecomputedActorBiomech {
            ph,
            walk_sin,
            walk_cos,
            walk2_sin_abs,
            walking,
            seated,
            reading,
            has_prop,
            heel_pitch,
            breath_024,
            slouch,
            vor_head_yaw_rad: actor.vor_head_yaw_rad,
            eye_pitch_facs: (actor.micro_acting.facs_24[19] - actor.micro_acting.facs_24[18])
                * 0.14,
            jaw_rad: (actor.micro_acting.facs_24[12] * 0.26).clamp(0.0, 0.32),
            seat_drop,
            splay_l,
            splay_r,
            handoff_reach_w,
            ik_reach_l,
            ik_reach_r,
        }
    };

    for (actor_ent, actor, actor_tf, res_opt, vis_opt, is_crowd) in &actors {
        if !cc0_rigs.contains(actor_ent) {
            continue;
        }
        if vis_opt == Some(&Visibility::Hidden) {
            eval_cache.insert(actor_ent, None);
            continue;
        }
        let cadence = if !is_crowd || actor.is_lod0 {
            1_u32
        } else if let Some((cam_pos, cam_fwd)) = cam_pose {
            let to_actor = (actor_tf.translation + Vec3::Y * 1.0) - cam_pos;
            let d2 = to_actor.length_squared();
            let in_frustum = d2 < 16.0 || (to_actor.normalize_or_zero().dot(cam_fwd) >= -0.25);
            if !in_frustum {
                8
            } else if d2 > 36.0 * 36.0 {
                4
            } else if d2 > 22.0 * 22.0 {
                2
            } else {
                1
            }
        } else {
            2
        };
        let active_this_frame =
            cadence <= 1 || ((tick_n.wrapping_add(actor_ent.index_u32())) & (cadence - 1)) == 0;
        let eval = active_this_frame.then(|| compute_actor_eval(actor, res_opt));
        eval_cache.insert(actor_ent, eval);
    }

    for (mut rest, mut tf) in &mut bones {
        let eval = match eval_cache.get(&rest.actor_ent).copied() {
            Some(Some(ev)) => ev,
            Some(None) if rest.posed_once => continue,
            _ => {
                let Ok((_, actor, _, res_opt, _, _)) = actors.get(rest.actor_ent) else {
                    continue;
                };
                let ev = compute_actor_eval(actor, res_opt);
                eval_cache.insert(rest.actor_ent, Some(ev));
                ev
            }
        };
        if !rest.posed_once {
            rest.posed_once = true;
        }
        if rest.role == Cc0BoneRole::SpineNeutral {
            continue;
        }

        let (delta_pos, delta_rot) = match rest.role {
            Cc0BoneRole::Hips => {
                if eval.seated {
                    (Vec3::new(0.0, eval.seat_drop, 0.02), Quat::IDENTITY)
                } else if eval.walking {
                    let bob = eval.walk2_sin_abs * 0.026;
                    let sway = eval.walk_sin * 0.018;
                    (
                        Vec3::new(sway, bob, 0.0),
                        Quat::from_rotation_y(eval.walk_cos * 0.06),
                    )
                } else {
                    (Vec3::ZERO, Quat::IDENTITY)
                }
            }
            Cc0BoneRole::ChestOrSpine2 => {
                let breath_pitch = eval.breath_024 * 0.028 + eval.slouch;
                let counter_yaw = if eval.walking {
                    -eval.walk_cos * 0.075
                } else {
                    0.0
                };
                (
                    Vec3::ZERO,
                    Quat::from_rotation_x(breath_pitch) * Quat::from_rotation_y(counter_yaw),
                )
            }
            Cc0BoneRole::Neck => {
                let yaw = eval.vor_head_yaw_rad * 0.45;
                let breath_nod = eval.breath_024 * 0.012;
                (
                    Vec3::ZERO,
                    Quat::from_rotation_y(yaw) * Quat::from_rotation_x(breath_nod),
                )
            }
            Cc0BoneRole::Head => {
                let ambient = if eval.reading {
                    0.0
                } else {
                    (std::f32::consts::TAU * 0.11 * eval.ph).sin() * 0.10
                };
                let yaw = (eval.vor_head_yaw_rad * 0.55 + ambient).clamp(-0.26, 0.26);
                let roll = (std::f32::consts::TAU * 0.16 * eval.ph + 0.7).sin() * 0.028;
                let pitch = if eval.reading {
                    0.22
                } else {
                    eval.breath_024 * 0.016
                };
                (
                    Vec3::ZERO,
                    Quat::from_rotation_y(yaw)
                        * Quat::from_rotation_z(roll)
                        * Quat::from_rotation_x(pitch),
                )
            }
            Cc0BoneRole::Eye => {
                let saccade = (std::f32::consts::TAU * 0.35 * eval.ph).sin() * 0.08;
                let eye_yaw = (eval.vor_head_yaw_rad * 0.65 + saccade).clamp(-0.28, 0.28);
                let eye_pitch = if eval.reading {
                    0.18
                } else {
                    eval.eye_pitch_facs
                };
                (
                    Vec3::ZERO,
                    Quat::from_rotation_z(eye_yaw) * Quat::from_rotation_x(-eye_pitch),
                )
            }
            Cc0BoneRole::Jaw => (Vec3::ZERO, Quat::from_rotation_x(-eval.jaw_rad)),
            Cc0BoneRole::LThigh => {
                if eval.seated {
                    (
                        Vec3::ZERO,
                        Quat::from_rotation_x(1.42) * Quat::from_rotation_z(-eval.splay_l),
                    )
                } else if eval.walking {
                    (Vec3::ZERO, Quat::from_rotation_x(eval.walk_sin * 0.42))
                } else {
                    (Vec3::ZERO, Quat::IDENTITY)
                }
            }
            Cc0BoneRole::RThigh => {
                if eval.seated {
                    (
                        Vec3::ZERO,
                        Quat::from_rotation_x(1.42) * Quat::from_rotation_z(eval.splay_r),
                    )
                } else if eval.walking {
                    (Vec3::ZERO, Quat::from_rotation_x(-eval.walk_sin * 0.42))
                } else {
                    (Vec3::ZERO, Quat::IDENTITY)
                }
            }
            Cc0BoneRole::LShin => {
                if eval.seated {
                    (Vec3::ZERO, Quat::from_rotation_x(-1.42))
                } else if eval.walking {
                    let bend = eval.walk_cos.max(0.0) * 0.56;
                    (Vec3::ZERO, Quat::from_rotation_x(-bend))
                } else {
                    (Vec3::ZERO, Quat::IDENTITY)
                }
            }
            Cc0BoneRole::RShin => {
                if eval.seated {
                    (Vec3::ZERO, Quat::from_rotation_x(-1.42))
                } else if eval.walking {
                    let bend = (-eval.walk_cos).max(0.0) * 0.56;
                    (Vec3::ZERO, Quat::from_rotation_x(-bend))
                } else {
                    (Vec3::ZERO, Quat::IDENTITY)
                }
            }
            Cc0BoneRole::Foot => (Vec3::ZERO, Quat::from_rotation_x(-eval.heel_pitch)),
            Cc0BoneRole::LUpperArm | Cc0BoneRole::RUpperArm => {
                let is_right = rest.role == Cc0BoneRole::RUpperArm;
                let sgn = if is_right { 1.0_f32 } else { -1.0_f32 };
                let base_adduct = Quat::from_rotation_z(sgn * (0.56 - eval.breath_024 * 0.02));
                if is_right && eval.handoff_reach_w > 0.01 {
                    let reach_fwd = 0.82 * eval.handoff_reach_w;
                    let adduct = 0.56 * (1.0 - 0.30 * eval.handoff_reach_w);
                    (
                        Vec3::ZERO,
                        Quat::from_rotation_z(sgn * adduct) * Quat::from_rotation_x(reach_fwd),
                    )
                } else if eval.seated || eval.has_prop {
                    let reach_fwd = if is_right {
                        eval.ik_reach_r
                    } else {
                        eval.ik_reach_l
                    };
                    (
                        Vec3::ZERO,
                        Quat::from_rotation_z(sgn * 0.50) * Quat::from_rotation_x(reach_fwd),
                    )
                } else if eval.walking {
                    let swing = sgn * eval.walk_sin * 0.28;
                    (Vec3::ZERO, base_adduct * Quat::from_rotation_x(swing))
                } else {
                    (Vec3::ZERO, base_adduct)
                }
            }
            Cc0BoneRole::LForearm | Cc0BoneRole::RForearm => {
                let is_right = rest.role == Cc0BoneRole::RForearm;
                let bend = if is_right && eval.handoff_reach_w > 0.01 {
                    0.18 + 0.72 * eval.handoff_reach_w
                } else if eval.seated || eval.has_prop {
                    0.88
                } else if eval.walking {
                    let fwd = if is_right {
                        eval.walk_sin.max(0.0)
                    } else {
                        (-eval.walk_sin).max(0.0)
                    };
                    0.22 + fwd * 0.22
                } else {
                    0.18
                };
                (Vec3::ZERO, Quat::from_rotation_x(bend))
            }
            Cc0BoneRole::SpineNeutral => (Vec3::ZERO, Quat::IDENTITY),
        };

        tf.translation = rest.pos + delta_pos;
        tf.rotation = (rest.rot * delta_rot).normalize();
    }
}

/// Keeps `OgcClothSimJob::obstacles` synchronized with live animated `LOD0` joint capsules
/// (`GlobalTransform`s for hips, chest, neck, head, arms, thighs, shins) and nearby
/// `FurnAffordanceSDF` obstacles every frame (`0` GPU->CPU readback!).
fn sync_ogc_cloth_obstacles(
    actors: Query<(&SimCastActor, &GlobalTransform)>,
    children_q: Query<&Children>,
    bone_nodes: Query<(&Name, &GlobalTransform), Without<OgcClothSimJob>>,
    mut jobs: Query<&mut OgcClothSimJob>,
) {
    let mut actor_obs_cache: HashMap<Entity, Vec<OgcCapsuleObstacle>> = HashMap::new();
    let mut bone_positions: HashMap<String, Vec3> = HashMap::with_capacity(20);
    let mut stack: Vec<Entity> = Vec::with_capacity(64);

    for mut job in &mut jobs {
        let obs = if let Some(cached) = actor_obs_cache.get(&job.actor_root) {
            cached.clone()
        } else {
            let Ok((actor, gtf)) = actors.get(job.actor_root) else {
                continue;
            };
            let world_from_local = gtf.to_matrix();
            let local_from_world = world_from_local.inverse();

            bone_positions.clear();
            stack.clear();
            stack.push(job.actor_root);
            while let Some(cur) = stack.pop() {
                if let Ok((name, b_gtf)) = bone_nodes.get(cur) {
                    let n = name.as_str();
                    if matches!(
                        n,
                        "Hips"
                            | "Spine"
                            | "Spine1"
                            | "Spine2"
                            | "Chest"
                            | "Neck"
                            | "Head"
                            | "L_UpperArm"
                            | "L_Forearm"
                            | "L_Hand"
                            | "R_UpperArm"
                            | "R_Forearm"
                            | "R_Hand"
                            | "L_Thigh"
                            | "L_Shin"
                            | "L_Foot"
                            | "R_Thigh"
                            | "R_Shin"
                            | "R_Foot"
                    ) {
                        bone_positions.insert(
                            n.to_string(),
                            local_from_world.transform_point3(b_gtf.translation()),
                        );
                    }
                }
                if let Ok(children) = children_q.get(cur) {
                    stack.extend(children.iter());
                }
            }

            let mut built = build_live_body_capsules_from_bones(actor.height_scale, |name| {
                bone_positions.get(name).copied()
            });
            if let Some(ref seat) = actor.seat_affordance {
                append_furn_affordance_capsules(seat, world_from_local, &mut built);
            }
            for furn in &actor.nearby_furn_sdfs {
                append_furn_affordance_capsules(furn, world_from_local, &mut built);
            }
            if actor.desired_held_prop != ActorHeldProp::None {
                let contact_kind = match actor.desired_held_prop {
                    ActorHeldProp::EspressoCup => HeldPropContactKind::AmberCarafe,
                    ActorHeldProp::CastIronSkillet | ActorHeldProp::WoodenTastingSpoon => {
                        HeldPropContactKind::CopperSoupTureen
                    }
                    _ => HeldPropContactKind::BistroServingTray,
                };
                let hand_local = bone_positions.get("R_Hand").copied().unwrap_or(Vec3::new(
                    0.16,
                    0.98 * actor.height_scale,
                    0.34,
                ));
                let hand_zup = ZVec3::from_y_up(hand_local.to_array());
                let prop_cap = HeldPropClothCapsule::from_hand_sweep(
                    contact_kind,
                    hand_zup,
                    hand_zup,
                    ZVec3::X,
                );
                let cap = prop_cap.capsule_at(1.0);
                let a_yup = cap.a.to_y_up();
                let b_yup = cap.b.to_y_up();
                built.push(OgcCapsuleObstacle {
                    a: [a_yup[0], a_yup[1], a_yup[2], 1.0],
                    b_radius: [
                        b_yup[0],
                        b_yup[1],
                        b_yup[2],
                        cap.radius + OGC_HELD_PROP_MIN_CLEARANCE_M,
                    ],
                });
            }
            built.truncate(32);
            actor_obs_cache.insert(job.actor_root, built.clone());
            built
        };
        job.obstacles = obs;
    }
}

fn spawn_briefcase_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    p: &HeldPropAssets,
) {
    let rot = hand_socket_rotation(
        Vec3::new(0.140, -0.767, 0.626),
        Vec3::new(0.3175, 0.633, 0.705),
    );
    let root = commands
        .spawn((
            Name::new("HeldProp_Briefcase"),
            ActorHandPropSocket {
                actor_ent,
                kind: HeldPropKind::Briefcase,
                base_rot: rot,
                pendulum: Some(PropPendulum1Dof::briefcase_default()),
            },
            Transform::from_translation(
                Vec3::new(0.0, 0.055, 0.0) + rot * Vec3::new(-0.042, 0.0, 0.0),
            )
            .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    let parts = [
        (p.case_handle_bar.clone(), p.mat_leather.clone(), Vec3::ZERO),
        (
            p.case_handle_post.clone(),
            p.mat_brass.clone(),
            Vec3::new(0.0, -0.025, -0.052),
        ),
        (
            p.case_handle_post.clone(),
            p.mat_brass.clone(),
            Vec3::new(0.0, -0.025, 0.052),
        ),
        (
            p.case_body.clone(),
            p.mat_leather.clone(),
            Vec3::new(0.0, -0.184, 0.0),
        ),
        (
            p.case_flap.clone(),
            p.mat_leather.clone(),
            Vec3::new(0.0, -0.090, 0.0),
        ),
        (
            p.case_strap.clone(),
            p.mat_leather.clone(),
            Vec3::new(0.0, -0.184, -0.115),
        ),
        (
            p.case_strap.clone(),
            p.mat_leather.clone(),
            Vec3::new(0.0, -0.184, 0.115),
        ),
        (
            p.case_clasp.clone(),
            p.mat_brass.clone(),
            Vec3::new(0.0, -0.132, -0.115),
        ),
        (
            p.case_clasp.clone(),
            p.mat_brass.clone(),
            Vec3::new(0.0, -0.132, 0.115),
        ),
    ];
    for (mesh, mat, offset) in parts {
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            CastMaterialPolished,
            Transform::from_translation(offset),
            ChildOf(root),
        ));
    }
}

fn spawn_trekking_pole_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    p: &HeldPropAssets,
) {
    let base_rot = hand_socket_rotation(
        Vec3::new(0.253, -0.447, 0.858),
        Vec3::new(-0.028, 0.883, 0.468),
    );
    let rot = base_rot * Quat::from_rotation_x(0.16);
    let root = commands
        .spawn((
            Name::new("HeldProp_TrekkingPole"),
            ActorHandPropSocket {
                actor_ent,
                kind: HeldPropKind::TrekkingPole,
                base_rot: rot,
                pendulum: None,
            },
            Transform::from_translation(Vec3::new(0.0, 0.055, 0.0)).with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    let parts = [
        (
            p.pole_grip.clone(),
            p.mat_leather.clone(),
            Vec3::new(0.0, 0.01, 0.0),
            Quat::IDENTITY,
        ),
        (
            p.pole_collar.clone(),
            p.mat_brass.clone(),
            Vec3::new(0.0, 0.068, 0.0),
            Quat::IDENTITY,
        ),
        (
            p.pole_shaft.clone(),
            p.mat_aluminum.clone(),
            Vec3::new(0.0, -0.52, 0.0),
            Quat::IDENTITY,
        ),
        (
            p.pole_basket.clone(),
            p.mat_leather.clone(),
            Vec3::new(0.0, -0.94, 0.0),
            Quat::IDENTITY,
        ),
        (
            p.pole_tip.clone(),
            p.mat_aluminum.clone(),
            Vec3::new(0.0, -1.015, 0.0),
            Quat::from_rotation_x(std::f32::consts::PI),
        ),
    ];
    for (mesh, mat, offset, r) in parts {
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            CastMaterialPolished,
            Transform::from_translation(offset).with_rotation(r),
            ChildOf(root),
        ));
    }
}

fn spawn_espresso_cup_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    p: &HeldPropAssets,
) {
    let rot = hand_socket_rotation(
        Vec3::new(-0.057, 0.187, 0.981),
        Vec3::new(-0.550, 0.814, -0.187),
    );
    let root = commands
        .spawn((
            Name::new("HeldProp_EspressoCup"),
            ActorHandPropSocket {
                actor_ent,
                kind: HeldPropKind::EspressoCup,
                base_rot: rot,
                pendulum: None,
            },
            Transform::from_translation(
                Vec3::new(0.0, 0.050, 0.0) + rot * Vec3::new(0.015, 0.024, 0.02),
            )
            .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    for (mesh, mat, offset) in [
        (p.cup_body.clone(), p.mat_pages.clone(), Vec3::ZERO),
        (
            p.cup_crema.clone(),
            p.mat_espresso.clone(),
            Vec3::new(0.0, 0.028, 0.0),
        ),
        (
            p.cup_handle.clone(),
            p.mat_pages.clone(),
            Vec3::new(-0.040, 0.002, 0.0),
        ),
    ] {
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            CastMaterialPolished,
            Transform::from_translation(offset),
            ChildOf(root),
        ));
    }
}

fn spawn_open_book_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    p: &HeldPropAssets,
) {
    let base_rot = hand_socket_rotation(
        Vec3::new(0.191, 0.322, 0.927),
        Vec3::new(0.076, 0.937, -0.341),
    );
    let rot = base_rot * Quat::from_rotation_x(-0.42);
    let root = commands
        .spawn((
            Name::new("HeldProp_OpenBook"),
            ActorHandPropSocket {
                actor_ent,
                kind: HeldPropKind::OpenBook,
                base_rot: rot,
                pendulum: None,
            },
            Transform::from_translation(
                Vec3::new(0.0, 0.052, 0.0) + rot * Vec3::new(-0.085, 0.032, 0.04),
            )
            .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    let tilt = 0.36_f32;
    let parts = [
        (
            p.book_spine.clone(),
            p.mat_book_cover.clone(),
            Vec3::new(0.0, -0.004, 0.0),
            Quat::IDENTITY,
        ),
        (
            p.book_cover.clone(),
            p.mat_book_cover.clone(),
            Vec3::new(-0.068, 0.018, 0.0),
            Quat::from_rotation_z(-tilt),
        ),
        (
            p.book_cover.clone(),
            p.mat_book_cover.clone(),
            Vec3::new(0.068, 0.018, 0.0),
            Quat::from_rotation_z(tilt),
        ),
        (
            p.book_pages.clone(),
            p.mat_pages.clone(),
            Vec3::new(-0.064, 0.026, 0.0),
            Quat::from_rotation_z(-tilt),
        ),
        (
            p.book_pages.clone(),
            p.mat_pages.clone(),
            Vec3::new(0.064, 0.026, 0.0),
            Quat::from_rotation_z(tilt),
        ),
    ];
    for (mesh, mat, offset, r) in parts {
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            CastMaterialPolished,
            Transform::from_translation(offset).with_rotation(r),
            ChildOf(root),
        ));
    }
}

fn spawn_cast_iron_skillet_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    p: &HeldPropAssets,
) {
    let rot = hand_socket_rotation(
        Vec3::new(0.152, -0.766, 0.624),
        Vec3::new(0.320, 0.636, 0.702),
    );
    let root = commands
        .spawn((
            Name::new("HeldProp_CastIronSkillet"),
            ActorHandPropSocket {
                actor_ent,
                kind: HeldPropKind::CastIronSkillet,
                base_rot: rot,
                pendulum: None,
            },
            Transform::from_translation(
                Vec3::new(0.0, 0.052, 0.0) + rot * Vec3::new(0.0, 0.025, 0.04),
            )
            .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    for (mesh, mat, offset) in [
        (
            p.skillet_handle.clone(),
            p.mat_cast_iron.clone(),
            Vec3::new(0.0, 0.010, 0.075),
        ),
        (
            p.skillet_pan.clone(),
            p.mat_cast_iron.clone(),
            Vec3::new(0.0, 0.0, 0.255),
        ),
        (
            p.skillet_sear.clone(),
            p.mat_sear_jus.clone(),
            Vec3::new(0.0, 0.016, 0.255),
        ),
    ] {
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            CastMaterialPolished,
            Transform::from_translation(offset),
            ChildOf(root),
        ));
    }
}

fn spawn_wooden_tasting_spoon_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    p: &HeldPropAssets,
) {
    let rot = hand_socket_rotation(
        Vec3::new(-0.081, -0.104, 0.991),
        Vec3::new(0.519, 0.845, 0.132),
    );
    let root = commands
        .spawn((
            Name::new("HeldProp_WoodenTastingSpoon"),
            ActorHandPropSocket {
                actor_ent,
                kind: HeldPropKind::WoodenTastingSpoon,
                base_rot: rot,
                pendulum: None,
            },
            Transform::from_translation(
                Vec3::new(0.0, 0.050, 0.0) + rot * Vec3::new(0.0, 0.018, 0.02),
            )
            .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    for (mesh, mat, offset) in [
        (
            p.spoon_shaft.clone(),
            p.mat_olivewood.clone(),
            Vec3::new(0.0, 0.0, 0.095),
        ),
        (
            p.spoon_bowl.clone(),
            p.mat_olivewood.clone(),
            Vec3::new(0.0, -0.003, 0.235),
        ),
    ] {
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            CastMaterialPolished,
            Transform::from_translation(offset),
            ChildOf(root),
        ));
    }
}

fn spawn_woven_market_tote_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    p: &HeldPropAssets,
) {
    let rot = hand_socket_rotation(
        Vec3::new(0.221, -0.827, 0.517),
        Vec3::new(0.340, 0.562, 0.754),
    );
    let root = commands
        .spawn((
            Name::new("HeldProp_WovenMarketTote"),
            ActorHandPropSocket {
                actor_ent,
                kind: HeldPropKind::WovenMarketTote,
                base_rot: rot,
                pendulum: Some(PropPendulum1Dof::briefcase_default()),
            },
            Transform::from_translation(
                Vec3::new(0.0, 0.055, 0.0) + rot * Vec3::new(-0.052, 0.0, 0.0),
            )
            .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    let parts = [
        (
            p.case_handle_bar.clone(),
            p.mat_leather.clone(),
            Vec3::ZERO,
            Quat::IDENTITY,
        ),
        (
            p.tote_strap.clone(),
            p.mat_leather.clone(),
            Vec3::new(0.0, -0.044, -0.055),
            Quat::IDENTITY,
        ),
        (
            p.tote_strap.clone(),
            p.mat_leather.clone(),
            Vec3::new(0.0, -0.044, 0.055),
            Quat::IDENTITY,
        ),
        (
            p.tote_body.clone(),
            p.mat_wicker_tote.clone(),
            Vec3::new(0.0, -0.200, 0.0),
            Quat::IDENTITY,
        ),
        (
            p.tote_tomato.clone(),
            p.mat_produce_red.clone(),
            Vec3::new(-0.025, -0.072, -0.065),
            Quat::IDENTITY,
        ),
        (
            p.tote_tomato.clone(),
            p.mat_produce_red.clone(),
            Vec3::new(0.028, -0.074, -0.015),
            Quat::IDENTITY,
        ),
        (
            p.tote_herb.clone(),
            p.mat_produce_herb.clone(),
            Vec3::new(-0.015, -0.064, 0.072),
            Quat::from_rotation_y(0.35),
        ),
        (
            p.tote_baguette.clone(),
            p.mat_baguette.clone(),
            Vec3::new(0.024, -0.036, 0.088),
            Quat::from_rotation_x(0.42),
        ),
    ];
    for (mesh, mat, offset, r) in parts {
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            CastMaterialPolished,
            Transform::from_translation(offset).with_rotation(r),
            ChildOf(root),
        ));
    }
}

fn spawn_brass_lantern_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    p: &HeldPropAssets,
) {
    let rot = hand_socket_rotation(
        Vec3::new(0.221, -0.827, 0.517),
        Vec3::new(0.340, 0.562, 0.754),
    );
    let root = commands
        .spawn((
            Name::new("HeldProp_BrassLantern"),
            ActorHandPropSocket {
                actor_ent,
                kind: HeldPropKind::BrassLantern,
                base_rot: rot,
                pendulum: Some(PropPendulum1Dof::lantern_default()),
            },
            Transform::from_translation(
                Vec3::new(0.0, 0.055, 0.0) + rot * Vec3::new(-0.045, 0.0, 0.03),
            )
            .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    for (mesh, mat, offset) in [
        (p.case_handle_bar.clone(), p.mat_brass.clone(), Vec3::ZERO),
        (
            p.lantern_cap.clone(),
            p.mat_brass.clone(),
            Vec3::new(0.0, -0.058, 0.0),
        ),
        (
            p.lantern_glass.clone(),
            p.mat_lantern_glow.clone(),
            Vec3::new(0.0, -0.142, 0.0),
        ),
        (
            p.lantern_cap.clone(),
            p.mat_brass.clone(),
            Vec3::new(0.0, -0.226, 0.0),
        ),
        (
            p.lantern_post.clone(),
            p.mat_brass.clone(),
            Vec3::new(0.056, -0.142, 0.0),
        ),
        (
            p.lantern_post.clone(),
            p.mat_brass.clone(),
            Vec3::new(-0.056, -0.142, 0.0),
        ),
        (
            p.lantern_post.clone(),
            p.mat_brass.clone(),
            Vec3::new(0.0, -0.142, 0.056),
        ),
        (
            p.lantern_post.clone(),
            p.mat_brass.clone(),
            Vec3::new(0.0, -0.142, -0.056),
        ),
    ] {
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            CastMaterialPolished,
            Transform::from_translation(offset),
            ChildOf(root),
        ));
    }
}

fn spawn_glacier_cleaver_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    p: &HeldPropAssets,
) {
    let rot = hand_socket_rotation(
        Vec3::new(0.152, -0.766, 0.624),
        Vec3::new(0.320, 0.636, 0.702),
    );
    let root = commands
        .spawn((
            Name::new("HeldProp_GlacierCleaver"),
            ActorHandPropSocket {
                actor_ent,
                kind: HeldPropKind::GlacierCleaver,
                base_rot: rot,
                pendulum: None,
            },
            Transform::from_translation(
                Vec3::new(0.0, 0.052, 0.0) + rot * Vec3::new(-0.015, 0.015, 0.05),
            )
            .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    for (mesh, mat, offset) in [
        (
            p.cleaver_handle.clone(),
            p.mat_olivewood.clone(),
            Vec3::new(0.0, 0.0, 0.025),
        ),
        (
            p.cleaver_blade.clone(),
            p.mat_aluminum.clone(),
            Vec3::new(0.0, -0.024, 0.195),
        ),
        (
            p.case_clasp.clone(),
            p.mat_brass.clone(),
            Vec3::new(0.0, 0.0, 0.092),
        ),
    ] {
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            CastMaterialPolished,
            Transform::from_translation(offset),
            ChildOf(root),
        ));
    }
}

fn spawn_luthier_violin_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    p: &HeldPropAssets,
) {
    let rot = hand_socket_rotation(
        Vec3::new(-0.081, -0.104, 0.991),
        Vec3::new(0.519, 0.845, 0.132),
    );
    let root = commands
        .spawn((
            Name::new("HeldProp_LuthierViolin"),
            ActorHandPropSocket {
                actor_ent,
                kind: HeldPropKind::LuthierViolin,
                base_rot: rot,
                pendulum: None,
            },
            Transform::from_translation(
                Vec3::new(0.0, 0.052, 0.0) + rot * Vec3::new(0.028, 0.024, 0.06),
            )
            .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    for (mesh, mat, offset) in [
        (
            p.violin_neck.clone(),
            p.mat_cast_iron.clone(),
            Vec3::new(0.0, 0.012, 0.055),
        ),
        (
            p.violin_upper_bout.clone(),
            p.mat_violin_amber.clone(),
            Vec3::new(0.0, 0.0, 0.195),
        ),
        (
            p.violin_lower_bout.clone(),
            p.mat_violin_amber.clone(),
            Vec3::new(0.0, 0.0, 0.305),
        ),
        (
            p.violin_tailpiece.clone(),
            p.mat_cast_iron.clone(),
            Vec3::new(0.0, 0.022, 0.315),
        ),
        (
            p.case_clasp.clone(),
            p.mat_brass.clone(),
            Vec3::new(0.0, 0.024, 0.245),
        ),
    ] {
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            CastMaterialPolished,
            Transform::from_translation(offset),
            ChildOf(root),
        ));
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_actor_hand_props(
    mut commands: Commands,
    time: Res<Time>,
    assets: Option<Res<CharacterCastAssets>>,
    parents: Query<&ChildOf>,
    actors: Query<(&SimCastActor, Has<CrowdCc0ActorTag>)>,
    player: Query<(), With<PlayerCastActorRoot>>,
    unattached_hands: Query<
        (Entity, &Name),
        (
            Without<ActorHandPropsAttached>,
            Or<(Added<Name>, Added<ChildOf>)>,
        ),
    >,
    mut sockets: Query<(&mut ActorHandPropSocket, &mut Transform, &mut Visibility)>,
) {
    let Some(assets) = assets.as_deref() else {
        return;
    };
    for (hand_ent, name) in &unattached_hands {
        let bone_name = name.as_str();
        if bone_name != "R_Hand" && bone_name != "L_Hand" {
            continue;
        }
        let mut cur = hand_ent;
        let mut found_actor = None;
        for _ in 0..20 {
            if let Ok((a, is_crowd)) = actors.get(cur) {
                found_actor = Some((cur, a.is_lod0, is_crowd));
                break;
            }
            let Ok(co) = parents.get(cur) else { break };
            cur = co.parent();
        }
        let Some((actor_ent, is_lod0, is_crowd)) = found_actor else {
            continue;
        };
        // The player uses the inventory, never the ten staged prop assemblies.
        if player.contains(actor_ent) {
            let mut entity = commands.entity(hand_ent);
            entity.insert(ActorHandPropsAttached);
            if bone_name == "L_Hand" {
                entity.insert(shop_performance::bag::Wrist(actor_ent));
            }
            continue;
        }
        if is_crowd && !is_lod0 {
            // Distant `LOD1` (`18..65 m`) crowd citizens only carry `Briefcase` (`CarryBag`) or
            // `OpenBook` (`SitReading`), eliminating ~20,000 permanently hidden child entities.
            if bone_name == "R_Hand" {
                spawn_briefcase_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            } else {
                spawn_open_book_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            }
            commands.entity(hand_ent).insert(ActorHandPropsAttached);
            continue;
        }
        if bone_name == "R_Hand" {
            spawn_briefcase_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            spawn_trekking_pole_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            spawn_espresso_cup_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            spawn_cast_iron_skillet_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            spawn_woven_market_tote_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            spawn_brass_lantern_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            spawn_glacier_cleaver_prop(&mut commands, hand_ent, actor_ent, &assets.props);
        } else {
            spawn_open_book_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            spawn_wooden_tasting_spoon_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            spawn_luthier_violin_prop(&mut commands, hand_ent, actor_ent, &assets.props);
        }
        commands.entity(hand_ent).insert(ActorHandPropsAttached);
    }

    let dt = time.delta_secs().clamp(1.0 / 240.0, 0.05);
    let t = time.elapsed_secs();
    for (mut socket, mut tf, mut vis) in &mut sockets {
        let actor_opt = actors.get(socket.actor_ent).ok().map(|(a, _)| a);
        let desired = actor_opt.and_then(|a| HeldPropKind::from_actor_prop(a.desired_held_prop));
        let target_vis = if desired == Some(socket.kind) {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        vis.set_if_neq(target_vis);

        if target_vis == Visibility::Visible
            && let (Some(actor), Some(pend)) = (actor_opt, socket.pendulum.as_mut())
        {
            let dv_dt = (actor.move_speed_mps - actor.prev_speed_mps) / dt;
            let gait_surge = if actor.move_speed_mps > 0.14 {
                (std::f32::consts::TAU * 1.05 * t + actor.phase_offset_s).sin()
                    * (actor.move_speed_mps * 2.15)
            } else {
                0.0
            };
            let a_fwd = dv_dt + gait_surge;
            let a_lat = actor.move_speed_mps * actor.yaw_vel_rad_s;
            let (pitch_rad, roll_rad) = pend.step_rad(dt, a_fwd, a_lat);
            tf.rotation = socket.base_rot
                * Quat::from_rotation_x(pitch_rad)
                * Quat::from_rotation_z(roll_rad);
        }
    }
}

/// Report 64 (`v12`) luxury PBR finish parameters `(albedo_tint, roughness, clearcoat)` keyed by
/// `FootwearGaitClass` + Report 59 `pcg_u32` micro-grain roughness jitter.
pub fn footwear_pbr_finish(fw: FootwearSpecV12, pcg_micro: f32) -> ([f32; 3], f32, f32) {
    match fw.gait_class {
        FootwearGaitClass::HighHeel => (
            [0.92, 0.84, 0.88],
            (0.18 + pcg_micro).clamp(0.12, 0.28),
            0.88,
        ),
        FootwearGaitClass::MidHeel => (
            [1.28, 1.02, 0.84],
            (0.34 + pcg_micro).clamp(0.24, 0.44),
            0.46,
        ),
        FootwearGaitClass::BootHeavy => (
            [1.18, 0.96, 0.78],
            (0.58 + pcg_micro).clamp(0.46, 0.70),
            0.14,
        ),
        FootwearGaitClass::BootAnkle => (
            [1.24, 0.98, 0.76],
            (0.42 + pcg_micro).clamp(0.32, 0.54),
            0.30,
        ),
        FootwearGaitClass::SneakerAthletic => (
            [1.68, 1.64, 1.56],
            (0.72 + pcg_micro).clamp(0.62, 0.82),
            0.06,
        ),
        FootwearGaitClass::FlatDress => (
            [1.34, 0.88, 0.82],
            (0.34 + pcg_micro).clamp(0.24, 0.44),
            0.40,
        ),
        FootwearGaitClass::Sandal => (
            [1.48, 1.24, 0.92],
            (0.78 + pcg_micro).clamp(0.68, 0.88),
            0.02,
        ),
    }
}

/// Exact per-archetype `L_Foot`/`R_Foot` bind-pose `(up_local, fwd_local)` axes extracted from
/// MakeHuman HM08 `inverseBindMatrices` so bone-socketed `v12` outsoles stay level on the ground
/// without lateral roll or toe-cap overhang across all 4 rigged archetypes.
pub(crate) fn hm08_foot_socket_axes(archetype: ActorArchetype, is_left: bool) -> (Vec3, Vec3) {
    let sign = if is_left { -1.0_f32 } else { 1.0_f32 };
    match archetype {
        ActorArchetype::ClaireParisian => (
            Vec3::new(sign * 0.118, -0.467, 0.877),
            Vec3::new(0.0, 0.883, 0.470),
        ),
        ActorArchetype::ElenaAlpine => (
            Vec3::new(sign * 0.085, -0.476, 0.875),
            Vec3::new(0.0, 0.879, 0.477),
        ),
        ActorArchetype::JulienParisian => (
            Vec3::new(sign * 0.043, -0.444, 0.895),
            Vec3::new(0.0, 0.896, 0.445),
        ),
        ActorArchetype::MarcusEngineer => (
            Vec3::new(sign * 0.058, -0.442, 0.895),
            Vec3::new(0.0, 0.897, 0.443),
        ),
    }
}

/// Mount Report 64/67 modular bone-socketed textured KTX2 PBR `v12` footwear hardware & `+2.00 mm`
/// sole-ground guard directly onto `L_Foot` & `R_Foot` bones driven by `actor.dna.footwear_spec()`.
#[allow(clippy::type_complexity)]
fn sync_actor_footwear_v12(
    mut commands: Commands,
    assets: Option<Res<CharacterCastAssets>>,
    parents: Query<&ChildOf>,
    actors: Query<&SimCastActor>,
    unattached_feet: Query<
        (Entity, &Name),
        (
            Without<ActorFootwearAttached>,
            Or<(Added<Name>, Added<ChildOf>)>,
        ),
    >,
    fitted: Query<
        (),
        Or<(
            With<LivingResidentActorRoot>,
            With<PlayerCastActorRoot>,
            With<Cc0ProceduralRig>,
        )>,
    >,
) {
    let Some(assets) = assets.as_deref() else {
        return;
    };
    let p = &assets.props;
    for (foot_ent, name) in &unattached_feet {
        let bone_name = name.as_str();
        if bone_name != "L_Foot" && bone_name != "R_Foot" {
            continue;
        }
        let Some(actor_ent) = find_actor_ancestor(foot_ent, &parents, &actors) else {
            continue;
        };
        let Ok(actor) = actors.get(actor_ent) else {
            continue;
        };
        commands.entity(foot_ent).insert(ActorFootwearAttached {
            owner: actor_ent,
            contact: None,
        });
        // The standing HM08 meshes already have closed, weighted boots.
        // Keep the grounding contact without spawning a second rigid shoe
        // through the instep or leaving it visible under a hidden actor.
        if fitted.contains(actor_ent) {
            continue;
        }
        let fw = actor.dna.footwear_spec();
        let sole_guard = evaluate_sole_ground_guard_v47(fw, actor.height_scale);
        let is_left = bone_name == "L_Foot";
        let (up_local, fwd_local) = hm08_foot_socket_axes(actor.archetype, is_left);
        let rot = hand_socket_rotation(up_local, fwd_local);
        // Align outsole centerline with HM08 BootsMesh center (+6.5 mm lateral from ankle joint)
        // and tuck 4 mm aft so forefoot plates never protrude past tapered leather toe caps.
        let lateral_x = if is_left { 0.0065 } else { -0.0065 };
        let root = commands
            .spawn((
                Name::new(format!("FootwearV12_{}_{:?}", bone_name, fw.gait_class)),
                Transform::from_translation(
                    rot * Vec3::new(lateral_x, sole_guard.foot_socket_y_delta_m, 0.004),
                )
                .with_rotation(rot),
                Visibility::Visible,
                ChildOf(foot_ent),
            ))
            .id();

        let parts: Vec<(Handle<Mesh>, Handle<StandardMaterial>, Vec3)> = match fw.gait_class {
            FootwearGaitClass::HighHeel | FootwearGaitClass::MidHeel => vec![
                (
                    p.shoe_crimson_sole.clone(),
                    p.mat_produce_red.clone(),
                    Vec3::new(0.0, -0.063, 0.074),
                ),
                (
                    p.shoe_heel_pin.clone(),
                    p.mat_brass.clone(),
                    Vec3::new(0.0, -0.038, -0.034),
                ),
                (
                    p.shoe_welt_collar.clone(),
                    p.mat_brass.clone(),
                    Vec3::new(0.0, 0.032, 0.0),
                ),
            ],
            FootwearGaitClass::BootHeavy => vec![
                (
                    p.shoe_lug_sole.clone(),
                    p.mat_cast_iron.clone(),
                    Vec3::new(0.0, -0.063, 0.048),
                ),
                (
                    p.shoe_welt_collar.clone(),
                    p.mat_brass.clone(),
                    Vec3::new(0.0, 0.048, 0.0),
                ),
            ],
            FootwearGaitClass::BootAnkle => vec![
                (
                    p.shoe_lug_sole.clone(),
                    p.mat_leather.clone(),
                    Vec3::new(0.0, -0.064, 0.048),
                ),
                (
                    p.shoe_welt_collar.clone(),
                    p.mat_brass.clone(),
                    Vec3::new(0.0, 0.036, 0.0),
                ),
            ],
            FootwearGaitClass::SneakerAthletic => vec![
                (
                    p.shoe_lug_sole.clone(),
                    p.mat_pages.clone(),
                    Vec3::new(0.0, -0.062, 0.050),
                ),
                (
                    p.shoe_loafer_bar.clone(),
                    p.mat_aluminum.clone(),
                    Vec3::new(0.0, -0.042, -0.052),
                ),
            ],
            FootwearGaitClass::FlatDress => vec![
                (
                    p.shoe_loafer_bar.clone(),
                    p.mat_brass.clone(),
                    Vec3::new(0.0, 0.014, 0.080),
                ),
                (
                    p.shoe_lug_sole.clone(),
                    p.mat_leather.clone(),
                    Vec3::new(0.0, -0.065, 0.046),
                ),
            ],
            FootwearGaitClass::Sandal => vec![
                (
                    p.shoe_cork_wedge.clone(),
                    p.mat_wicker_tote.clone(),
                    Vec3::new(0.0, -0.059, 0.048),
                ),
                (
                    p.shoe_welt_collar.clone(),
                    p.mat_olivewood.clone(),
                    Vec3::new(0.0, 0.022, 0.0),
                ),
            ],
        };
        for (mesh, mat, offset) in parts {
            commands.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(mat),
                CastMaterialPolished,
                Transform::from_translation(offset),
                ChildOf(root),
            ));
        }
    }
}

/// Bound only to the HM08 chain Neck -> Head -> Eye.L / Eye.R.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct ActorHeadGazeBound {
    pub actor_ent: Entity,
    pub is_eye: bool,
    // The focus reference must not move as the eyeball turns.
    pub(crate) base_translation: Vec3,
    last_written_translation: Vec3,
    center_in_joint: Vec3,
    base_rot: Quat,
    last_written_rot: Quat,
    angles: Vec2,
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn sync_living_character_head_gaze(
    mut commands: Commands,
    time: Res<Time>,
    parents: Query<&ChildOf>,
    names: Query<&Name>,
    actors: Query<&SimCastActor>,
    bridge: Res<SocialActingBridge>,
    cc0_rigs: Query<(), With<Cc0ProceduralRig>>,
    unbound: Query<
        (Entity, &Name, &Transform, &ChildOf),
        (
            Without<ActorHeadGazeBound>,
            Or<(Added<Name>, Added<ChildOf>)>,
        ),
    >,
    mut bound_joints: Query<(&mut ActorHeadGazeBound, &mut Transform)>,
) {
    for (ent, name, tf, parent) in &unbound {
        let parent_name = match name.as_str() {
            "Eye.L" | "Eye.R" => "Head",
            "Head" => "Neck",
            _ => continue,
        };
        if !names
            .get(parent.parent())
            .is_ok_and(|n| n.as_str() == parent_name)
        {
            continue;
        }
        let Some(actor_ent) = find_actor_ancestor(ent, &parents, &actors) else {
            continue;
        };
        if cc0_rigs.contains(actor_ent) {
            continue;
        }
        commands.entity(ent).insert(ActorHeadGazeBound {
            actor_ent,
            is_eye: parent_name == "Head",
            base_translation: tf.translation,
            last_written_translation: tf.translation,
            center_in_joint: if parent_name == "Head" {
                crate::character_gaze::eye_center_local(tf.translation)
            } else {
                Vec3::ZERO
            },
            base_rot: tf.rotation,
            last_written_rot: tf.rotation,
            angles: Vec2::ZERO,
        });
    }
    // AnimationSystems has already sampled this frame. Carry the last unmodified
    // rotation when clips are paused, so overlays never accumulate on themselves.
    for (mut joint, mut tf) in &mut bound_joints {
        let intent = bridge
            .attention
            .get(&joint.actor_ent)
            .copied()
            .unwrap_or_default();
        let goal = if joint.is_eye {
            intent.eyes
        } else {
            intent.head
        };
        joint.angles =
            crate::character_gaze::settle(joint.angles, goal, time.delta_secs(), joint.is_eye);
        if tf.rotation != joint.last_written_rot {
            joint.base_rot = tf.rotation;
        }
        let next = crate::character_gaze::overlay(joint.base_rot, joint.angles);
        if joint.is_eye {
            if tf.translation != joint.last_written_translation {
                joint.base_translation = tf.translation;
            }
            if joint.center_in_joint != Vec3::ZERO {
                tf.translation = crate::character_gaze::pivot_translation(
                    joint.base_translation,
                    joint.base_rot,
                    next,
                    tf.scale,
                    joint.center_in_joint,
                );
            }
            joint.last_written_translation = tf.translation;
        }
        tf.rotation = next;
        joint.last_written_rot = next;
    }
}

#[path = "portrait.rs"]
mod portrait;
#[path = "shop_contact.rs"]
mod shop_contact;
#[path = "shop_performance.rs"]
mod shop_performance;

pub(crate) fn carries_shopping_bag(exp: &crate::Expedition) -> bool {
    shop_performance::bag::carrying(exp)
}

#[derive(Default, Clone, Copy, Debug)]
pub struct CharacterCastPlugin;

impl Plugin for CharacterCastPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LivingResidentCastBridge>()
            .init_resource::<SocialActingBridge>()
            .init_resource::<ActiveTwoActorHandoffs>()
            .init_resource::<ActiveGroupSocialCircles>()
            .init_resource::<CivicGroupCircleLaunch>()
            .init_resource::<SeatedDiningShowcaseLaunch>()
            .init_resource::<ActiveSeatedDiningState>()
            .init_resource::<shop_performance::Stage>()
            .init_resource::<portrait::PortraitCache>()
            .add_systems(
                PostUpdate,
                portrait::hair::follow.after(bevy::transform::TransformSystems::Propagate),
            )
            .init_resource::<shop_performance::ArmLayer>()
            .init_resource::<crate::shop_encounter::Framing>()
            .add_systems(
                Startup,
                (
                    init_character_cast_assets,
                    crate::shop_bread::prepare,
                    shop_performance::bag::prepare,
                ),
            )
            .add_systems(
                Update,
                sync_seated_dining_ledger_to_sandbox
                    .in_set(crate::SimSet::Input)
                    .after(crate::input)
                    .after(crate::gameplay_panel::GameplayPanelInputSet)
                    .after(crate::life_sim_hud::LifeSimInputSet)
                    .run_if(resource_exists::<Expedition>),
            )
            .add_systems(
                PostUpdate,
                (
                    sync_peak_castle_cast_anchor,
                    sync_third_place_2k_anchors,
                    sync_site_cast_actors,
                    sync_living_resident_actors,
                    sync_archviz_player_cast_actor,
                    sync_legacy_clerk_replacements,
                    (
                        step_two_actor_handoffs,
                        step_group_social_circles,
                        step_seated_dining_choreography,
                    )
                        .chain(),
                    assemble_resident_wardrobe_meshes,
                    polish_v35_character_materials,
                    (
                        shop_performance::restore_arms,
                        shop_performance::block_pair,
                        drive_sim_cast_animations,
                    )
                        .chain()
                        .before(bevy::app::AnimationSystems),
                    sync_social_micro_acting_and_facs.after(bevy::app::AnimationSystems),
                    shop_performance::direct_attention,
                    portrait::expression,
                    sync_living_character_head_gaze,
                    drive_cc0_skeletal_biomech,
                    sync_ogc_cloth_obstacles,
                    sync_actor_hand_props,
                    sync_actor_footwear_v12,
                    (
                        shop_performance::pickup::pose,
                        shop_performance::pose_hands,
                        shop_performance::bag::sync,
                        shop_performance::carry_loaf,
                        shop_performance::plan_frame,
                        shop_performance::light_pair,
                        shop_contact::ground,
                    )
                        .chain(),
                )
                    .chain()
                    .in_set(CharacterCastPostSet)
                    .before(bevy::transform::TransformSystems::Propagate),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    use std::collections::HashSet;

    #[test]
    fn turning_before_leaving_ends_on_the_chosen_cell_at_any_render_rate() {
        for hz in [24, 30, 60, 120] {
            let mut at = 0.;
            let dt = 1. / hz as f32;
            for i in 1..=2 * hz {
                let t = i as f32 * dt;
                let delta = (1. - at) * exit_stride(t, dt);
                assert!(delta >= 0. && delta <= 1.81 * dt);
                at += delta;
                if t < 0.30 {
                    assert_eq!(at, 0.)
                }
                if (t - 0.73).abs() < dt * 0.5 {
                    assert!((at - 0.5).abs() < dt)
                }
                if t >= 1.16 {
                    assert!((at - 1.).abs() < 0.0001)
                }
            }
        }
    }

    #[test]
    fn tangent_synthesis_populates_missing_character_tangents() {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [-0.2, 0.8, 0.15],
                [0.2, 0.8, 0.15],
                [0.2, 1.3, 0.15],
                [-0.2, 1.3, 0.15],
            ],
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4]);
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_UV_0,
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        );
        mesh.insert_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
        assert!(mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_none());

        assert!(ensure_character_tangents(&mut mesh));
        assert!(mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_some());
    }

    #[test]
    fn v35_mesh_slot_classifier_matches_cc0_and_modular_wardrobe_parts() {
        assert_eq!(
            classify_v35_mesh_slot("CC0HumanLOD0Body"),
            V35MaterialSlot::Skin
        );
        assert_eq!(
            classify_v35_mesh_slot("hair_21_long_straight_center_v0"),
            V35MaterialSlot::HairCards
        );
        assert_eq!(
            classify_v35_mesh_slot("shoe_05_savile_chelsea_ankle_boot"),
            V35MaterialSlot::Boots
        );
        assert_eq!(
            classify_v35_mesh_slot("garment_24_parisian_trench"),
            V35MaterialSlot::Garment
        );
    }

    #[test]
    fn resident_mesh_assembler_produces_distinct_wardrobes_and_contextual_dressing() {
        let mut hair_ids = HashSet::new();
        let mut shoe_ids = HashSet::new();
        let mut inner_ids = HashSet::new();
        for i in 0..64u64 {
            let dna = ResidentDNA::from_resident(
                1_000 + i,
                1950 + (i % 55) as u16,
                (i % 12) as u8,
                if i % 4 == 0 { "Cook" } else { "Archivist" },
                worldgen::furnishing::InteriorUse::Domestic,
                Temperament::Steady,
                i.wrapping_mul(0x9E37_79B9_7F4A_7C15),
            );
            let spec = ResidentMeshAssembler::resolve_wardrobe_spec(
                dna,
                14.0,
                PrecipitationState::None,
                19.0,
                false,
            );
            hair_ids.insert(spec.hair_mesh_idx);
            shoe_ids.insert(spec.footwear_mesh_idx);
            inner_ids.insert(spec.inner_top_mesh_idx);
            assert!((0.72..=1.15).contains(&spec.height_scale));
        }
        assert!(hair_ids.len() >= 24);
        assert!(shoe_ids.len() >= 8);
        assert!(inner_ids.len() >= 8);

        let cook_dna = ResidentDNA::from_resident(
            777,
            1994,
            1,
            "Cook",
            worldgen::furnishing::InteriorUse::Catering,
            Temperament::Steady,
            12345,
        );
        let rain_spec = ResidentMeshAssembler::resolve_wardrobe_spec(
            cook_dna,
            14.0,
            PrecipitationState::Rain,
            12.0,
            false,
        );
        let work_spec = ResidentMeshAssembler::resolve_wardrobe_spec(
            cook_dna,
            11.0,
            PrecipitationState::None,
            21.0,
            true,
        );
        assert_ne!(
            rain_spec.outer_layer_mesh_idx,
            work_spec.outer_layer_mesh_idx
        );
    }

    #[test]
    fn furn_affordance_hip_and_chair_zeroclip_pulls_back_and_steers_clear() {
        let seat = FurnAffordanceSDF::for_kind(FurnKind::DiningChair, [2.0, 0.0, -1.0], 0);
        let table = FurnAffordanceSDF::for_kind(FurnKind::CafeTable, [2.0, 0.0, -1.65], 0);
        let (steered, _) = apply_furn_affordance_hip_and_chair_zeroclip(
            Vec3::new(2.0, 0.0, -1.65),
            0.0,
            ActorPosture::WalkNatural,
            0.0,
            None,
            std::slice::from_ref(&table),
        );
        assert!(
            steered.distance(Vec3::new(2.0, 0.0, -1.65)) > 0.01,
            "t = 0.0 s hip steering must deflect away from table core"
        );

        let (_sit_pos, chair_xy) = apply_furn_affordance_hip_and_chair_zeroclip(
            Vec3::new(2.0, 0.0, -1.0),
            0.0,
            ActorPosture::SitTable,
            0.8,
            Some(&seat),
            &[table],
        );
        assert!(chair_xy.is_some());
    }

    #[test]
    fn stride_locked_playback_speed_matches_dna_velocity_and_detunes_idles() {
        let dna = ResidentDNA::from_resident(
            42,
            1990,
            0,
            "Engineer",
            worldgen::furnishing::InteriorUse::Metalworking,
            Temperament::Industrious,
            42,
        );
        let nat = dna_natural_walk_speed_mps(dna);
        let s_exact = compute_stride_locked_speed(dna, ActorPosture::WalkNatural, nat, 1.0);
        assert!((s_exact - 1.0).abs() < 1e-4);

        let d1 = actor_speed_detune("resident_1");
        let d2 = actor_speed_detune("resident_2");
        assert!((0.92..=1.08).contains(&d1));
        assert_ne!(d1, d2);
    }

    #[test]
    fn v44_held_prop_bindings_and_orthonormal_hand_sockets_cover_all_10_props() {
        assert_eq!(
            held_prop_for_posture(ActorPosture::CarryBag),
            Some(HeldPropKind::Briefcase)
        );
        assert_eq!(
            held_prop_for_posture(ActorPosture::ClimbStairs),
            Some(HeldPropKind::TrekkingPole)
        );
        assert_eq!(
            held_prop_for_posture(ActorPosture::SitReading),
            Some(HeldPropKind::OpenBook)
        );
        assert_eq!(
            held_prop_for_posture(ActorPosture::SitTable),
            Some(HeldPropKind::EspressoCup)
        );
        assert_eq!(held_prop_for_posture(ActorPosture::IdleRelaxed), None);
        assert_eq!(
            HeldPropKind::from_actor_prop(ActorHeldProp::CastIronSkillet),
            Some(HeldPropKind::CastIronSkillet)
        );
        assert_eq!(
            HeldPropKind::from_actor_prop(ActorHeldProp::WoodenTastingSpoon),
            Some(HeldPropKind::WoodenTastingSpoon)
        );
        assert_eq!(
            HeldPropKind::from_actor_prop(ActorHeldProp::WovenMarketTote),
            Some(HeldPropKind::WovenMarketTote)
        );
        assert_eq!(
            HeldPropKind::from_actor_prop(ActorHeldProp::BrassLantern),
            Some(HeldPropKind::BrassLantern)
        );
        assert_eq!(
            HeldPropKind::from_actor_prop(ActorHeldProp::GlacierCleaver),
            Some(HeldPropKind::GlacierCleaver)
        );
        assert_eq!(
            HeldPropKind::from_actor_prop(ActorHeldProp::LuthierViolin),
            Some(HeldPropKind::LuthierViolin)
        );

        let q = hand_socket_rotation(
            Vec3::new(0.140, -0.767, 0.626),
            Vec3::new(0.3175, 0.633, 0.705),
        );
        assert!(q.is_normalized());
        assert!((Mat3::from_quat(q).determinant() - 1.0).abs() < 1e-4);
    }

    #[test]
    fn v46_footwear_pbr_and_foot_socket_axes_cover_all_16_archetypes() {
        for fw in FootwearSpecV12::CATALOG_16 {
            let (tint, rough, coat) = footwear_pbr_finish(fw, 0.01);
            assert!((0.10..=0.90).contains(&rough));
            assert!((0.0..=1.0).contains(&coat));
            assert!(tint.iter().all(|&c| c > 0.5 && c < 2.0));
        }
    }

    #[test]
    fn seated_foot_projection_rotates_with_yaw_and_respects_storey_elevation() {
        let dna = ResidentDNA::from_resident(
            11,
            1990,
            0,
            "Clerk",
            worldgen::furnishing::InteriorUse::Domestic,
            Temperament::Steady,
            11,
        );
        let make_actor = |yaw_rad: f32, facing: u8, floor_y: f32| {
            let mut seat =
                FurnAffordanceSDF::for_kind(FurnKind::DiningChair, [2.0, 0.0, 3.0], facing);
            seat = seat.translated([0.0, floor_y, 0.0]);
            let (sy, cy) = yaw_rad.sin_cos();
            // Place table pedestal slightly lateral to the left foot at rotated yaw & elevated storey!
            let obs_lx = -0.135_f32;
            let obs_lz = 0.34_f32;
            let obs_x = 2.0 + obs_lx * cy + obs_lz * sy;
            let obs_z = 3.0 - obs_lx * sy + obs_lz * cy;
            let table =
                FurnAffordanceSDF::for_kind(FurnKind::CafeTable, [obs_x, floor_y, obs_z], facing);
            SimCastActor {
                actor_key: "test".into(),
                archetype: ActorArchetype::ClaireParisian,
                dna,
                is_lod0: true,
                desired_posture: ActorPosture::SitTable,
                active_posture: Some(ActorPosture::SitTable),
                desired_held_prop: ActorHeldProp::EspressoCup,
                working: false,
                phase_offset_s: 0.0,
                move_speed_mps: 0.0,
                prev_speed_mps: 0.0,
                smoothed_yaw_rad: yaw_rad,
                yaw_vel_rad_s: 0.0,
                idle_speed_detune: 1.0,
                prev_pos: Vec3::new(2.0, floor_y, 3.0),
                wardrobe_tint: [1.0; 3],
                height_scale: 1.0,
                yaw_inertial: InertialSpring1D::default(),
                vor_head_yaw_rad: 0.0,
                micro_acting: MicroActingDirective::default(),
                seat_affordance: Some(seat),
                nearby_furn_sdfs: vec![table],
                sit_elapsed_s: 1.2,
            }
        };

        let splay_ground_0 = project_seated_thigh_splay_rad(&make_actor(0.0, 2, 0.0), -1.0);
        let splay_upper_90 =
            project_seated_thigh_splay_rad(&make_actor(std::f32::consts::FRAC_PI_2, 1, 3.2), -1.0);
        assert!(splay_ground_0.is_finite() && splay_upper_90.is_finite());
        assert!(
            (splay_ground_0 - splay_upper_90).abs() < 0.02,
            "rotated upper-storey foot projection must match ground-floor clearance: {splay_ground_0} vs {splay_upper_90}"
        );
    }

    #[test]
    fn chair_pullback_updates_chair_transform_and_seat_sdf_offset() {
        let mut seat = Some(FurnAffordanceSDF::for_kind(
            FurnKind::DiningChair,
            [2.0, 3.2, -1.0],
            0,
        ));
        let mut nearby = vec![FurnAffordanceSDF::for_kind(
            FurnKind::DiningChair,
            [2.0, 3.2, -1.0],
            0,
        )];
        let (_pos_pull, chair_pull) = apply_furn_affordance_hip_and_chair_zeroclip(
            Vec3::new(2.0, 3.2, -1.0),
            0.0,
            ActorPosture::SitTable,
            1.15,
            seat.as_ref(),
            &nearby,
        );
        let pull_xy = chair_pull.expect("chair_xy on sit");
        assert!(
            (pull_xy[1] - (-1.0 + 0.165)).abs() < 0.015,
            "expected +16.5 cm pull-back, got {pull_xy:?}"
        );
        let moved = translate_pulled_seat_affordances(
            chair_pull,
            Vec3::new(2.0, 3.2, -1.0),
            &mut seat,
            &mut nearby,
        );
        assert!(moved.is_some());
        let new_center = furn_seat_center_xz(seat.as_ref().expect("seat")).expect("center");
        assert!((new_center[1] - pull_xy[1]).abs() < 1e-4);

        let (_pos_tuck, chair_tuck) = apply_furn_affordance_hip_and_chair_zeroclip(
            Vec3::new(2.0, 3.2, -1.0),
            0.0,
            ActorPosture::SitTable,
            4.5,
            Some(&FurnAffordanceSDF::for_kind(
                FurnKind::DiningChair,
                [2.0, 3.2, -1.0],
                0,
            )),
            &[],
        );
        let tuck_xy = chair_tuck.expect("chair_xy on tuck");
        assert!(
            tuck_xy[1] < pull_xy[1] - 0.08,
            "expected -9.5 cm tuck-in relative to pulled chair: pull={pull_xy:?} tuck={tuck_xy:?}"
        );
    }

    #[test]
    fn v49_hm08_toe_tuck_and_foot_socket_axes_eliminate_toe_cap_poke() {
        assert!(is_hm08_skin_mesh_name("char_julien_parisian_Body"));
        assert!(is_hm08_skin_mesh_name("char_elena_alpine_Body"));
        assert!(is_hm08_skin_mesh_name("char_claire_parisian_Body"));
        assert!(is_hm08_skin_mesh_name("char_marcus_engineer_Body"));
        assert!(is_hm08_skin_mesh_name("char_julien_parisian_BodyMesh"));
        assert!(!is_hm08_skin_mesh_name("CC0HumanLOD0Body"));
        assert!(!is_hm08_skin_mesh_name("char_julien_parisian_Boots"));

        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                // Left big-toe tip & heel (y < 0.056 -> tucked inward & aft)
                [0.1596, 0.0141, 0.0862],
                [0.2377, 0.0150, 0.0780],
                [0.2014, 0.0200, -0.1500],
                // Right big-toe tip, lateral edge & heel
                [-0.1596, 0.0141, 0.0862],
                [-0.2377, 0.0150, 0.0780],
                [-0.2014, 0.0200, -0.1500],
                // Ankle/shin above boot cuff (y >= 0.056 -> untouched)
                [0.2000, 0.0800, -0.1000],
            ],
        );
        let tucked = tuck_hm08_concealed_foot_vertices(&mut mesh);
        assert_eq!(tucked, 6);
        let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("missing positions");
        };
        assert!(
            pos[0][0] > 0.176,
            "left medial big toe must tuck inside Julien boot cap (>0.176), got {}",
            pos[0][0]
        );
        assert!(
            pos[0][2] < 0.065,
            "left big toe tip must retract behind boot cap (<0.065), got {}",
            pos[0][2]
        );
        assert!(
            pos[3][0] < -0.176,
            "right medial big toe must tuck symmetrically, got {}",
            pos[3][0]
        );
        assert_eq!(
            pos[6],
            [0.2000, 0.0800, -0.1000],
            "vertices above boot cuff must stay untouched"
        );

        // Verify `portrait::boot::covered_skin` also strips concealed toe triangles (`y < 0.094 m`)
        // while keeping ankle/shin triangles (`y >= 0.094 m`) intact for zero-toe-poke parity.
        let mut boot_mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        boot_mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [0.16, 0.014, 0.086],
                [0.24, 0.015, 0.078],
                [0.20, 0.020, -0.150],
                [0.20, 0.120, -0.050],
                [0.22, 0.280, -0.040],
                [0.18, 0.280, -0.060],
            ],
        );
        boot_mesh.insert_indices(Indices::U32(vec![0, 1, 2, 3, 4, 5]));
        let _ = tuck_hm08_concealed_foot_vertices(&mut boot_mesh);
        portrait::boot::covered_skin(&mut boot_mesh);
        assert_eq!(
            boot_mesh.indices().map(Indices::len),
            Some(3),
            "concealed forefoot triangle below 0.094 m must be omitted"
        );

        for arch in [
            ActorArchetype::ClaireParisian,
            ActorArchetype::ElenaAlpine,
            ActorArchetype::JulienParisian,
            ActorArchetype::MarcusEngineer,
        ] {
            for is_left in [false, true] {
                let (up, fwd) = hm08_foot_socket_axes(arch, is_left);
                let q = hand_socket_rotation(up, fwd);
                assert!(q.is_normalized());
                assert!((Mat3::from_quat(q).determinant() - 1.0).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn the_journal_and_shop_never_queue_a_later_outdoor_exchange() {
        let mut mgr = ActiveTwoActorHandoffs::default();
        assert!(mgr.scan_due(0., 0, false, false, 0));
        assert!(!mgr.scan_due(0.2, 0, false, false, 1));
        assert!(!mgr.scan_due(8.1, 0, true, true, 2));
        assert!(!mgr.scan_due(8.3, 0, false, true, 2));
        assert!(mgr.scan_due(8.5, 0, false, true, 3));
        mgr.begin_handoff(1, 2, ActorHeldProp::WovenMarketTote, 0, Vec3::ZERO, Vec3::X);
        assert!(mgr.handoffs.is_empty());
        mgr.begin_handoff(1, 2, ActorHeldProp::WovenMarketTote, 1, Vec3::ZERO, Vec3::X);
        assert!(!mgr.scan_due(9., 1, false, false, 4));
        assert!(mgr.handoffs.is_empty());
        assert!(mgr.scan_due(16., 1, false, false, 4));
        assert!(!mgr.scan_due(16.2, 1, false, false, 4));
    }

    #[test]
    fn active_line_belongs_only_to_the_speaker_and_ends_once() {
        let mut speech = Speaking::default();
        let base = MicroActingDirective::default();
        speech.hear(5., Some((113, "aaa", None)));
        let first = speech.frames.as_ptr();
        speech.hear(5.12, Some((113, "aaa", None)));
        assert_eq!(speech.frames.as_ptr(), first);
        assert_eq!(speech.face(105, base, Some(0.12)), base);
        assert_ne!(speech.face(113, base, None).facs_24, base.facs_24);
        speech.hear(14.12, Some((113, "aaa", None)));
        assert_eq!(speech.face(113, base, None), base);
        speech.hear(15., Some((105, "aaa", Some(0.12))));
        assert_ne!(speech.face(105, base, None).facs_24, base.facs_24);
        assert_eq!(speech.face(113, base, None), base);
        speech.hear(16., None);
        assert_eq!(speech.face(105, base, None), base);
    }

    #[test]
    fn v50_cc0_sculpt_v3_paths_color0_strip_lod1_remap_and_handoff_lipsync_hooks() {
        assert_eq!(
            CC0_LOD0_ASSET_PATH,
            "kits/characters/cc0_human_v3_sculpt_lod0.glb"
        );
        assert_eq!(
            CC0_LOD1_ASSET_PATH,
            "kits/characters/cc0_human_v3_sculpt_lod1.glb"
        );
        assert_eq!(
            CC0_LOD2_ASSET_PATH,
            "kits/characters/cc0_human_v3_sculpt_lod2.glb"
        );
        assert_eq!(
            MODULAR_WARDROBE_ASSET_PATH,
            "kits/characters/modular_wardrobe_v3_sculpt.glb"
        );
        assert!(LOD0_TO_LOD1_JOINT_MAP.iter().all(|&j| j < 38));

        // Verify COLOR_0 stripping & LOD1 joint remapping on a synthetic wardrobe primitive.
        let mut raw = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        raw.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![[0.0, 0.0, 0.0], [0.1, 0.0, 0.0], [0.0, 0.1, 0.0]],
        );
        raw.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 3]);
        raw.insert_attribute(
            Mesh::ATTRIBUTE_UV_0,
            vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
        );
        raw.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0, 1.0, 0.0, 1.0]; 3]);
        raw.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(vec![[71, 55, 43, 20]; 3]),
        );
        raw.insert_indices(Indices::U32(vec![0, 1, 2]));

        let clean_lod1 = prepare_clean_wardrobe_mesh(&raw, 0.0, true);
        assert!(clean_lod1.attribute(Mesh::ATTRIBUTE_COLOR).is_none());
        assert!(clean_lod1.attribute(Mesh::ATTRIBUTE_TANGENT).is_some());
        if let Some(VertexAttributeValues::Uint16x4(remapped)) =
            clean_lod1.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
        {
            assert!(remapped.iter().all(|j| j.iter().all(|&slot| slot < 38)));
        } else {
            panic!("expected Uint16x4 remapped joints");
        }

        // Verify live FACS lip-sync blending produces distinct mouth shapes.
        let base = MicroActingDirective::default();
        use sandbox_world::ai::social_acting::blend_lipsync_into_directive;
        let open_dir = blend_lipsync_into_directive(base, "aaa", 0.12);
        let round_dir = blend_lipsync_into_directive(base, "ooo", 0.12);
        assert!(
            open_dir.facs_24[12] > 0.55,
            "jawOpen={}",
            open_dir.facs_24[12]
        );
        assert!(
            round_dir.facs_24[21] > 0.55,
            "mouthPucker={}",
            round_dir.facs_24[21]
        );

        // Verify ActiveTwoActorHandoffs progresses cleanly with conservation & zero-clip!
        let mut mgr = ActiveTwoActorHandoffs::default();
        mgr.begin_handoff(
            101,
            202,
            ActorHeldProp::WovenMarketTote,
            2,
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.8, 0.0, 0.0),
        );
        assert_eq!(mgr.handoffs.len(), 1);
        let mut saw_reach = false;
        let mut saw_receiver_custody = false;
        for _ in 0..180 {
            mgr.step_all(1.0 / 60.0);
            if let Some(h) = mgr.handoffs.first() {
                assert!(h.conservation_holds());
                assert!(h.zero_clip_holds());
                if matches!(
                    h.phase,
                    sandbox_world::site_cast_sim::HandoffPhase::ReachOut
                        | sandbox_world::site_cast_sim::HandoffPhase::Transfer
                ) {
                    saw_reach = true;
                }
                if h.custody == CustodyHolder::Receiver {
                    saw_receiver_custody = true;
                }
            }
        }
        assert!(saw_reach && saw_receiver_custody);
        assert_eq!(mgr.completed_count, 1);
        assert!(mgr.handoffs.is_empty());
    }

    #[test]
    fn cc0_lod2_selection_garment_albedo_floor_and_seated_dining_ledger_sync() {
        // 1. LOD0 / LOD1 / LOD2 distance & hero-cap tier selection.
        assert_eq!(select_cc0_rig_lod(8.0, true, 0), Cc0RigLod::Lod0);
        assert_eq!(
            select_cc0_rig_lod(8.0, true, MAX_LOD0_HERO_ENTITIES),
            Cc0RigLod::Lod1
        );
        assert_eq!(select_cc0_rig_lod(26.0, true, 0), Cc0RigLod::Lod1);
        assert_eq!(select_cc0_rig_lod(45.0, true, 0), Cc0RigLod::Lod2);
        assert_eq!(select_cc0_rig_lod(52.0, false, 0), Cc0RigLod::Lod2);

        // 2. Dark garment & trouser pigments never drop below >= 0.045 linear.
        for palette_idx in 0u8..=255 {
            let rgb = ResidentMeshAssembler::palette_rgb(palette_idx);
            let lin = Color::srgb(rgb[0], rgb[1], rgb[2]).to_linear();
            assert!(
                lin.red >= 0.045 && lin.green >= 0.045 && lin.blue >= 0.045,
                "palette_idx {palette_idx} crushed below 0.045 linear: {lin:?}"
            );
        }
        let pitch_black = enforce_garment_albedo_floor(Color::srgb(0.0, 0.0, 0.0)).to_linear();
        assert!(
            pitch_black.red >= 0.045 && pitch_black.green >= 0.045 && pitch_black.blue >= 0.045
        );

        // 3. SeatedMultiCourseDiningSession accumulates completed courses into Sandbox::dining_ledger
        //    with exact item & integer-cent conservation (0 leaks, 0 double-apply).
        let inputs: Vec<DinerSeatInput> = (0..4)
            .map(|i| DinerSeatInput {
                actor_id: 70_000 + i,
                age_years: 34.0 + i as f32 * 5.0,
                initial_satiety: 30,
                initial_morale: 60,
                wallet_cents: 10_000,
            })
            .collect();
        let session = SeatedMultiCourseDiningSession::new(
            DiningVenueKind::OakAndBrassTavern,
            70_099,
            [0.0, 0.0, 0.0],
            0.0,
            inputs,
        )
        .expect("valid seated dining session");

        let mut world = sandbox_world::Sandbox::new(42);
        assert!(world.dining_ledger().is_empty());

        let mut dining = ActiveSeatedDiningState::default();
        let complete_frame = session.evaluate_at_time(session.total_duration_s);
        let queued = queue_completed_dining_courses(&mut dining, &session, 0, &complete_frame);
        assert_eq!(queued, 4);
        let applied = flush_seated_dining_to_sandbox(&mut dining, &mut world);
        assert_eq!(applied, 4);
        assert_eq!(dining.synced_courses_total, 4);

        let ledger = world.dining_ledger();
        assert!(ledger.item_conservation_holds());
        assert!(ledger.cent_conservation_holds());
        assert_eq!(ledger.portions_served, 16);
        assert!(ledger.consumed_bite_units > 0);
        assert!(ledger.host_till_cents > 0);

        // Re-evaluating the same cycle/frame must never double-count.
        assert_eq!(
            queue_completed_dining_courses(&mut dining, &session, 0, &complete_frame),
            0
        );
        assert_eq!(flush_seated_dining_to_sandbox(&mut dining, &mut world), 0);
        assert_eq!(world.dining_ledger().portions_served, 16);
    }
}
