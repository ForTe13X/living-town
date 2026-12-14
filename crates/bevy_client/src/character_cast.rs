//! `v35` Realistic Cycles-Baked Character Cast & Simulation-Engine Bridge (`CharacterCastPlugin`).
//!
//! Replaces static unbaked mannequins with 4 Cycles-baked, 27-joint rigged CC0 MakeHuman HM08
//! characters (`char_claire_parisian.glb`, `char_julien_parisian.glb`, `char_elena_alpine.glb`,
//! `char_marcus_engineer.glb`) driven 100% by real simulation state — ZERO random decorative spawns:
//! 1. **Showcase Simulation Bridge (`SiteCastRoot` -> `sandbox_world::site_cast_sim`):**
//!    Evaluates [`evaluate_site_cast`] every frame from live [`CircadianLightingState`],
//!    [`CityBlockStreamingState`] (`KonbiniLiveShelfState` & `--port-shock`), and
//!    [`AlpineHudState`] (`AlpinePilgrimageReport` `SpO2` / AMS), driving live walking corridors,
//!    action-grounded seated café/pavilion dining, `--port-shock` clerk shelf audits, nuclear valve
//!    inspections, and alpine switchback ascents.
//! 2. **Living-World Town Resident Plug-In (`LivingResidentCastBridge`):**
//!    Directly upgrades real simulated [`sandbox_world::inhabitants::Resident`] entities inside
//!    living-world `ArchVizPerspective` town interiors onto our `v35` Cycles-baked characters,
//!    matching `occupation`, `interior_use`, `appearance`, `activity`, `seated_at`, and `facing`.
//! 3. **Cycles PBR Preservation:** Preserves all baked `1024×1024` skin/brow/AO, tailored fabric,
//!    and alpha-feathered hair-card maps verbatim while adding wet corneal `clearcoat`, subtle
//!    subsurface skin scatter, and double-sided `AlphaMode::Mask` on hair cards in `PostUpdate`
//!    (zero `Update` schedule ambiguities!).
#![warn(clippy::unwrap_used)]

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use bevy::{gltf::GltfAssetLabel, prelude::*};
use sandbox_world::biomech_v12::{
    FootwearGaitClass, FootwearSpecV12, InertialSpring1D, PropPendulum1Dof,
    compute_foot_bank_rad, compute_vor_gaze_v13, pcg_unit_f32, thoracic_breath_pitch_rad,
};
use sandbox_world::site_cast_sim::{
    ActorAffordance, ActorArchetype, ActorHeldProp, ActorPosture, SiteCastSite, SiteSimInputs,
    evaluate_site_cast,
};

/// `PostUpdate` ordering set for all `CharacterCastPlugin` transform/prop updates so camera
/// followers (`F8` resident follow-cam) read freshly stepped actor poses before transform propagation.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CharacterCastPostSet;

use crate::{
    Expedition, ExplorerView,
    alpine_hud::AlpineHudState,
    assembly_view::LegacyClerkBody,
    city_block_indirect::CityBlockStreamingState,
    ground,
    lighting_cycle::CircadianLightingState,
};

/// Maximum radius (`m`) around the active `ArchViz` camera where legacy procedural `Clerk`
/// outdoor/transit/market figures are hidden and upgraded to `v39` Cycles-baked rigged humans.
pub const CLERK_UPGRADE_RADIUS_M: f32 = 38.0;
/// Hard performance cap on simultaneous near-field `Clerk -> Cycles` upgrades in `ArchViz`.
pub const MAX_NEARBY_CLERK_UPGRADES: usize = 20;

/// Seven curated European tailored wool/tweed/loden/claret garment modulation tints (`0.92..1.14`)
/// preserving 100% of Cycles-baked AO, button shadowing & fabric weave normals while keeping
/// dark navy/charcoal tailored coats clearly readable even in outdoor town shadows (`v40`).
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

/// Attached to any showcase scene root to spawn & simulate its action-grounded `SiteCastSim` actors.
#[derive(Component, Clone, Copy, Debug)]
pub struct SiteCastRoot {
    pub site: SiteCastSite,
}

/// Tag placed on the standalone Konbini POS XPBD linen apron so it hides automatically whenever
/// `--port-shock` sends Claire out into the import aisle (`AuditingImportShelf`).
#[derive(Component, Clone, Copy, Debug)]
pub struct KonbiniPosApron;

/// One observed living-world [`sandbox_world::inhabitants::Resident`] projected into `ArchViz`.
#[derive(Clone, Debug)]
pub struct ObservedLivingResident {
    pub resident_id: u64,
    pub archetype: ActorArchetype,
    pub posture: ActorPosture,
    pub world_pos: Vec3,
    pub yaw_rad: f32,
    pub phase_offset_s: f32,
    pub visible: bool,
}

/// Live bridge written by `assembly_view::inhabited::sync` (`Update`) and consumed by
/// `CharacterCastPlugin` (`PostUpdate`) to render living-world residents with `v35` Cycles rigs.
#[derive(Resource, Default, Debug)]
pub struct LivingResidentCastBridge {
    pub active: bool,
    pub residents: Vec<ObservedLivingResident>,
}

/// Attached to every live `v38` Cycles-baked character entity (both showcase & living-world).
#[derive(Component, Clone, Debug)]
pub struct SimCastActor {
    pub actor_key: String,
    pub archetype: ActorArchetype,
    pub desired_posture: ActorPosture,
    pub active_posture: Option<ActorPosture>,
    pub desired_held_prop: ActorHeldProp,
    pub phase_offset_s: f32,
    /// Smoothed horizontal ground speed (`m/s`) used to lock walk/climb clip playback speed (`0%` slip).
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
    /// Organic stature variation (`0.955..=1.045`) applied uniformly to the character root transform.
    pub height_scale: f32,
    /// `v13` Bollo-2018 quintic yaw inertialization spring eliminating discrete turn-snap pops.
    pub yaw_inertial: InertialSpring1D,
    /// `v13` VOR `head_free = 0.88` live cervical gaze counter-rotation (`rad`).
    pub vor_head_yaw_rad: f32,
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
    archetype: ActorArchetype,
    posture: ActorPosture,
    move_speed_mps: f32,
    idle_detune: f32,
) -> f32 {
    match posture {
        ActorPosture::WalkNatural => {
            (move_speed_mps / archetype.natural_walk_speed_mps()).clamp(0.32, 1.48)
        }
        ActorPosture::StrutBrisk => {
            (move_speed_mps / (archetype.natural_walk_speed_mps() * 1.16)).clamp(0.30, 1.48)
        }
        ActorPosture::CarryBag => {
            (move_speed_mps / (archetype.natural_walk_speed_mps() * 0.94)).clamp(0.32, 1.42)
        }
        ActorPosture::ClimbStairs => {
            (move_speed_mps / archetype.natural_climb_speed_mps()).clamp(0.35, 1.45)
        }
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
struct LivingResidentActorRoot(u64);

/// Upgraded `v39` Cycles-baked human replacing the legacy blocky procedural `ExplorerView` player
/// whenever `ArchVizPerspective` is active inside the living open world.
#[derive(Component)]
struct PlayerCastActorRoot;

/// Upgraded `v39` Cycles-baked human replacing a near-field legacy `LegacyClerkBody`
/// (outdoor crowds, transit, parking, markets, airports, ferries, rail) in `ArchVizPerspective`.
#[derive(Component)]
struct ClerkUpgradeActorRoot(Entity);

/// World-space anchor spawning the live `SiteCastSite::PeakCastleHotel` holiday & banquet cast
/// whenever `ArchVizPerspective` approaches the `geology_v3` Alpine Peak Castle Citadel.
#[derive(Component)]
struct PeakCastleCastAnchor;

/// World-space anchor layering `2K` Parisian flagstone/cobblestone paving + Report 58 warm indirect
/// sky-bounce fill onto all living-world Oldenburg Third Places (`CivicPlaza`, `Cafe`, `TavernPub`).
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
struct ThirdPlace2KAnchor(worldgen::Point);

#[derive(Component)]
struct ActorFootwearAttached;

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
/// and prop `+Z` with actor FORWARD, measured directly from Blender 5.3 evaluated pose bones.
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
    // Briefcase meshes
    case_body: Handle<Mesh>,
    case_flap: Handle<Mesh>,
    case_strap: Handle<Mesh>,
    case_clasp: Handle<Mesh>,
    case_handle_bar: Handle<Mesh>,
    case_handle_post: Handle<Mesh>,
    // Trekking pole meshes
    pole_grip: Handle<Mesh>,
    pole_collar: Handle<Mesh>,
    pole_shaft: Handle<Mesh>,
    pole_basket: Handle<Mesh>,
    pole_tip: Handle<Mesh>,
    // Open hardcover book meshes
    book_spine: Handle<Mesh>,
    book_cover: Handle<Mesh>,
    book_pages: Handle<Mesh>,
    // Glazed porcelain espresso cup meshes
    cup_body: Handle<Mesh>,
    cup_crema: Handle<Mesh>,
    cup_handle: Handle<Mesh>,
    // Seasoned cast-iron skillet meshes
    skillet_pan: Handle<Mesh>,
    skillet_sear: Handle<Mesh>,
    skillet_handle: Handle<Mesh>,
    // Turned olivewood tasting spoon meshes
    spoon_shaft: Handle<Mesh>,
    spoon_bowl: Handle<Mesh>,
    // Woven French market tote & produce meshes
    tote_body: Handle<Mesh>,
    tote_strap: Handle<Mesh>,
    tote_tomato: Handle<Mesh>,
    tote_herb: Handle<Mesh>,
    tote_baguette: Handle<Mesh>,
    // Glowing brass heist lantern meshes
    lantern_cap: Handle<Mesh>,
    lantern_glass: Handle<Mesh>,
    lantern_post: Handle<Mesh>,
    // Glacier-quenched butchery cleaver meshes
    cleaver_blade: Handle<Mesh>,
    cleaver_handle: Handle<Mesh>,
    // Cremona amber-varnished luthier violin meshes
    violin_lower_bout: Handle<Mesh>,
    violin_upper_bout: Handle<Mesh>,
    violin_neck: Handle<Mesh>,
    violin_tailpiece: Handle<Mesh>,
    // `v46` Report 64 modular `v12` bone-socketed footwear hardware/sole accents (`M1 = 0` KTX2 PBR!)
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
            shoe_lug_sole: meshes.add(Cuboid::new(0.080, 0.011, 0.205)),
            shoe_welt_collar: meshes.add(Cylinder::new(0.052, 0.018)),
            shoe_crimson_sole: meshes.add(Cuboid::new(0.068, 0.009, 0.142)),
            shoe_heel_pin: meshes.add(Cylinder::new(0.011, 0.052)),
            shoe_loafer_bar: meshes.add(Cuboid::new(0.068, 0.009, 0.018)),
            shoe_cork_wedge: meshes.add(Cuboid::new(0.082, 0.018, 0.200)),
        }
    }
}

#[derive(Component)]
struct CastMaterialPolished;

#[derive(Clone)]
struct ArchetypeAssetBundle {
    scene: Handle<WorldAsset>,
    graph: Handle<AnimationGraph>,
    nodes: [AnimationNodeIndex; ActorPosture::CLIP_COUNT],
}

/// Pre-loaded `v41` Cycles-baked scenes, 12-clip [`AnimationGraph`]s (`0..=11`) & shared PBR hand props.
#[derive(Resource)]
struct CharacterCastAssets {
    claire: ArchetypeAssetBundle,
    julien: ArchetypeAssetBundle,
    elena: ArchetypeAssetBundle,
    marcus: ArchetypeAssetBundle,
    props: HeldPropAssets,
}

impl CharacterCastAssets {
    fn load(
        server: &AssetServer,
        graphs: &mut Assets<AnimationGraph>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Self {
        let build_one = |arch: ActorArchetype, graphs: &mut Assets<AnimationGraph>| {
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
        Self {
            claire: build_one(ActorArchetype::ClaireParisian, graphs),
            julien: build_one(ActorArchetype::JulienParisian, graphs),
            elena: build_one(ActorArchetype::ElenaAlpine, graphs),
            marcus: build_one(ActorArchetype::MarcusEngineer, graphs),
            props: HeldPropAssets::load(server, meshes, materials),
        }
    }

    fn get(&self, arch: ActorArchetype) -> &ArchetypeAssetBundle {
        match arch {
            ActorArchetype::ClaireParisian => &self.claire,
            ActorArchetype::JulienParisian => &self.julien,
            ActorArchetype::ElenaAlpine => &self.elena,
            ActorArchetype::MarcusEngineer => &self.marcus,
        }
    }
}

/// Ensure character mesh has MikkTSpace tangents so baked tangent-space normals shade cleanly.
pub fn ensure_character_tangents(mesh: &mut Mesh) -> bool {
    if mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_none() && mesh.generate_tangents().is_ok() {
        return true;
    }
    false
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

pub(crate) fn classify_v35_mesh_slot(name: &str) -> V35MaterialSlot {
    if name.contains("Body") {
        V35MaterialSlot::Skin
    } else if name.contains("Eyes") {
        V35MaterialSlot::Eye
    } else if name.contains("HairCards") {
        V35MaterialSlot::HairCards
    } else if name.contains("ScalpCap") {
        V35MaterialSlot::ScalpCap
    } else if name.contains("Boots") || name.contains("Belt") {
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

#[allow(clippy::too_many_arguments)]
fn sync_peak_castle_cast_anchor(
    mut commands: Commands,
    expedition: Option<Res<Expedition>>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut weath_mats: Option<ResMut<Assets<crate::assembly_view::surfaces::FacadeWeatheringMaterial>>>,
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
        if (p.x - castle.anchor.x).abs().max((p.y - castle.anchor.y).abs()) > 160 {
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

            // `v44` Option 2: 2K BC7/BC5 PBR Exterior Courtyard Flagstones, Valet Cobblestones,
            // Mossy Weathered Limestone Curtain Facades & Report 58 Indirect Sky-Bounce Fill!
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
                let curtain_mesh = meshes.add(build_tiled_box_mesh(Vec3::new(0.06, 8.2, 19.6), 2.4));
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
            // Restrained warm indirect bounce lifting shaded courtyard alcoves without washing night sky.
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

/// Mounts `2K` Parisian flagstone/cobblestone paving and Report 58 warm indirect sky-bounce fill
/// onto ALL nearby living-world Oldenburg Third Places (`CivicPlaza`, `Cafe` & `TavernPub` patios).
#[allow(clippy::too_many_arguments)]
fn sync_third_place_2k_anchors(
    mut commands: Commands,
    expedition: Option<Res<Expedition>>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut anchors: Query<(Entity, &ThirdPlace2KAnchor, &mut Transform)>,
) {
    let targets: Vec<(worldgen::Point, worldgen::regional::ThirdPlaceKind, Vec3, f32, f32)> =
        expedition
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
                    // Corner Roastery Cafe exterior sidewalk patio (`y = 0.156`, +8 mm proud of concrete!)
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
                    // Oak & Brass Tavern cobbled entrance terrace (`y = 0.208`, +8 mm proud of plinth!)
                    commands.spawn((
                        Name::new("TavernTerraceCobble2K"),
                        Mesh3d(meshes.add(build_tiled_ground_mesh(
                            Vec3::new(w * 0.5, 0.208, d + 0.79),
                            w + 0.96,
                            1.42,
                            1.70,
                        ))),
                        MeshMaterial3d(mat),
                        Transform::IDENTITY,
                        ChildOf(root),
                    ));
                    commands.spawn((
                        Name::new("TavernTerraceWarmBounce"),
                        PointLight {
                            color: Color::srgb(1.0, 0.86, 0.64),
                            intensity: 280_000.0,
                            range: 16.0,
                            radius: 1.4,
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        Transform::from_xyz(w * 0.5, 3.4, d + 0.8),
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

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_site_cast_actors(
    mut commands: Commands,
    time: Res<Time>,
    assets: Option<Res<CharacterCastAssets>>,
    circadian: Option<Res<CircadianLightingState>>,
    city_block: Option<Res<CityBlockStreamingState>>,
    alpine_hud: Option<Res<AlpineHudState>>,
    site_roots: Query<(Entity, &SiteCastRoot)>,
    mut existing_actors: Query<(Entity, &ChildOf, &mut SimCastActor, &mut Transform)>,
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
    let (shelves, port_shock) = city_block
        .as_deref()
        .map_or((None, false), |cb| {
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

    // Index already-spawned actors by `(parent_root, actor_key)` so updates are O(1) & flicker-free!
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
            let target_pos = Vec3::from_array(spec.local_pos);
            let key = (root_ent, spec.actor_id.to_string());
            if let Some(&actor_ent) = existing_map.get(&key) {
                if let Ok((_, _, mut actor, mut tf)) = existing_actors.get_mut(actor_ent) {
                    // Smooth angular-rate-limited heading + v13 Bollo inertialization, footwear-aware c_foot_bank & VOR gaze!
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

                    let fw = FootwearSpecV12::for_resident_seed(
                        crate::life_sim_hud::actor_key_seed(&actor.actor_key),
                    );
                    let inert_off = actor.yaw_inertial.step(dt);
                    let bank_rad = compute_foot_bank_rad(
                        0.0,
                        actor.yaw_vel_rad_s * actor.move_speed_mps,
                        fw,
                    )
                    .clamp(-0.075, 0.075);
                    let vor = compute_vor_gaze_v13(
                        actor.smoothed_yaw_rad,
                        actor.yaw_vel_rad_s,
                        spec.yaw_rad,
                        time.elapsed_secs() + actor.phase_offset_s,
                    );
                    actor.vor_head_yaw_rad = vor.head_yaw_local_rad;
                    let breath_rad = if !spec.posture.is_locomotion() {
                        thoracic_breath_pitch_rad(time.elapsed_secs(), actor.phase_offset_s) * 0.24
                    } else {
                        0.0
                    };
                    tf.translation = target_pos;
                    tf.rotation = Quat::from_rotation_y(actor.smoothed_yaw_rad + inert_off * 0.25)
                        * Quat::from_rotation_z(bank_rad)
                        * Quat::from_rotation_x(breath_rad);
                    actor.desired_posture = spec.posture;
                    actor.desired_held_prop = spec.held_prop;
                }
            } else {
                let arch_bundle = assets.get(spec.archetype);
                let detune = actor_speed_detune(spec.actor_id);
                commands.spawn((
                    Name::new(format!("SimCast_{}", spec.actor_id)),
                    SimCastActor {
                        actor_key: spec.actor_id.to_string(),
                        archetype: spec.archetype,
                        desired_posture: spec.posture,
                        active_posture: None,
                        desired_held_prop: spec.held_prop,
                        phase_offset_s: spec.anim_phase_s,
                        move_speed_mps: spec.move_speed_mps,
                        prev_speed_mps: spec.move_speed_mps,
                        smoothed_yaw_rad: spec.yaw_rad,
                        yaw_vel_rad_s: 0.0,
                        idle_speed_detune: detune,
                        prev_pos: target_pos,
                        wardrobe_tint: [1.0, 1.0, 1.0],
                        height_scale: 1.0,
                        yaw_inertial: InertialSpring1D::default(),
                        vor_head_yaw_rad: 0.0,
                    },
                    WorldAssetRoot(arch_bundle.scene.clone()),
                    Transform::from_translation(target_pos)
                        .with_rotation(Quat::from_rotation_y(spec.yaw_rad)),
                    Visibility::Visible,
                    ChildOf(root_ent),
                ));
            }
        }
    }

    // Keep Konbini's standalone XPBD linen apron aligned ONLY while Claire tends the POS counter!
    let apron_vis = if clerk_at_pos {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for mut vis in &mut aprons {
        vis.set_if_neq(apron_vis);
    }
}

#[allow(clippy::type_complexity)]
fn sync_living_resident_actors(
    mut commands: Commands,
    time: Res<Time>,
    assets: Option<Res<CharacterCastAssets>>,
    bridge: Res<LivingResidentCastBridge>,
    mut spawned: Query<(
        Entity,
        &LivingResidentActorRoot,
        &mut SimCastActor,
        &mut Transform,
        &mut Visibility,
    )>,
) {
    let Some(assets) = assets.as_deref() else {
        return;
    };

    if !bridge.active || bridge.residents.is_empty() {
        for (ent, _, _, _, _) in &spawned {
            commands.entity(ent).try_despawn();
        }
        return;
    }

    let mut by_id: HashMap<u64, Entity> = HashMap::new();
    for (ent, tag, _, _, _) in &spawned {
        by_id.insert(tag.0, ent);
    }

    let dt = time.delta_secs().clamp(1e-4, 0.1);
    // Smooth exponential damping across discrete living-world sim ticks (eliminates choppy chess-piece hops!)
    let pos_alpha = 1.0 - (-5.5 * dt).exp();
    let yaw_alpha = 1.0 - (-7.0 * dt).exp();

    for obs in &bridge.residents {
        let vis = if obs.visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        // Subtle deterministic ±0.11 rad organic standing heading variation so residents never align like rigid chessmen
        let organic_yaw_bias = ((obs.resident_id.wrapping_mul(2_654_435_761) & 0xff) as f32 / 255.0
            - 0.5)
            * 0.22;
        if let Some(ent) = by_id.remove(&obs.resident_id) {
            if let Ok((_, _, mut actor, mut tf, mut cur_vis)) = spawned.get_mut(ent) {
                let prev = tf.translation;
                actor.prev_speed_mps = actor.move_speed_mps;
                if prev.distance_squared(obs.world_pos) > 9.0 {
                    tf.translation = obs.world_pos;
                    actor.smoothed_yaw_rad = obs.yaw_rad + organic_yaw_bias;
                    actor.yaw_vel_rad_s = 0.0;
                    actor.move_speed_mps = 0.0;
                } else {
                    tf.translation = prev.lerp(obs.world_pos, pos_alpha);
                    let delta_xz = Vec2::new(
                        tf.translation.x - prev.x,
                        tf.translation.z - prev.z,
                    );
                    let inst_speed = delta_xz.length() / dt;
                    actor.move_speed_mps = actor.move_speed_mps * 0.78 + inst_speed * 0.22;

                    // While walking smoothly across tiles, face actual travel vector; when settled, ease into organic facing
                    let desired_yaw = if actor.move_speed_mps > 0.16 && delta_xz.length_squared() > 1e-6 {
                        delta_xz.x.atan2(delta_xz.y)
                    } else if obs.posture == ActorPosture::SitTable {
                        obs.yaw_rad
                    } else {
                        obs.yaw_rad + organic_yaw_bias
                    };
                    let dyaw = shortest_angle_delta(actor.smoothed_yaw_rad, desired_yaw);
                    let step = (dyaw * yaw_alpha).clamp(-3.8 * dt, 3.8 * dt);
                    actor.smoothed_yaw_rad += step;
                    actor.yaw_vel_rad_s = actor.yaw_vel_rad_s * 0.75 + (step / dt) * 0.25;
                }
                actor.prev_pos = tf.translation;
                let bank_rad = (-actor.yaw_vel_rad_s * actor.move_speed_mps * 0.045)
                    .clamp(-0.075, 0.075);
                let breath_rad = if actor.move_speed_mps <= 0.16 {
                    thoracic_breath_pitch_rad(time.elapsed_secs(), actor.phase_offset_s) * 0.24
                } else {
                    0.0
                };
                tf.rotation = Quat::from_rotation_y(actor.smoothed_yaw_rad)
                    * Quat::from_rotation_z(bank_rad)
                    * Quat::from_rotation_x(breath_rad);

                // Velocity-coupled living-world posture gating (never march in place when halted, never glide stiffly when moving!)
                let effective_posture = if matches!(obs.posture, ActorPosture::SitTable | ActorPosture::SitReading) {
                    obs.posture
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
            let arch_bundle = assets.get(obs.archetype);
            let key = format!("resident_{}", obs.resident_id);
            let detune = actor_speed_detune(&key);
            let tint = living_wardrobe_tint(obs.resident_id);
            let h_scale = living_height_scale(obs.resident_id);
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
            commands.spawn((
                Name::new(format!("LivingResidentV39_{}", obs.resident_id)),
                LivingResidentActorRoot(obs.resident_id),
                SimCastActor {
                    actor_key: key,
                    archetype: obs.archetype,
                    desired_posture: init_posture,
                    active_posture: None,
                    desired_held_prop: ActorHeldProp::from_posture(init_posture),
                    phase_offset_s: obs.phase_offset_s,
                    move_speed_mps: 0.0,
                    prev_speed_mps: 0.0,
                    smoothed_yaw_rad: init_yaw,
                    yaw_vel_rad_s: 0.0,
                    idle_speed_detune: detune,
                    prev_pos: obs.world_pos,
                    wardrobe_tint: tint,
                    height_scale: h_scale,
                    yaw_inertial: InertialSpring1D::default(),
                    vor_head_yaw_rad: 0.0,
                },
                WorldAssetRoot(arch_bundle.scene.clone()),
                Transform::from_translation(obs.world_pos)
                    .with_rotation(Quat::from_rotation_y(init_yaw))
                    .with_scale(Vec3::splat(h_scale)),
                vis,
            ));
        }
    }

    // Despawn any resident rig no longer in the observed room!
    for (_, stale_ent) in by_id {
        commands.entity(stale_ent).try_despawn();
    }
}

/// Replaces the legacy blocky orange-jacket `ExplorerView` procedural player figure whenever
/// `ArchVizPerspective` is active, projecting a tailored `v39` Cycles-baked human in living-world
/// scenes (while keeping `ExplorerView`'s `Transform` moving for camera tracking & classic ortho modes).
#[allow(clippy::type_complexity)]
fn sync_archviz_player_cast_actor(
    mut commands: Commands,
    time: Res<Time>,
    assets: Option<Res<CharacterCastAssets>>,
    expedition: Option<Res<Expedition>>,
    cameras: Query<&Transform, (With<Camera3d>, Without<ExplorerView>, Without<PlayerCastActorRoot>)>,
    mut explorers: Query<
        (&Transform, &mut Visibility),
        (With<ExplorerView>, Without<PlayerCastActorRoot>, Without<Camera3d>),
    >,
    mut player_actors: Query<
        (Entity, &mut SimCastActor, &mut Transform, &mut Visibility),
        (With<PlayerCastActorRoot>, Without<ExplorerView>, Without<Camera3d>),
    >,
) {
    let Some(exp) = expedition.as_deref() else {
        return;
    };
    let in_archviz = exp.is_archviz();
    let show_living_player = in_archviz && exp.proc_interior.is_none();

    if !in_archviz {
        for (ent, _, _, _) in &player_actors {
            commands.entity(ent).try_despawn();
        }
        return;
    }

    let mut explorer_pos = None;
    for (tf, mut vis) in &mut explorers {
        // Hide the legacy blocky orange-jacket procedural figure in ALL ArchViz scenes!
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

    // Guard against camera skull-clipping if the ArchViz eye is right on top of the player anchor.
    let cam_too_close = cameras
        .iter()
        .next()
        .is_some_and(|cam_tf| cam_tf.translation.distance_squared(world_pos + Vec3::Y * 1.45) < 0.90);
    let target_vis = if cam_too_close {
        Visibility::Hidden
    } else {
        Visibility::Visible
    };

    let dt = time.delta_secs().clamp(1e-4, 0.1);
    let pos_alpha = 1.0 - (-8.0 * dt).exp();
    let yaw_alpha = 1.0 - (-7.5 * dt).exp();

    if let Ok((_, mut actor, mut tf, mut vis)) = player_actors.single_mut() {
        let prev = tf.translation;
        actor.prev_speed_mps = actor.move_speed_mps;
        if prev.distance_squared(world_pos) > 12.0 {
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
        let bank_rad = (-actor.yaw_vel_rad_s * actor.move_speed_mps * 0.045).clamp(-0.075, 0.075);
        tf.rotation = Quat::from_rotation_y(actor.smoothed_yaw_rad) * Quat::from_rotation_z(bank_rad);
        actor.desired_posture = if actor.move_speed_mps > 0.16 {
            ActorPosture::WalkNatural
        } else {
            ActorPosture::IdleRelaxed
        };
        vis.set_if_neq(target_vis);
    } else {
        let archetype = ActorArchetype::JulienParisian;
        let arch_bundle = assets.get(archetype);
        let init_yaw = 0.42_f32;
        commands.spawn((
            Name::new("ArchVizPlayerV39_Julien"),
            PlayerCastActorRoot,
            SimCastActor {
                actor_key: "archviz_player".to_string(),
                archetype,
                desired_posture: ActorPosture::IdleRelaxed,
                active_posture: None,
                desired_held_prop: ActorHeldProp::None,
                phase_offset_s: 0.35,
                move_speed_mps: 0.0,
                prev_speed_mps: 0.0,
                smoothed_yaw_rad: init_yaw,
                yaw_vel_rad_s: 0.0,
                idle_speed_detune: 0.98,
                prev_pos: world_pos,
                wardrobe_tint: [0.96, 1.04, 1.14], // Readable Parisian French slate-blue wool
                height_scale: 1.0,
                yaw_inertial: InertialSpring1D::default(),
                vor_head_yaw_rad: 0.0,
            },
            WorldAssetRoot(arch_bundle.scene.clone()),
            Transform::from_translation(world_pos).with_rotation(Quat::from_rotation_y(init_yaw)),
            target_vis,
        ));
    }
}

/// Upgrades near-field (`<= 38 m`, cap `20`) legacy procedural `LegacyClerkBody` figures
/// (outdoor crowds, transit, parking, markets, airports, ferries, rail) to `v39` Cycles-baked
/// tailored-wardrobe rigged characters whenever `ArchVizPerspective` views the living open world.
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
            vis.set_if_neq(Visibility::Inherited);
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
    // `v46` Frame-0 pre-warm: upgrade clerks near EITHER the active camera OR the player/plaza focal
    // point so `F8` follow-cam locks cleanly onto walking town residents from frame 0!
    let player_focus = expedition
        .as_deref()
        .map_or(cam_pos, |e| ground(e.world.player()) - ground(e.render_origin));
    let max_d2 = CLERK_UPGRADE_RADIUS_M * CLERK_UPGRADE_RADIUS_M;

    let mut candidates: Vec<(f32, Entity, LegacyClerkBody, Vec3, f32)> = Vec::new();
    for (body_ent, child_of, clerk, _) in &clerks {
        let Ok((parent_gtf, parent_tf, parent_vis)) = parents.get(child_of.parent()) else {
            continue;
        };
        if matches!(parent_vis, Some(Visibility::Hidden)) {
            continue;
        }
        let (pos, rot) = if let Some(gtf) = parent_gtf
            && gtf.translation().length_squared() > 1e-4
        {
            let (_, r, t) = gtf.to_scale_rotation_translation();
            (t, r)
        } else {
            (parent_tf.translation, parent_tf.rotation)
        };
        let d2 = pos
            .distance_squared(cam_pos)
            .min(pos.distance_squared(player_focus));
        if d2 <= max_d2 {
            // `grocery_clerk::Clerk` faces local `-Z`; `char_*.glb` faces local `+Z`.
            let fwd = rot * Vec3::NEG_Z;
            let yaw = fwd.x.atan2(fwd.z);
            candidates.push((d2, body_ent, *clerk, pos, yaw));
        }
    }
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    candidates.truncate(MAX_NEARBY_CLERK_UPGRADES);

    let chosen_ids: HashSet<Entity> = candidates.iter().map(|c| c.1).collect();
    for (body_ent, _, _, mut vis) in &mut clerks {
        let desired_vis = if chosen_ids.contains(&body_ent) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        vis.set_if_neq(desired_vis);
    }

    let mut by_body: HashMap<Entity, Entity> = HashMap::new();
    for (ent, tag, _, _, _) in &upgraded {
        by_body.insert(tag.0, ent);
    }

    let dt = time.delta_secs().clamp(1e-4, 0.1);
    let pos_alpha = 1.0 - (-8.5 * dt).exp();
    let yaw_alpha = 1.0 - (-7.5 * dt).exp();

    for (_, body_ent, clerk, world_pos, facing_yaw) in candidates {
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
                    let delta_xz =
                        Vec2::new(tf.translation.x - prev.x, tf.translation.z - prev.z);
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
            let archetype = ActorArchetype::for_living_resident(
                clerk.appearance,
                "resident",
                clerk.interior_use,
            );
            let arch_bundle = assets.get(archetype);
            let key = format!("clerk_{}", clerk.appearance);
            let detune = actor_speed_detune(&key);
            let tint = living_wardrobe_tint(clerk.appearance);
            let h_scale = living_height_scale(clerk.appearance);
            commands.spawn((
                Name::new(format!("ClerkUpgradeV39_{}", clerk.appearance)),
                ClerkUpgradeActorRoot(body_ent),
                SimCastActor {
                    actor_key: key,
                    archetype,
                    desired_posture: ActorPosture::IdleRelaxed,
                    active_posture: None,
                    desired_held_prop: ActorHeldProp::None,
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
                },
                WorldAssetRoot(arch_bundle.scene.clone()),
                Transform::from_translation(world_pos)
                    .with_rotation(Quat::from_rotation_y(facing_yaw))
                    .with_scale(Vec3::splat(h_scale)),
                Visibility::Visible,
            ));
        }
    }

    for (_, stale_ent) in by_body {
        commands.entity(stale_ent).try_despawn();
    }
}

fn polish_v35_character_materials(
    mut commands: Commands,
    parents: Query<&ChildOf>,
    actors: Query<&SimCastActor>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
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
        let (wardrobe_tint, actor_seed) = actors.get(actor_ent).map_or(
            ([1.0, 1.0, 1.0], 1_u64),
            |a| (a.wardrobe_tint, crate::life_sim_hud::actor_key_seed(&a.actor_key)),
        );
        let footwear = FootwearSpecV12::for_resident_seed(actor_seed);
        let pcg_micro = (pcg_unit_f32(actor_seed, 19) - 0.5) * 0.08;
        let Some(orig_mat) = materials.get(&mat_h.0).cloned() else {
            continue;
        };
        if let Some(mut mesh) = meshes.get_mut(&mesh_h.0) {
            let _ = ensure_character_tangents(&mut mesh);
        }

        let mesh_name = name_opt.map_or("", Name::as_str);
        let mut polished = orig_mat;
        match classify_v35_mesh_slot(mesh_name) {
            V35MaterialSlot::Skin => {
                // Keep Cycles-baked 1K skin + pixel brows + soft AO verbatim; satin skin + warm SSS!
                polished.perceptual_roughness = 0.64;
                polished.reflectance = 0.30;
                polished.diffuse_transmission = 0.10;
                polished.thickness = 0.015;
            }
            V35MaterialSlot::Eye => {
                // Keep Cycles-baked iris + sclera verbatim; add crisp wet corneal catchlights!
                polished.perceptual_roughness = 0.05;
                polished.reflectance = 0.62;
                polished.clearcoat = 0.96;
                polished.clearcoat_perceptual_roughness = 0.03;
            }
            V35MaterialSlot::HairCards => {
                // Enforce silky double-sided alpha-feathered hair card cutout!
                polished.alpha_mode = AlphaMode::Mask(0.32);
                polished.double_sided = true;
                polished.cull_mode = None;
                polished.perceptual_roughness = 0.44;
                polished.reflectance = 0.44;
            }
            V35MaterialSlot::ScalpCap => {
                polished.perceptual_roughness = 0.92;
                polished.reflectance = 0.12;
            }
            V35MaterialSlot::Boots => {
                // `v46` Report 64 luxury footwear PBR finish + Report 59 `pcg_u32` micro-roughness!
                let (tint, rough, coat) = footwear_pbr_finish(footwear, pcg_micro);
                let base_lin = polished.base_color.to_linear();
                polished.base_color = Color::linear_rgba(
                    (base_lin.red * tint[0]).clamp(0.0, 1.4),
                    (base_lin.green * tint[1]).clamp(0.0, 1.4),
                    (base_lin.blue * tint[2]).clamp(0.0, 1.4),
                    base_lin.alpha,
                );
                polished.perceptual_roughness = rough;
                polished.reflectance = 0.46;
                polished.clearcoat = coat;
                polished.clearcoat_perceptual_roughness = 0.14;
                polished.metallic = 0.04;
            }
            V35MaterialSlot::Garment => {
                // Calibrated matte tailored wool/herringbone/twill + Report 59 `pcg_u32` micro-grain
                let base_lin = polished.base_color.to_linear();
                polished.base_color = Color::linear_rgba(
                    base_lin.red * wardrobe_tint[0],
                    base_lin.green * wardrobe_tint[1],
                    base_lin.blue * wardrobe_tint[2],
                    base_lin.alpha,
                );
                polished.perceptual_roughness = (0.86 + pcg_micro).clamp(0.76, 0.94);
                polished.reflectance = 0.22;
                polished.metallic = 0.0;
            }
        }

        mat_h.0 = materials.add(polished);
        commands.entity(entity).insert(CastMaterialPolished);
    }
}

fn drive_sim_cast_animations(
    mut commands: Commands,
    assets: Option<Res<CharacterCastAssets>>,
    parents: Query<&ChildOf>,
    mut actors: Query<&mut SimCastActor>,
    mut players: Query<(
        Entity,
        &mut AnimationPlayer,
        Option<&AnimationGraphHandle>,
        Option<&mut AnimationTransitions>,
    )>,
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
        let Ok(mut actor) = actors.get_mut(actor_ent) else {
            continue;
        };
        let bundle = assets.get(actor.archetype);
        let node = bundle.nodes[actor.desired_posture.clip_index()];
        let target_speed = compute_stride_locked_speed(
            actor.archetype,
            actor.desired_posture,
            actor.move_speed_mps,
            actor.idle_speed_detune,
        );

        if graph_opt.is_none() || transitions_opt.is_none() {
            let mut transitions = AnimationTransitions::new();
            let active = transitions
                .play(&mut player, node, Duration::ZERO)
                .repeat();
            active.set_speed(target_speed);
            if actor.phase_offset_s > 0.0 {
                active.seek_to(actor.phase_offset_s);
            }
            commands.entity(player_ent).insert((
                AnimationGraphHandle(bundle.graph.clone()),
                transitions,
            ));
            actor.active_posture = Some(actor.desired_posture);
        } else if let Some(mut transitions) = transitions_opt {
            if actor.active_posture != Some(actor.desired_posture) {
                // Smooth 0.32 s cross-fade between postures (eliminates hard stop_all snaps!)
                let blend_s = match (actor.active_posture, actor.desired_posture) {
                    (Some(ActorPosture::WalkNatural), ActorPosture::ClimbStairs)
                    | (Some(ActorPosture::ClimbStairs), ActorPosture::WalkNatural) => 0.24,
                    _ => 0.34,
                };
                transitions
                    .play(&mut player, node, Duration::from_secs_f32(blend_s))
                    .repeat()
                    .set_speed(target_speed);
                actor.active_posture = Some(actor.desired_posture);
            } else if let Some(active) = player.animation_mut(node) {
                // Continuous velocity-coupled stride lock (eliminates foot skating/sliding!)
                active.set_speed(target_speed);
            }
        }
    }
}

fn spawn_briefcase_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    p: &HeldPropAssets,
) {
    // Calibrated in Blender 5.3 Carry_Bag R_Hand local frame: hangs vertically downward & 4.5cm outside thigh!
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
            Transform::from_translation(Vec3::new(0.0, 0.055, 0.0) + rot * Vec3::new(-0.042, 0.0, 0.0))
                .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    let parts = [
        (p.case_handle_bar.clone(), p.mat_leather.clone(), Vec3::new(0.0, 0.0, 0.0)),
        (p.case_handle_post.clone(), p.mat_brass.clone(), Vec3::new(0.0, -0.025, -0.052)),
        (p.case_handle_post.clone(), p.mat_brass.clone(), Vec3::new(0.0, -0.025, 0.052)),
        (p.case_body.clone(), p.mat_leather.clone(), Vec3::new(0.0, -0.184, 0.0)),
        (p.case_flap.clone(), p.mat_leather.clone(), Vec3::new(0.0, -0.090, 0.0)),
        (p.case_strap.clone(), p.mat_leather.clone(), Vec3::new(0.0, -0.184, -0.115)),
        (p.case_strap.clone(), p.mat_leather.clone(), Vec3::new(0.0, -0.184, 0.115)),
        (p.case_clasp.clone(), p.mat_brass.clone(), Vec3::new(0.0, -0.132, -0.115)),
        (p.case_clasp.clone(), p.mat_brass.clone(), Vec3::new(0.0, -0.132, 0.115)),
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
    // Calibrated in Blender 5.3 Climb_Stairs R_Hand frame: plants forward ~10 deg onto alpine stones!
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
        (p.pole_grip.clone(), p.mat_leather.clone(), Vec3::new(0.0, 0.01, 0.0), Quat::IDENTITY),
        (p.pole_collar.clone(), p.mat_brass.clone(), Vec3::new(0.0, 0.068, 0.0), Quat::IDENTITY),
        (p.pole_shaft.clone(), p.mat_aluminum.clone(), Vec3::new(0.0, -0.52, 0.0), Quat::IDENTITY),
        (p.pole_basket.clone(), p.mat_leather.clone(), Vec3::new(0.0, -0.94, 0.0), Quat::IDENTITY),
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
            Transform::from_translation(Vec3::new(0.0, 0.050, 0.0) + rot * Vec3::new(0.015, 0.024, 0.02))
                .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    for (mesh, mat, offset) in [
        (p.cup_body.clone(), p.mat_pages.clone(), Vec3::ZERO),
        (p.cup_crema.clone(), p.mat_espresso.clone(), Vec3::new(0.0, 0.028, 0.0)),
        (p.cup_handle.clone(), p.mat_pages.clone(), Vec3::new(-0.040, 0.002, 0.0)),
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
    // Calibrated in Blender 5.3 Sit_Reading L_Hand local frame: tilted toward reader's gaze!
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
            Transform::from_translation(Vec3::new(0.0, 0.052, 0.0) + rot * Vec3::new(-0.085, 0.032, 0.04))
                .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    let tilt = 0.36_f32;
    let parts = [
        (p.book_spine.clone(), p.mat_book_cover.clone(), Vec3::new(0.0, -0.004, 0.0), Quat::IDENTITY),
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
    // Calibrated in Blender 5.3 Work_Tending R_Hand frame: holds seasoned skillet level forward over flames!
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
            Transform::from_translation(Vec3::new(0.0, 0.052, 0.0) + rot * Vec3::new(0.0, 0.025, 0.04))
                .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    for (mesh, mat, offset) in [
        (p.skillet_handle.clone(), p.mat_cast_iron.clone(), Vec3::new(0.0, 0.010, 0.075)),
        (p.skillet_pan.clone(), p.mat_cast_iron.clone(), Vec3::new(0.0, 0.0, 0.255)),
        (p.skillet_sear.clone(), p.mat_sear_jus.clone(), Vec3::new(0.0, 0.016, 0.255)),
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
    // Calibrated in Blender 5.3 Work_Tending L_Hand frame: poised forward over Copper Expo Pass!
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
            Transform::from_translation(Vec3::new(0.0, 0.050, 0.0) + rot * Vec3::new(0.0, 0.018, 0.02))
                .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    for (mesh, mat, offset) in [
        (p.spoon_shaft.clone(), p.mat_olivewood.clone(), Vec3::new(0.0, 0.0, 0.095)),
        (p.spoon_bowl.clone(), p.mat_olivewood.clone(), Vec3::new(0.0, -0.003, 0.235)),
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
    // Calibrated in Blender 5.3 Carry_Bag R_Hand frame: structured provision basket filled with heirloom produce!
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
            Transform::from_translation(Vec3::new(0.0, 0.055, 0.0) + rot * Vec3::new(-0.052, 0.0, 0.0))
                .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    let parts = [
        (p.case_handle_bar.clone(), p.mat_leather.clone(), Vec3::new(0.0, 0.0, 0.0), Quat::IDENTITY),
        (p.tote_strap.clone(), p.mat_leather.clone(), Vec3::new(0.0, -0.044, -0.055), Quat::IDENTITY),
        (p.tote_strap.clone(), p.mat_leather.clone(), Vec3::new(0.0, -0.044, 0.055), Quat::IDENTITY),
        (p.tote_body.clone(), p.mat_wicker_tote.clone(), Vec3::new(0.0, -0.200, 0.0), Quat::IDENTITY),
        (p.tote_tomato.clone(), p.mat_produce_red.clone(), Vec3::new(-0.025, -0.072, -0.065), Quat::IDENTITY),
        (p.tote_tomato.clone(), p.mat_produce_red.clone(), Vec3::new(0.028, -0.074, -0.015), Quat::IDENTITY),
        (p.tote_herb.clone(), p.mat_produce_herb.clone(), Vec3::new(-0.015, -0.064, 0.072), Quat::from_rotation_y(0.35)),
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
    // Calibrated in Blender 5.3 Carry_Bag R_Hand frame: riveted brass heist lantern glowing warm gold!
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
            Transform::from_translation(Vec3::new(0.0, 0.055, 0.0) + rot * Vec3::new(-0.045, 0.0, 0.03))
                .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    for (mesh, mat, offset) in [
        (p.case_handle_bar.clone(), p.mat_brass.clone(), Vec3::new(0.0, 0.0, 0.0)),
        (p.lantern_cap.clone(), p.mat_brass.clone(), Vec3::new(0.0, -0.058, 0.0)),
        (p.lantern_glass.clone(), p.mat_lantern_glow.clone(), Vec3::new(0.0, -0.142, 0.0)),
        (p.lantern_cap.clone(), p.mat_brass.clone(), Vec3::new(0.0, -0.226, 0.0)),
        (p.lantern_post.clone(), p.mat_brass.clone(), Vec3::new(0.056, -0.142, 0.0)),
        (p.lantern_post.clone(), p.mat_brass.clone(), Vec3::new(-0.056, -0.142, 0.0)),
        (p.lantern_post.clone(), p.mat_brass.clone(), Vec3::new(0.0, -0.142, 0.056)),
        (p.lantern_post.clone(), p.mat_brass.clone(), Vec3::new(0.0, -0.142, -0.056)),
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
    // Calibrated in Blender 5.3 Work_Tending R_Hand frame: glacier-quenched steel butchery cleaver!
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
            Transform::from_translation(Vec3::new(0.0, 0.052, 0.0) + rot * Vec3::new(-0.015, 0.015, 0.05))
                .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    for (mesh, mat, offset) in [
        (p.cleaver_handle.clone(), p.mat_olivewood.clone(), Vec3::new(0.0, 0.0, 0.025)),
        (p.cleaver_blade.clone(), p.mat_aluminum.clone(), Vec3::new(0.0, -0.024, 0.195)),
        (p.case_clasp.clone(), p.mat_brass.clone(), Vec3::new(0.0, 0.0, 0.092)),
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
    // Calibrated in Blender 5.3 Work_Tending L_Hand frame: Cremona amber-varnished violin cradled by neck!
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
            Transform::from_translation(Vec3::new(0.0, 0.052, 0.0) + rot * Vec3::new(0.028, 0.024, 0.06))
                .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    for (mesh, mat, offset) in [
        (p.violin_neck.clone(), p.mat_cast_iron.clone(), Vec3::new(0.0, 0.012, 0.055)),
        (p.violin_upper_bout.clone(), p.mat_violin_amber.clone(), Vec3::new(0.0, 0.0, 0.195)),
        (p.violin_lower_bout.clone(), p.mat_violin_amber.clone(), Vec3::new(0.0, 0.0, 0.305)),
        (p.violin_tailpiece.clone(), p.mat_cast_iron.clone(), Vec3::new(0.0, 0.022, 0.315)),
        (p.case_clasp.clone(), p.mat_brass.clone(), Vec3::new(0.0, 0.024, 0.245)),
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

/// Attach shared textured PBR hand props to `R_Hand`/`L_Hand` bones of every live `SimCastActor`,
/// toggle visibility strictly by live `actor.desired_held_prop`, and step `v12` 4x sub-stepped
/// 1-DOF damped gravity pendulums (`Briefcase`, `BrassLantern`, `WovenMarketTote`) live every frame!
#[allow(clippy::type_complexity)]
fn sync_actor_hand_props(
    mut commands: Commands,
    time: Res<Time>,
    assets: Option<Res<CharacterCastAssets>>,
    parents: Query<&ChildOf>,
    actors: Query<&SimCastActor>,
    unattached_hands: Query<(Entity, &Name), Without<ActorHandPropsAttached>>,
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
        let Some(actor_ent) = find_actor_ancestor(hand_ent, &parents, &actors) else {
            continue;
        };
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
        let actor_opt = actors.get(socket.actor_ent).ok();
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
        FootwearGaitClass::HighHeel => ([0.92, 0.84, 0.88], (0.18 + pcg_micro).clamp(0.12, 0.28), 0.88),
        FootwearGaitClass::MidHeel => ([1.28, 1.02, 0.84], (0.34 + pcg_micro).clamp(0.24, 0.44), 0.46),
        FootwearGaitClass::BootHeavy => ([1.18, 0.96, 0.78], (0.58 + pcg_micro).clamp(0.46, 0.70), 0.14),
        FootwearGaitClass::BootAnkle => ([1.24, 0.98, 0.76], (0.42 + pcg_micro).clamp(0.32, 0.54), 0.30),
        FootwearGaitClass::SneakerAthletic => ([1.68, 1.64, 1.56], (0.72 + pcg_micro).clamp(0.62, 0.82), 0.06),
        FootwearGaitClass::FlatDress => ([1.34, 0.88, 0.82], (0.34 + pcg_micro).clamp(0.24, 0.44), 0.40),
        FootwearGaitClass::Sandal => ([1.48, 1.24, 0.92], (0.78 + pcg_micro).clamp(0.68, 0.88), 0.02),
    }
}

/// Mount Report 64 modular bone-socketed textured KTX2 PBR `v12` footwear hardware/sole accents
/// directly onto `L_Foot` & `R_Foot` bones (`M1 = 0`, aligned via exact measured GLB foot axes!).
#[allow(clippy::type_complexity)]
fn sync_actor_footwear_v12(
    mut commands: Commands,
    assets: Option<Res<CharacterCastAssets>>,
    parents: Query<&ChildOf>,
    actors: Query<&SimCastActor>,
    unattached_feet: Query<(Entity, &Name), Without<ActorFootwearAttached>>,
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
        let fw = FootwearSpecV12::for_resident_seed(crate::life_sim_hud::actor_key_seed(
            &actor.actor_key,
        ));
        let side_x = if bone_name == "L_Foot" { -0.118 } else { 0.118 };
        let rot = hand_socket_rotation(
            Vec3::new(side_x, -0.467, 0.877),
            Vec3::new(0.0, 0.883, 0.470),
        );
        let root = commands
            .spawn((
                Name::new(format!("FootwearV12_{}_{:?}", bone_name, fw.gait_class)),
                Transform::from_rotation(rot),
                Visibility::Visible,
                ChildOf(foot_ent),
            ))
            .id();

        let parts: Vec<(Handle<Mesh>, Handle<StandardMaterial>, Vec3)> = match fw.gait_class {
            FootwearGaitClass::HighHeel | FootwearGaitClass::MidHeel => vec![
                // Signature crimson outsole flash + tapered stiletto/kitten heel pin + gold ankle clasp
                (p.shoe_crimson_sole.clone(), p.mat_produce_red.clone(), Vec3::new(0.0, -0.062, 0.088)),
                (p.shoe_heel_pin.clone(), p.mat_brass.clone(), Vec3::new(0.0, -0.038, -0.034)),
                (p.shoe_welt_collar.clone(), p.mat_brass.clone(), Vec3::new(0.0, 0.032, 0.0)),
            ],
            FootwearGaitClass::BootHeavy => vec![
                // Heavy Vibram lug outsole + brushed brass equestrian stirrup / welt collar
                (p.shoe_lug_sole.clone(), p.mat_cast_iron.clone(), Vec3::new(0.0, -0.063, 0.052)),
                (p.shoe_welt_collar.clone(), p.mat_brass.clone(), Vec3::new(0.0, 0.048, 0.0)),
            ],
            FootwearGaitClass::BootAnkle => vec![
                // Burnished welt rim + brass Chelsea buckle accent
                (p.shoe_lug_sole.clone(), p.mat_leather.clone(), Vec3::new(0.0, -0.064, 0.052)),
                (p.shoe_welt_collar.clone(), p.mat_brass.clone(), Vec3::new(0.0, 0.036, 0.0)),
            ],
            FootwearGaitClass::SneakerAthletic => vec![
                // Sculpted bright cream/white chunky tech midsole + brushed heel stabilizer
                (p.shoe_lug_sole.clone(), p.mat_pages.clone(), Vec3::new(0.0, -0.062, 0.054)),
                (p.shoe_loafer_bar.clone(), p.mat_aluminum.clone(), Vec3::new(0.0, -0.042, -0.054)),
            ],
            FootwearGaitClass::FlatDress => vec![
                // Polished brass penny-loafer keeper bar across instep + clean stitched welt
                (p.shoe_loafer_bar.clone(), p.mat_brass.clone(), Vec3::new(0.0, 0.014, 0.088)),
                (p.shoe_lug_sole.clone(), p.mat_leather.clone(), Vec3::new(0.0, -0.065, 0.050)),
            ],
            FootwearGaitClass::Sandal => vec![
                // Braided golden cork espadrille wedge platform + raffia ankle collar
                (p.shoe_cork_wedge.clone(), p.mat_wicker_tote.clone(), Vec3::new(0.0, -0.059, 0.052)),
                (p.shoe_welt_collar.clone(), p.mat_olivewood.clone(), Vec3::new(0.0, 0.022, 0.0)),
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
        commands.entity(foot_ent).insert(ActorFootwearAttached);
    }
}

#[derive(Default, Clone, Copy, Debug)]
pub struct CharacterCastPlugin;

impl Plugin for CharacterCastPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LivingResidentCastBridge>()
            .add_systems(Startup, init_character_cast_assets)
            .add_systems(
                PostUpdate,
                (
                    sync_peak_castle_cast_anchor,
                    sync_third_place_2k_anchors,
                    sync_site_cast_actors,
                    sync_living_resident_actors,
                    sync_archviz_player_cast_actor,
                    sync_legacy_clerk_replacements,
                    polish_v35_character_materials,
                    drive_sim_cast_animations,
                    sync_actor_hand_props,
                    sync_actor_footwear_v12,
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

    #[test]
    fn tangent_synthesis_populates_missing_character_tangents() {
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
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
    fn v35_mesh_slot_classifier_matches_all_cycles_baked_parts() {
        assert_eq!(
            classify_v35_mesh_slot("char_claire_parisian_BodyMesh"),
            V35MaterialSlot::Skin
        );
        assert_eq!(
            classify_v35_mesh_slot("char_julien_parisian_EyesMesh"),
            V35MaterialSlot::Eye
        );
        assert_eq!(
            classify_v35_mesh_slot("char_elena_alpine_HairCardsMesh"),
            V35MaterialSlot::HairCards
        );
        assert_eq!(
            classify_v35_mesh_slot("char_marcus_engineer_ScalpCapMesh"),
            V35MaterialSlot::ScalpCap
        );
        assert_eq!(
            classify_v35_mesh_slot("char_claire_parisian_CoatMesh"),
            V35MaterialSlot::Garment
        );
    }

    #[test]
    fn stride_locked_playback_speed_matches_ground_velocity_and_detunes_idles() {
        let s_exact = compute_stride_locked_speed(
            ActorArchetype::MarcusEngineer,
            ActorPosture::WalkNatural,
            ActorArchetype::MarcusEngineer.natural_walk_speed_mps(),
            1.0,
        );
        assert!((s_exact - 1.0).abs() < 1e-4);

        let s_slow = compute_stride_locked_speed(
            ActorArchetype::ClaireParisian,
            ActorPosture::WalkNatural,
            0.78,
            1.0,
        );
        assert!((s_slow - (0.78 / 1.12)).abs() < 1e-3);

        let d1 = actor_speed_detune("resident_1");
        let d2 = actor_speed_detune("resident_2");
        assert!((0.92..=1.08).contains(&d1));
        assert_ne!(d1, d2);
    }

    #[test]
    fn v39_wardrobe_diversity_and_organic_stature_bounds() {
        let mut distinct_tints = HashSet::new();
        for id in 0..32_u64 {
            let tint = living_wardrobe_tint(id);
            for c in tint {
                assert!((0.90..=1.16).contains(&c), "tint {tint:?} out of readable PBR range");
            }
            distinct_tints.insert(tint.map(|v| (v * 100.0).round() as i32));
            let h = living_height_scale(id);
            assert!(
                (0.95..=1.05).contains(&h),
                "height scale {h} out of organic human range"
            );
        }
        assert!(
            distinct_tints.len() >= 6,
            "expected >= 6 tailored wardrobe palettes across 32 residents, got {}",
            distinct_tints.len()
        );
    }

    #[test]
    fn v44_held_prop_bindings_and_orthonormal_hand_sockets_cover_all_10_props() {
        assert_eq!(held_prop_for_posture(ActorPosture::CarryBag), Some(HeldPropKind::Briefcase));
        assert_eq!(
            held_prop_for_posture(ActorPosture::ClimbStairs),
            Some(HeldPropKind::TrekkingPole)
        );
        assert_eq!(held_prop_for_posture(ActorPosture::SitReading), Some(HeldPropKind::OpenBook));
        assert_eq!(held_prop_for_posture(ActorPosture::SitTable), Some(HeldPropKind::EspressoCup));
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

        for (up, fwd) in [
            (Vec3::new(0.140, -0.767, 0.626), Vec3::new(0.3175, 0.633, 0.705)),
            (Vec3::new(0.253, -0.447, 0.858), Vec3::new(-0.028, 0.883, 0.468)),
            (Vec3::new(-0.057, 0.187, 0.981), Vec3::new(-0.550, 0.814, -0.187)),
            (Vec3::new(0.191, 0.322, 0.927), Vec3::new(0.076, 0.937, -0.341)),
            (Vec3::new(0.152, -0.766, 0.624), Vec3::new(0.320, 0.636, 0.702)),
            (Vec3::new(-0.081, -0.104, 0.991), Vec3::new(0.519, 0.845, 0.132)),
            (Vec3::new(0.221, -0.827, 0.517), Vec3::new(0.340, 0.562, 0.754)),
        ] {
            let q = hand_socket_rotation(up, fwd);
            assert!(q.is_normalized(), "socket quaternion must be unit-length");
            let m = Mat3::from_quat(q);
            assert!((m.determinant() - 1.0).abs() < 1e-4, "must be right-handed det=+1");
        }
    }

    #[test]
    fn v46_footwear_pbr_and_foot_socket_axes_cover_all_16_archetypes() {
        for fw in FootwearSpecV12::CATALOG_16 {
            let (tint, rough, coat) = footwear_pbr_finish(fw, 0.01);
            assert!((0.10..=0.90).contains(&rough));
            assert!((0.0..=1.0).contains(&coat));
            assert!(tint.iter().all(|&c| c > 0.5 && c < 2.0));
        }
        for side_x in [-0.118_f32, 0.118_f32] {
            let q = hand_socket_rotation(
                Vec3::new(side_x, -0.467, 0.877),
                Vec3::new(0.0, 0.883, 0.470),
            );
            assert!(q.is_normalized());
            assert!((Mat3::from_quat(q).determinant() - 1.0).abs() < 1e-4);
        }
    }
}
