//! Unified canonical CC0 v3 `LOD0` (`72j`, `1.72 m`) player actor across both ISO and ArchViz.
//!
//! Replaces the legacy 12-joint skinned explorer rigs with a single `CharacterAssetRegistry`-backed
//! `cc0_human_v3_sculpt_lod0.glb` + `modular_wardrobe_v3_sculpt.glb` actor, driving all 72 joints
//! directly from `explorer_figure` / `explorer_walk`, mapping all 6 `ClothingState`s + indoor
//! backpack toggle onto `AssembledWardrobeSpec`, and re-socketing all 32 `RoutinePropKind`s onto
//! CC0 `L_Hand` / `R_Hand` / `Head` / `Spine1` joints with `0.22 s` cubic smoothstep easing.

use bevy::{
    asset::RenderAssetUsages,
    ecs::system::SystemParam,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use sandbox_world::{
    PrecipitationState,
    agents::AgentId,
    inhabitants::Temperament,
    resident_dna::ResidentDNA,
    routines::atomic::{BreakfastVariant, ClothingState},
    site_cast_sim::{ActorHeldProp, ActorPosture},
};
use worldgen::regional::SKINNED_EXPLORER_REGION_GENERATOR_VERSION;

use crate::{
    Expedition, ExplorerView, LaunchVisuals,
    character_cast::{
        AssembledWardrobeSpec, Cc0ActorSpawnSpec, Cc0BodyLod, Cc0BoneRole, CharacterAssetRegistry,
        CivicGroupCircleLaunch, PlayerCastActorRoot, ResidentMeshAssembler,
        SeatedDiningShowcaseLaunch, SimCastActor, WardrobeAttachedGarment,
        enforce_garment_albedo_floor, ensure_character_tangents, rebind_canonical_cc0_wardrobe,
        spawn_canonical_cc0_actor,
    },
    unified_motion::{
        ActorLocomotionState, ActorPostureInertializer, ActorSimLink, Cc0UnifiedActorRig,
        SkuGestureOverlay, apply_char_space_bone_delta, compute_foot_char_pitch_delta,
        evaluate_sku_gesture_overlay, posture_inertial_slot, posture_state_id,
    },
};

use super::{
    Cc0PropResocketed, Cc0PropSocketJoint, Cc0RoutinePropSocket, Joint, PropAnchor, RoutineProp,
    RoutinePropEase, RoutinePropKind, active_routine_props_with_variant, walk::CC0_PLAYER_HEIGHT_M,
};

/// Deterministic `0.22 s` cubic smoothstep scale-in duration (`Q-018` `0` pop-in).
pub const ROUTINE_PROP_EASE_DURATION_S: f32 = 0.22;
/// Minimum initial/terminal scale (`0.001`) eliminating 1-frame full-size routine-prop pop-in.
pub const ROUTINE_PROP_MIN_SCALE: f32 = 0.001;
/// Canonical uniform height scale on the `1.72 m` CC0 v3 `LOD0` player actor (`0.0 m` ISO/ArchViz jump).
pub const CC0_PLAYER_HEIGHT_SCALE: f32 = 1.0;

/// Minimum physically plausible linear RGB albedo floor for dark garments/boots (`#167` Q-019)
/// so ArchViz daylight and overcast frames never crush skinned trousers into `RGB(0,0,0)` tiles.
pub const MIN_DARK_GARMENT_ALBEDO_LINEAR: f32 = 0.045;

/// Deterministic cubic smoothstep scale-in curve mapping `progress_01` (`[0.0, 1.0]`) onto `[0.001, 1.0]`.
#[inline]
pub fn routine_prop_cubic_smoothstep_scale(progress_01: f32) -> f32 {
    let u = progress_01.clamp(0.0, 1.0);
    let smooth = u * u * (3.0 - 2.0 * u);
    ROUTINE_PROP_MIN_SCALE + (1.0 - ROUTINE_PROP_MIN_SCALE) * smooth
}

/// Canonical standing height of the unified CC0 v3 `LOD0` player actor in metres.
/// Identical across ISO (`is_archviz == false`) and ArchViz (`is_archviz == true`) — `0.0 m` jump.
#[inline]
pub const fn player_height_m_for_view(is_archviz: bool) -> f32 {
    let _ = is_archviz;
    CC0_PLAYER_HEIGHT_M
}

#[inline]
pub fn lift_dark_garment_albedo(rgb: [f32; 3], floor: f32) -> [f32; 3] {
    let luma = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
    if luma >= floor && rgb[0] >= floor && rgb[1] >= floor && rgb[2] >= floor {
        return rgb;
    }
    let mut out = if luma < floor {
        if luma > 1e-4 {
            let scale = floor / luma;
            [rgb[0] * scale, rgb[1] * scale, rgb[2] * scale]
        } else {
            // Pure-black fallback lifts to physically plausible dark charcoal-navy.
            [floor * 1.0, floor * 1.04, floor * 1.16]
        }
    } else {
        rgb
    };
    if luma < floor * 2.5 {
        out[0] = out[0].max(floor);
        out[1] = out[1].max(floor);
        out[2] = out[2].max(floor);
    }
    [
        out[0].clamp(0.0, 1.2),
        out[1].clamp(0.0, 1.2),
        out[2].clamp(0.0, 1.2),
    ]
}

/// Deterministic player `ResidentDNA` seeded from the world seed, shared identically across ISO
/// and ArchViz so face PCA morphs, skin tone, and hairstyle never shift on camera mode toggle.
pub fn player_resident_dna(world_seed: u64) -> ResidentDNA {
    ResidentDNA::from_resident(
        world_seed ^ 0x504C_4159,
        1990,
        1,
        "Explorer",
        worldgen::furnishing::InteriorUse::Domestic,
        Temperament::Steady,
        world_seed,
    )
}

/// Initial spawn and every later fitting must use the same person. A
/// resident whose appearance hasn't been materialized yet still has a
/// stable identity. Slot zero keeps the explorer's default if uncustomized.
fn controlled_identity(
    store: &sandbox_world::agents::AgentStore,
    id: AgentId,
    seed: u64,
) -> ResidentDNA {
    let saved = if id == AgentId(0) {
        store.dna_of(id)
    } else {
        store.dna_or_derive(id)
    };
    saved.unwrap_or_else(|| player_resident_dna(seed))
}

/// Canonical `ClothingState` + indoor/outdoor threshold + precipitation mapping onto
/// `modular_wardrobe_v3_sculpt.glb` (`100` primitives: `0..36` garments, `36..84` hair, `84..100` shoes).
///
/// All dark garment tints pass through `enforce_garment_albedo_floor` (`>= 0.045` linear) so
/// ArchViz daylight and overcast frames never crush trousers or coats into `RGB(0, 0, 0)`.
pub fn player_wardrobe_spec_for_clothing(
    dna: ResidentDNA,
    state: ClothingState,
    outdoors: bool,
    precip: PrecipitationState,
) -> AssembledWardrobeSpec {
    let working = state == ClothingState::WorkUniform;
    let mut spec = ResidentMeshAssembler::resolve_wardrobe_spec(dna, 12.0, precip, 18.0, working);
    let raining_outdoors = outdoors && !matches!(precip, PrecipitationState::None);

    // Keep exact `1.0` uniform scale (`1.72 m` standing height) across all outfits and views.
    spec.height_scale = CC0_PLAYER_HEIGHT_SCALE;

    match state {
        ClothingState::Sleepwear => {
            // Soft washed chambray thermal henley, indigo lounge joggers, knit house slippers, no coat.
            spec.inner_top_mesh_idx = 9; // garment_09_thermal_henley
            spec.bottom_mesh_idx = 21; // garment_21_athletic_joggers
            spec.outer_layer_mesh_idx = None;
            spec.footwear_mesh_idx = 96; // shoe_12_cloth_sole_scholar_slipper
            spec.inner_color = enforce_garment_albedo_floor(Color::srgb(0.42, 0.54, 0.72));
            spec.bottom_color = enforce_garment_albedo_floor(Color::srgb(0.28, 0.34, 0.48));
            spec.outer_color = spec.inner_color;
            spec.footwear_color = enforce_garment_albedo_floor(Color::srgb(0.76, 0.72, 0.66));
        }
        ClothingState::Everyday => {
            // Outdoors: signature alpine parka (or waterproof rain slicker in rain) + field boots.
            // Indoors: sheds outdoor coat & backpack, revealing casual oxford shirt + court sneakers.
            spec.inner_top_mesh_idx = if outdoors { 11 } else { 2 }; // flannel_workshirt / oxford_shirt
            spec.bottom_mesh_idx = 14; // garment_14_work_denim_jeans
            spec.outer_layer_mesh_idx = if raining_outdoors {
                Some(30) // garment_30_rain_slicker
            } else if outdoors {
                Some(31) // garment_31_alpine_parka
            } else {
                None
            };
            spec.footwear_mesh_idx = if outdoors { 99 } else { 92 }; // alpine_field_boot / court_sneaker
            spec.inner_color = enforce_garment_albedo_floor(Color::srgb(0.68, 0.64, 0.56));
            spec.bottom_color = enforce_garment_albedo_floor(Color::srgb(0.28, 0.36, 0.45));
            spec.outer_color = enforce_garment_albedo_floor(if raining_outdoors {
                Color::srgb(0.76, 0.58, 0.24)
            } else {
                Color::srgb(0.74, 0.43, 0.24)
            });
            spec.footwear_color = enforce_garment_albedo_floor(if outdoors {
                Color::srgb(0.36, 0.29, 0.26)
            } else {
                Color::srgb(0.72, 0.70, 0.66)
            });
        }
        ClothingState::WorkUniform => {
            // Indoors: clinical/craftsman teal scrub top; outdoors: workshop PPE jacket (or rain slicker).
            spec.inner_top_mesh_idx = 8; // garment_08_clinic_scrub_top
            spec.bottom_mesh_idx = 20; // garment_20_relaxed_work_trousers
            spec.outer_layer_mesh_idx = if raining_outdoors {
                Some(30) // garment_30_rain_slicker
            } else if outdoors {
                Some(33) // garment_33_workshop_ppe_jacket
            } else {
                None
            };
            spec.footwear_mesh_idx = 88; // shoe_04_lug_sole_combat_boot
            spec.inner_color = enforce_garment_albedo_floor(Color::srgb(0.28, 0.54, 0.52));
            spec.bottom_color = enforce_garment_albedo_floor(Color::srgb(0.28, 0.30, 0.35));
            spec.outer_color = enforce_garment_albedo_floor(if raining_outdoors {
                Color::srgb(0.76, 0.58, 0.24)
            } else {
                Color::srgb(0.26, 0.48, 0.47)
            });
            spec.footwear_color = enforce_garment_albedo_floor(Color::srgb(0.30, 0.27, 0.26));
        }
        ClothingState::Athletic => {
            // Forest-emerald athletic crew tee, charcoal joggers, technical runners.
            spec.inner_top_mesh_idx = 0; // garment_00_crew_tee
            spec.bottom_mesh_idx = 21; // garment_21_athletic_joggers
            spec.outer_layer_mesh_idx = if raining_outdoors {
                Some(30) // garment_30_rain_slicker
            } else if outdoors {
                Some(27) // garment_27_denim_trucker_jacket
            } else {
                None
            };
            spec.footwear_mesh_idx = 91; // shoe_07_carbon_tech_runner
            spec.inner_color = enforce_garment_albedo_floor(Color::srgb(0.28, 0.58, 0.38));
            spec.bottom_color = enforce_garment_albedo_floor(Color::srgb(0.27, 0.29, 0.34));
            spec.outer_color = enforce_garment_albedo_floor(if raining_outdoors {
                Color::srgb(0.76, 0.58, 0.24)
            } else {
                Color::srgb(0.32, 0.46, 0.38)
            });
            spec.footwear_color = enforce_garment_albedo_floor(Color::srgb(0.76, 0.78, 0.80));
        }
        ClothingState::Formal => {
            // Crisp poplin oxford, tailored wool dress slacks, structured blazer (or Parisian trench in rain).
            spec.inner_top_mesh_idx = 2; // garment_02_oxford_shirt
            spec.bottom_mesh_idx = 19; // garment_19_wool_dress_slacks
            spec.outer_layer_mesh_idx = Some(if raining_outdoors {
                24 // garment_24_parisian_trench
            } else {
                26 // garment_26_tailored_blazer
            });
            spec.footwear_mesh_idx = 93; // shoe_09_hand_welted_penny_loafer
            spec.inner_color = enforce_garment_albedo_floor(Color::srgb(0.84, 0.85, 0.87));
            spec.bottom_color = enforce_garment_albedo_floor(Color::srgb(0.27, 0.30, 0.38));
            spec.outer_color = enforce_garment_albedo_floor(if raining_outdoors {
                Color::srgb(0.56, 0.49, 0.38)
            } else {
                Color::srgb(0.27, 0.30, 0.38)
            });
            spec.footwear_color = enforce_garment_albedo_floor(Color::srgb(0.34, 0.25, 0.24));
        }
        ClothingState::ColdWeather => {
            // Oatmeal turtleneck + wool trousers; wool overcoat outdoors (rain slicker in rain), cardigan indoors.
            spec.inner_top_mesh_idx = 4; // garment_04_turtleneck
            spec.bottom_mesh_idx = 12; // garment_12_tailored_trousers
            spec.outer_layer_mesh_idx = Some(if raining_outdoors {
                30 // garment_30_rain_slicker
            } else if outdoors {
                25 // garment_25_wool_overcoat
            } else {
                29 // garment_29_chunky_cardigan
            });
            spec.footwear_mesh_idx = 89; // shoe_05_savile_chelsea_ankle_boot
            spec.inner_color = enforce_garment_albedo_floor(Color::srgb(0.70, 0.66, 0.58));
            spec.bottom_color = enforce_garment_albedo_floor(Color::srgb(0.27, 0.30, 0.37));
            spec.outer_color = enforce_garment_albedo_floor(if raining_outdoors {
                Color::srgb(0.76, 0.58, 0.24)
            } else if outdoors {
                Color::srgb(0.28, 0.36, 0.48)
            } else {
                Color::srgb(0.46, 0.39, 0.34)
            });
            spec.footwear_color = enforce_garment_albedo_floor(Color::srgb(0.32, 0.27, 0.24));
        }
    }

    spec
}

/// Slim chamfered player daypack dimensions (`0.22 × 0.30 × 0.10 m`, Fix #3).
pub const EXPLORER_DAYPACK_DIMS: [f32; 3] = [0.22, 0.30, 0.10];
/// Snug `Spine1`-local Z tuck for the slim chamfered daypack (`z = -0.135 m`).
pub const EXPLORER_DAYPACK_Z_OFFSET: f32 = -0.135;

/// Returns `true` when the player is outdoors (sheds winter coat & daypack inside BOTH legacy
/// `BuildingPlan`s and `v400` `NonGridBuilding` interiors via `world.is_indoors()`!).
#[inline]
pub fn player_is_outdoors(world: &sandbox_world::Sandbox) -> bool {
    !world.is_indoors()
}

/// Whether the explorer's canvas daypack should be worn on `Spine1` given indoor/outdoor state
/// and current `ClothingState` (never worn indoors, in `Sleepwear`, or in `Formal` attire).
#[inline]
pub const fn should_wear_explorer_daypack(outdoors: bool, state: ClothingState) -> bool {
    outdoors && !matches!(state, ClothingState::Sleepwear | ClothingState::Formal)
}

/// Build a slim chamfered/beveled-edge rucksack mesh (`width × height × depth`) with smooth
/// outward normals, box-projected `UV_0`, and MikkTSpace tangents for crisp textured PBR shading
/// (eliminating the boxy `0.27 × 0.34 × 0.14` cuboid silhouette over the winter coat).
pub fn build_chamfered_daypack_mesh(width: f32, height: f32, depth: f32, bevel: f32) -> Mesh {
    let hw = (width * 0.5).max(0.02);
    let hh = (height * 0.5).max(0.02);
    let hd = (depth * 0.5).max(0.015);
    let b = bevel.clamp(0.004, hw.min(hh).min(hd) * 0.65);

    // 8-point chamfered-rectangle cross section around XZ (`±hw`, `±hd`) with corner bevel `b`.
    let ring_xz = |sx: f32, sz: f32| -> [[f32; 2]; 8] {
        let rx = hw * sx;
        let rz = hd * sz;
        let bx = (b * sx).min(rx * 0.48);
        let bz = (b * sz).min(rz * 0.48);
        [
            [rx - bx, rz],
            [rx, rz - bz],
            [rx, -(rz - bz)],
            [rx - bx, -rz],
            [-(rx - bx), -rz],
            [-rx, -(rz - bz)],
            [-rx, rz - bz],
            [-(rx - bx), rz],
        ]
    };

    // Stacked vertical profile: beveled base -> full lower pack -> tapered upper pack -> beveled crown.
    let rows: [(f32, f32, f32); 5] = [
        (-hh, 0.84, 0.78),
        (-hh + b, 1.00, 1.00),
        (hh * 0.18, 0.98, 0.96),
        (hh - b, 0.90, 0.86),
        (hh, 0.74, 0.66),
    ];

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    let push_tri = |positions: &mut Vec<[f32; 3]>,
                    normals: &mut Vec<[f32; 3]>,
                    uvs: &mut Vec<[f32; 2]>,
                    indices: &mut Vec<u32>,
                    a: Vec3,
                    b_pt: Vec3,
                    c: Vec3| {
        let n = (b_pt - a).cross(c - a).normalize_or(Vec3::Y);
        let base = positions.len() as u32;
        for v in [a, b_pt, c] {
            positions.push(v.to_array());
            normals.push(n.to_array());
            let (u_coord, v_coord) = if n.y.abs() > n.x.abs().max(n.z.abs()) {
                (v.x / width + 0.5, v.z / depth + 0.5)
            } else if n.x.abs() > n.z.abs() {
                (v.z / depth + 0.5, v.y / height + 0.5)
            } else {
                (v.x / width + 0.5, v.y / height + 0.5)
            };
            uvs.push([u_coord * 2.0, v_coord * 2.0]);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2]);
    };

    let rings: Vec<[Vec3; 8]> = rows
        .iter()
        .map(|&(y, sx, sz)| {
            let pts = ring_xz(sx, sz);
            std::array::from_fn(|i| Vec3::new(pts[i][0], y, pts[i][1]))
        })
        .collect();

    // Side quads (chamfered corners + smooth vertical taper, strictly outward CCW winding).
    for r in 0..(rings.len() - 1) {
        let lo = rings[r];
        let hi = rings[r + 1];
        for i in 0..8 {
            let j = (i + 1) % 8;
            push_tri(
                &mut positions,
                &mut normals,
                &mut uvs,
                &mut indices,
                lo[i],
                lo[j],
                hi[j],
            );
            push_tri(
                &mut positions,
                &mut normals,
                &mut uvs,
                &mut indices,
                lo[i],
                hi[j],
                hi[i],
            );
        }
    }
    // Bottom (-Y) & top (+Y) caps (strictly outward CCW winding).
    let bot = rings[0];
    let bot_c = Vec3::new(0.0, rows[0].0, 0.0);
    let top = rings[rings.len() - 1];
    let top_c = Vec3::new(0.0, rows[rows.len() - 1].0, 0.0);
    for i in 0..8 {
        let j = (i + 1) % 8;
        push_tri(
            &mut positions,
            &mut normals,
            &mut uvs,
            &mut indices,
            bot_c,
            bot[j],
            bot[i],
        );
        push_tri(
            &mut positions,
            &mut normals,
            &mut uvs,
            &mut indices,
            top_c,
            top[i],
            top[j],
        );
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    let _ = ensure_character_tangents(&mut mesh);
    mesh
}

/// Live 72-joint anatomical pose snapshot computed each frame in `explorer_figure::animate`
/// and applied directly onto the unified CC0 v3 `LOD0` player actor in `explorer_skin::sync`.
#[derive(Component, Clone, Copy, Debug)]
pub struct PlayerCc0Pose {
    /// Character root world facing yaw (radians, `+Z` forward, `+X` left).
    pub root_yaw: f32,
    /// Root world-space offset for full-body IK poses (`StretcherPush`, `PlantPose`, `ShelfReach`, `Throwing`).
    pub root_offset: Vec3,
    /// Local `Hips` delta translation from rest (`CC0_HIPS_REST_Y = 0.9067 m`).
    pub hips_delta_pos: Vec3,
    /// Local `Hips` delta rotation (pelvic counter-yaw during walk, supine `-FRAC_PI_2` pitch during sleep).
    pub hips_delta_rot: Quat,
    /// Torso pitch (radians, `+` leans forward), distributed equally across `Spine`, `Spine1`, `Spine2`, `Chest`.
    pub torso_pitch: f32,
    /// Torso yaw (radians), distributed across `Spine1`, `Spine2`, `Chest`.
    pub torso_yaw: f32,
    /// Torso lateral roll/bank (radians), distributed across `Spine`, `Spine1`, `Spine2`, `Chest`.
    pub torso_roll: f32,
    /// Breathing pitch oscillation applied to `Spine2`/`Chest`.
    pub chest_breath: f32,
    /// Head gaze & motion angles (radians), split 35% `Neck` / 65% `Head`.
    pub head_yaw: f32,
    pub head_pitch: f32,
    pub head_roll: f32,
    /// `[left, right]` legs: `[thigh_pitch_fwd, knee_flex_back, ankle_dorsiflex, mtp_toe_pushoff, hip_splay]`.
    pub legs: [[f32; 5]; 2],
    /// `[left, right]` desired world-space ankle dorsiflexion (`+` toes UP, `0` flat, `-` heel lift)
    /// used with M5 shin-tilt subtraction so toes never plunge `-58°`.
    pub world_ankle_dorsi: [f32; 2],
    /// `[left, right]` target upper-arm directions in CC0 torso space (`+X = left`, `+Y = up`, `+Z = fwd`).
    pub upper_arm_dir: [Vec3; 2],
    /// `[left, right]` target forearm directions in CC0 torso space (`+X = left`, `+Y = up`, `+Z = fwd`).
    pub forearm_dir: [Vec3; 2],
    /// `[left, right]` Codman clavicle elevation (radians, `>= 0` lifts shoulder on overhead reach/shrug).
    pub clavicle_lift: [f32; 2],
    /// `[left, right]` wrist flexion & pronation/supination roll (radians).
    pub wrist_flex: [f32; 2],
    pub wrist_roll: [f32; 2],
    /// `[left, right]` finger curl (`~0.32` bare relaxed, `0.56..0.88` gripping props — zero starfish hands!).
    pub finger_curl: [f32; 2],
    /// `[left, right]` bind-pose finger splay cancellation (`1.0` closes splay).
    pub finger_splay: [f32; 2],
    /// `[left, right]` thumb curl multiplier (`0.45` bare relaxed, `0.64..0.68` gripping prop).
    pub thumb_grip: [f32; 2],
    /// Live horizontal speed (`m/s`) mirrored onto `SimCastActor::move_speed_mps`.
    pub move_speed_mps: f32,
    /// Turn angular velocity (`rad/s`) mirrored onto `SimCastActor::yaw_vel_rad_s`.
    pub yaw_vel_rad_s: f32,
    /// Pouring tilt fraction `[0.0, 1.0]` for `RoutinePropKind::MokaPot`.
    pub moka_pour_01: f32,
    /// True during seated poses (chair, vehicle, toilet).
    pub is_seated: bool,
    /// True while steering a car, RV, or bicycle.
    pub is_driving: bool,
    /// True during supine sleep poses.
    pub is_supine: bool,
    /// True during active work shifts.
    pub is_working: bool,
    /// Coarse `ActorPosture` hint synchronized onto `SimCastActor` for eye height / gaze / FACS.
    pub sim_posture: ActorPosture,
}

impl Default for PlayerCc0Pose {
    fn default() -> Self {
        Self {
            root_yaw: 0.0,
            root_offset: Vec3::ZERO,
            hips_delta_pos: Vec3::ZERO,
            hips_delta_rot: Quat::IDENTITY,
            torso_pitch: 0.0,
            torso_yaw: 0.0,
            torso_roll: 0.0,
            chest_breath: 0.0,
            head_yaw: 0.0,
            head_pitch: 0.0,
            head_roll: 0.0,
            legs: [[0.0; 5]; 2],
            world_ankle_dorsi: [0.0; 2],
            upper_arm_dir: [
                Vec3::new(0.10, -0.992, 0.045).normalize(),
                Vec3::new(-0.10, -0.992, 0.045).normalize(),
            ],
            forearm_dir: [
                Vec3::new(0.07, -0.955, 0.285).normalize(),
                Vec3::new(-0.07, -0.945, 0.315).normalize(),
            ],
            clavicle_lift: [0.016; 2],
            wrist_flex: [0.04; 2],
            wrist_roll: [0.16, -0.16],
            finger_curl: [0.32, 0.32],
            finger_splay: [1.0, 1.0],
            thumb_grip: [0.45, 0.45],
            move_speed_mps: 0.0,
            yaw_vel_rad_s: 0.0,
            moka_pour_01: 0.0,
            is_seated: false,
            is_driving: false,
            is_supine: false,
            is_working: false,
            sim_posture: ActorPosture::IdleRelaxed,
        }
    }
}

/// Canonical `L_Forearm` / `R_Forearm` local rest carry-angle quaternion in `cc0_human_v3_sculpt_lod0.glb`.
const CC0_FOREARM_REST_LOCAL: Quat = Quat::from_xyzw(0.0372, 0.0, 0.0, 0.9993);

/// Analytical singularity-free twist-minimized solver converting target CC0 torso-space upper-arm
/// direction `u_cc0` and forearm direction `f_cc0` (`+X = left`, `+Y = up`, `+Z = forward`) into
/// exact `(delta_upper, delta_fore)` local bone delta quaternions for `CC0Human72` `L/R_UpperArm`
/// & `L/R_Forearm` (starting from their `45°` A-pose rest frames and compensating `clavicle_lift`,
/// with smoothstep roll transition across `0.04..0.18 rad` to eliminate twist snap!).
pub fn solve_cc0_arm_deltas(
    is_right: bool,
    clavicle_lift: f32,
    u_cc0: Vec3,
    f_cc0: Vec3,
) -> (Quat, Quat) {
    let (upper, fore, _) = aim_arm(is_right, clavicle_lift, u_cc0, f_cc0);
    (upper, fore)
}

/// Local deltas and the resulting forearm frame in torso coordinates.
/// Use the same frame when placing a fingertip on a physical control.
pub(super) fn aim_arm(
    is_right: bool,
    clavicle_lift: f32,
    u_cc0: Vec3,
    f_cc0: Vec3,
) -> (Quat, Quat, Quat) {
    let sgn = if is_right { 1.0_f32 } else { -1.0_f32 };
    let u = u_cc0.normalize_or(Vec3::NEG_Y);
    let f = f_cc0.normalize_or(u);

    // Rest world orientation of L_UpperArm (`PI + FRAC_PI_4`) / R_UpperArm (`PI - FRAC_PI_4`),
    // rotated by the active Codman clavicle lift (`-sgn * clavicle_lift` around +Z).
    let u_rest_w = (Quat::from_rotation_z(-sgn * clavicle_lift)
        * Quat::from_rotation_z(std::f32::consts::PI - sgn * std::f32::consts::FRAC_PI_4))
    .normalize();
    // Canonical straight-down hanging frame: X = (-1,0,0), Y = (0,-1,0), Z = (0,0,+1).
    let q_hang = Quat::from_rotation_z(std::f32::consts::PI);
    let q_swing = (Quat::from_rotation_arc(Vec3::NEG_Y, u) * q_hang).normalize();

    let elbow_flex = u.dot(f).clamp(-1.0, 1.0).acos();
    let roll_u = ((elbow_flex - 0.04) / 0.14).clamp(0.0, 1.0);
    let roll_w = roll_u * roll_u * (3.0 - 2.0 * roll_u);
    let q_upper_w = if roll_w > 1e-4 {
        let des_z = (f - u * f.dot(u)).normalize_or(Vec3::Z);
        let cur_z = (q_swing * Vec3::Z).normalize_or(Vec3::Z);
        let cos_r = cur_z.dot(des_z).clamp(-1.0, 1.0);
        let sin_r = u.dot(cur_z.cross(des_z));
        let roll = sin_r.atan2(cos_r).clamp(-1.35, 1.35) * roll_w;
        (Quat::from_axis_angle(u, roll) * q_swing).normalize()
    } else {
        q_swing
    };

    let delta_upper = (u_rest_w.inverse() * q_upper_w).normalize();
    let f_cur_w = (q_upper_w * CC0_FOREARM_REST_LOCAL).normalize();
    let f_cur_y = (f_cur_w * Vec3::Y).normalize_or(u);
    let q_fore_w = (Quat::from_rotation_arc(f_cur_y, f) * f_cur_w).normalize();
    let delta_fore = (f_cur_w.inverse() * q_fore_w).normalize();
    (delta_upper, delta_fore, q_fore_w)
}

/// Evaluate exact `(delta_pos, rot, use_char_conjugate)` for any bone in the unified CC0 v3 `72j`
/// player skeleton from a live `PlayerCc0Pose` + FACS/gesture `jaw_rad`.
///
/// When `use_char_conjugate == true`, `rot` is a pure character-space rotation (`+X=left, +Y=up,
/// +Z=fwd`) applied via `apply_char_space_bone_delta(rest.rot, rest.rest_world_rot, rot)` (M5),
/// eliminating `-25.8°` `Hips` roll coupling, ankle plunge, and thigh splay sign errors.
pub(crate) fn evaluate_player_cc0_bone_char_rot(
    role: Cc0BoneRole,
    pose: &PlayerCc0Pose,
    jaw_rad: f32,
) -> (Vec3, Quat, bool) {
    match role {
        Cc0BoneRole::Hips => (pose.hips_delta_pos, pose.hips_delta_rot, true),
        Cc0BoneRole::Spine => (
            Vec3::ZERO,
            (Quat::from_rotation_x(pose.torso_pitch * 0.25)
                * Quat::from_rotation_z(pose.torso_roll * 0.25))
            .normalize(),
            true,
        ),
        Cc0BoneRole::Spine1 => (
            Vec3::ZERO,
            (Quat::from_rotation_x(pose.torso_pitch * 0.25)
                * Quat::from_rotation_y(pose.torso_yaw * 0.34)
                * Quat::from_rotation_z(pose.torso_roll * 0.25))
            .normalize(),
            true,
        ),
        // Both `Spine2` and `Chest` map to `ChestOrSpine2`, so `0.25 * 2 + 0.25 + 0.25 = 1.0`.
        Cc0BoneRole::ChestOrSpine2 => (
            Vec3::ZERO,
            (Quat::from_rotation_x(pose.torso_pitch * 0.25 + pose.chest_breath * 0.5)
                * Quat::from_rotation_y(pose.torso_yaw * 0.33)
                * Quat::from_rotation_z(pose.torso_roll * 0.25))
            .normalize(),
            true,
        ),
        Cc0BoneRole::LClavicle => (
            Vec3::ZERO,
            Quat::from_rotation_z(pose.clavicle_lift[0]),
            true,
        ),
        Cc0BoneRole::RClavicle => (
            Vec3::ZERO,
            Quat::from_rotation_z(-pose.clavicle_lift[1]),
            true,
        ),
        Cc0BoneRole::Neck => (
            Vec3::ZERO,
            (Quat::from_rotation_y(pose.head_yaw * 0.35)
                * Quat::from_rotation_z(pose.head_roll * 0.35)
                * Quat::from_rotation_x(pose.head_pitch * 0.35))
            .normalize(),
            true,
        ),
        Cc0BoneRole::Head => (
            Vec3::ZERO,
            (Quat::from_rotation_y(pose.head_yaw * 0.65)
                * Quat::from_rotation_z(pose.head_roll * 0.65)
                * Quat::from_rotation_x(pose.head_pitch * 0.65))
            .normalize(),
            true,
        ),
        Cc0BoneRole::Eye => (Vec3::ZERO, Quat::IDENTITY, true),
        Cc0BoneRole::Jaw => (
            Vec3::ZERO,
            Quat::from_rotation_x(jaw_rad.clamp(0.0, 0.36)),
            true,
        ),
        // M5 character-space legs (`+thigh_fwd` -> `-X`, outward `+splay`: L = `+Z`, R = `-Z`).
        Cc0BoneRole::LThigh => (
            Vec3::ZERO,
            (Quat::from_rotation_x(-pose.legs[0][0]) * Quat::from_rotation_z(pose.legs[0][4]))
                .normalize(),
            true,
        ),
        Cc0BoneRole::RThigh => (
            Vec3::ZERO,
            (Quat::from_rotation_x(-pose.legs[1][0]) * Quat::from_rotation_z(-pose.legs[1][4]))
                .normalize(),
            true,
        ),
        Cc0BoneRole::LShin => (Vec3::ZERO, Quat::from_rotation_x(pose.legs[0][1]), true),
        Cc0BoneRole::RShin => (Vec3::ZERO, Quat::from_rotation_x(pose.legs[1][1]), true),
        // M5 exact shin-tilt subtraction so toes never plunge `-12°` idle or `-58°` push-off!
        Cc0BoneRole::LFoot => (
            Vec3::ZERO,
            Quat::from_rotation_x(compute_foot_char_pitch_delta(
                pose.legs[0][0],
                pose.legs[0][1],
                pose.world_ankle_dorsi[0],
            )),
            true,
        ),
        Cc0BoneRole::RFoot => (
            Vec3::ZERO,
            Quat::from_rotation_x(compute_foot_char_pitch_delta(
                pose.legs[1][0],
                pose.legs[1][1],
                pose.world_ankle_dorsi[1],
            )),
            true,
        ),
        Cc0BoneRole::LToe => (Vec3::ZERO, Quat::from_rotation_x(-pose.legs[0][3]), true),
        Cc0BoneRole::RToe => (Vec3::ZERO, Quat::from_rotation_x(-pose.legs[1][3]), true),
        Cc0BoneRole::LUpperArm => {
            let (du, _) = solve_cc0_arm_deltas(
                false,
                pose.clavicle_lift[0],
                pose.upper_arm_dir[0],
                pose.forearm_dir[0],
            );
            (Vec3::ZERO, du, false)
        }
        Cc0BoneRole::RUpperArm => {
            let (du, _) = solve_cc0_arm_deltas(
                true,
                pose.clavicle_lift[1],
                pose.upper_arm_dir[1],
                pose.forearm_dir[1],
            );
            (Vec3::ZERO, du, false)
        }
        Cc0BoneRole::LForearm => {
            let (_, df) = solve_cc0_arm_deltas(
                false,
                pose.clavicle_lift[0],
                pose.upper_arm_dir[0],
                pose.forearm_dir[0],
            );
            (Vec3::ZERO, df, false)
        }
        Cc0BoneRole::RForearm => {
            let (_, df) = solve_cc0_arm_deltas(
                true,
                pose.clavicle_lift[1],
                pose.upper_arm_dir[1],
                pose.forearm_dir[1],
            );
            (Vec3::ZERO, df, false)
        }
        Cc0BoneRole::LHand => (
            Vec3::ZERO,
            (Quat::from_rotation_z(-pose.wrist_flex[0])
                * Quat::from_rotation_y(pose.wrist_roll[0]))
            .normalize(),
            false,
        ),
        Cc0BoneRole::RHand => (
            Vec3::ZERO,
            (Quat::from_rotation_z(pose.wrist_flex[1]) * Quat::from_rotation_y(pose.wrist_roll[1]))
                .normalize(),
            false,
        ),
        Cc0BoneRole::LFinger { digit, phalanx } | Cc0BoneRole::RFinger { digit, phalanx } => {
            let is_right = matches!(role, Cc0BoneRole::RFinger { .. });
            let side_idx = usize::from(is_right);
            let sgn = if is_right { 1.0_f32 } else { -1.0_f32 };
            let base_curl = pose.finger_curl[side_idx].clamp(0.24, 1.0);
            let splay_cancel = pose.finger_splay[side_idx];
            let thumb_mult = pose.thumb_grip[side_idx];
            let digit_mult = match digit {
                0 => thumb_mult,
                1 => 0.78,
                2 => 0.96,
                3 => 1.12,
                _ => 1.28,
            };
            let phalanx_mult = match phalanx {
                1 => 0.92,
                2 => 1.10,
                _ => 0.72,
            };
            let curl = (base_curl * digit_mult * phalanx_mult).clamp(0.06, 1.12);
            let adduct_x = if phalanx == 1 {
                match digit {
                    0 => -0.14 * splay_cancel - (thumb_mult - 0.45).max(0.0) * 0.55,
                    1 => -0.16 * splay_cancel,
                    2 => 0.0,
                    3 => 0.09 * splay_cancel,
                    _ => 0.18 * splay_cancel,
                }
            } else {
                0.0
            };
            (
                Vec3::ZERO,
                (Quat::from_rotation_x(adduct_x) * Quat::from_rotation_z(sgn * curl)).normalize(),
                false,
            )
        }
    }
}

/// Evaluate exact `(delta_pos, delta_rot)` for any bone in the unified CC0 v3 `72j` player skeleton
/// from a live `PlayerCc0Pose`.
#[allow(dead_code)]
pub(crate) fn evaluate_player_cc0_bone_delta(
    role: Cc0BoneRole,
    pose: &PlayerCc0Pose,
) -> (Vec3, Quat) {
    let (dp, rot, _) = evaluate_player_cc0_bone_char_rot(role, pose, 0.0);
    (dp, rot)
}

/// Marker & cached wardrobe/socket state on the ONE unified CC0 v3 `LOD0` (`72j`) player entity.
#[derive(Component, Debug)]
pub struct ExplorerCc0Player {
    pub agent_id: AgentId,
    pub world_seed: u64,
    pub clothing_state: ClothingState,
    pub outdoors: bool,
    pub precip: PrecipitationState,
    pub l_hand_ent: Option<Entity>,
    pub r_hand_ent: Option<Entity>,
    pub head_ent: Option<Entity>,
    pub spine1_ent: Option<Entity>,
    pub daypack_spawned: bool,
}

impl ExplorerCc0Player {
    #[inline]
    pub fn sockets_ready(&self) -> bool {
        self.l_hand_ent.is_some()
            && self.r_hand_ent.is_some()
            && self.head_ent.is_some()
            && self.spine1_ent.is_some()
    }
}

/// Captured rest-pose transform (local + character-space world rotation for M5 conjugate deltas)
/// for each joint in the unified CC0 v3 `LOD0` player skeleton.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct PlayerCc0BoneRest {
    pub actor_ent: Entity,
    pub role: Cc0BoneRole,
    pub rot: Quat,
    pub rest_world_rot: Quat,
    pub pos: Vec3,
}

/// Smoothly toggled (`0.22 s` smoothstep) canvas daypack mounted onto CC0 `Spine1` outdoors.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct ExplorerDaypack {
    ease: RoutinePropEase,
}

#[derive(SystemParam)]
pub(crate) struct PlayerSkinEnv<'w> {
    dx12_compat: Option<Res<'w, crate::assembly_view::quality::Dx12ForwardCompat>>,
    visuals: Option<Res<'w, LaunchVisuals>>,
    registry: Option<Res<'w, CharacterAssetRegistry>>,
    civic_circle: Option<Res<'w, CivicGroupCircleLaunch>>,
    seated_dining: Option<Res<'w, SeatedDiningShowcaseLaunch>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
}

#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub(crate) struct PlayerSkinQueries<'w, 's> {
    parents: Query<'w, 's, &'static ChildOf>,
    children_q: Query<'w, 's, &'static Children>,
    wardrobe_nodes: Query<'w, 's, (Option<&'static Name>, Has<WardrobeAttachedGarment>)>,
    cameras: Query<
        'w,
        's,
        &'static Transform,
        (
            With<Camera3d>,
            Without<ExplorerView>,
            Without<ExplorerCc0Player>,
            Without<Joint>,
            Without<RoutineProp>,
            Without<PlayerCc0BoneRest>,
            Without<ExplorerDaypack>,
        ),
    >,
    explorers: Query<
        'w,
        's,
        (&'static Transform, Option<&'static PlayerCc0Pose>),
        (
            With<ExplorerView>,
            Without<ExplorerCc0Player>,
            Without<Joint>,
            Without<RoutineProp>,
            Without<PlayerCc0BoneRest>,
            Without<ExplorerDaypack>,
            Without<Camera3d>,
        ),
    >,
    players: Query<
        'w,
        's,
        (
            Entity,
            &'static mut ExplorerCc0Player,
            &'static mut SimCastActor,
            &'static mut Transform,
            &'static mut Visibility,
            Option<&'static mut ActorSimLink>,
            Option<&'static mut Cc0UnifiedActorRig>,
            Option<&'static mut ActorPostureInertializer>,
            Option<&'static SkuGestureOverlay>,
        ),
        (
            Without<ExplorerView>,
            Without<Joint>,
            Without<RoutineProp>,
            Without<PlayerCc0BoneRest>,
            Without<ExplorerDaypack>,
            Without<Camera3d>,
        ),
    >,
    rigid: Query<
        'w,
        's,
        (&'static Joint, &'static mut Visibility),
        (
            Without<ExplorerCc0Player>,
            Without<RoutineProp>,
            Without<PlayerCc0BoneRest>,
            Without<ExplorerDaypack>,
        ),
    >,
    props: Query<
        'w,
        's,
        (
            Entity,
            &'static RoutineProp,
            &'static mut RoutinePropEase,
            Option<&'static PropAnchor>,
            Option<&'static Cc0RoutinePropSocket>,
            Has<Cc0PropResocketed>,
            &'static mut Transform,
            &'static mut Visibility,
        ),
        (
            Without<Joint>,
            Without<ExplorerCc0Player>,
            Without<PlayerCc0BoneRest>,
            Without<ExplorerDaypack>,
            Without<ExplorerView>,
            Without<Camera3d>,
        ),
    >,
    daypacks: Query<
        'w,
        's,
        (
            &'static mut ExplorerDaypack,
            &'static mut Transform,
            &'static mut Visibility,
        ),
        (
            Without<Joint>,
            Without<ExplorerCc0Player>,
            Without<RoutineProp>,
            Without<PlayerCc0BoneRest>,
            Without<ExplorerView>,
            Without<Camera3d>,
        ),
    >,
    unbound_bones: Query<
        'w,
        's,
        (Entity, &'static Name, &'static Transform),
        (
            Without<PlayerCc0BoneRest>,
            Without<ExplorerCc0Player>,
            Without<ExplorerView>,
            Without<Joint>,
            Without<RoutineProp>,
            Without<ExplorerDaypack>,
            Without<Camera3d>,
            Or<(Added<Name>, Added<ChildOf>)>,
        ),
    >,
    cc0_bones: Query<
        'w,
        's,
        (Entity, &'static PlayerCc0BoneRest, &'static mut Transform),
        (
            Without<ExplorerCc0Player>,
            Without<ExplorerView>,
            Without<Joint>,
            Without<RoutineProp>,
            Without<ExplorerDaypack>,
            Without<Camera3d>,
        ),
    >,
}

fn spawn_explorer_daypack(
    commands: &mut Commands,
    spine1_ent: Entity,
    registry: &CharacterAssetRegistry,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let canvas_mat = materials.add(StandardMaterial {
        base_color: enforce_garment_albedo_floor(Color::srgb(0.36, 0.44, 0.35)),
        base_color_texture: Some(registry.fabric_tex.diffuse.clone()),
        normal_map_texture: Some(registry.fabric_tex.normal.clone()),
        metallic_roughness_texture: Some(registry.fabric_tex.arm.clone()),
        occlusion_texture: Some(registry.fabric_tex.arm.clone()),
        perceptual_roughness: 0.88,
        reflectance: 0.24,
        ..default()
    });
    let flap_mat = materials.add(StandardMaterial {
        base_color: enforce_garment_albedo_floor(Color::srgb(0.50, 0.54, 0.41)),
        base_color_texture: Some(registry.fabric_tex.diffuse.clone()),
        normal_map_texture: Some(registry.fabric_tex.normal.clone()),
        metallic_roughness_texture: Some(registry.fabric_tex.arm.clone()),
        occlusion_texture: Some(registry.fabric_tex.arm.clone()),
        perceptual_roughness: 0.86,
        reflectance: 0.24,
        ..default()
    });
    let strap_mat = materials.add(StandardMaterial {
        base_color: enforce_garment_albedo_floor(Color::srgb(0.62, 0.52, 0.36)),
        base_color_texture: Some(registry.footwear_tex.diffuse.clone()),
        normal_map_texture: Some(registry.footwear_tex.normal.clone()),
        metallic_roughness_texture: Some(registry.footwear_tex.arm.clone()),
        occlusion_texture: Some(registry.footwear_tex.arm.clone()),
        perceptual_roughness: 0.64,
        reflectance: 0.32,
        ..default()
    });
    let body_m = meshes.add(build_chamfered_daypack_mesh(
        EXPLORER_DAYPACK_DIMS[0],
        EXPLORER_DAYPACK_DIMS[1],
        EXPLORER_DAYPACK_DIMS[2],
        0.024,
    ));
    let flap_m = meshes.add(build_chamfered_daypack_mesh(0.224, 0.088, 0.072, 0.016));
    let roll_m = meshes.add(Cylinder::new(0.020, 0.19));
    let strap_m = meshes.add(Cuboid::new(0.030, 0.25, 0.018));

    commands
        .spawn((
            Name::new("ExplorerDaypack_Spine1"),
            ExplorerDaypack::default(),
            Transform::from_xyz(0.0, 0.055, EXPLORER_DAYPACK_Z_OFFSET)
                .with_scale(Vec3::splat(ROUTINE_PROP_MIN_SCALE)),
            Visibility::Hidden,
            ChildOf(spine1_ent),
        ))
        .with_children(|p| {
            p.spawn((
                Mesh3d(body_m),
                MeshMaterial3d(canvas_mat),
                Transform::IDENTITY,
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(flap_m),
                MeshMaterial3d(flap_mat),
                Transform::from_xyz(0.0, 0.112, -0.028),
                bevy::light::NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(roll_m),
                MeshMaterial3d(strap_mat.clone()),
                Transform::from_xyz(0.118, 0.015, -0.008),
                bevy::light::NotShadowCaster,
            ));
            for sx in [-0.084_f32, 0.084] {
                p.spawn((
                    Mesh3d(strap_m.clone()),
                    MeshMaterial3d(strap_mat.clone()),
                    Transform::from_xyz(sx, 0.035, 0.054),
                    bevy::light::NotShadowCaster,
                ));
            }
        });
}

fn find_player_ancestor(mut cur: Entity, player_ent: Entity, parents: &Query<&ChildOf>) -> bool {
    for _ in 0..20 {
        if cur == player_ent {
            return true;
        }
        let Ok(co) = parents.get(cur) else {
            return false;
        };
        cur = co.parent();
    }
    false
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn sync(
    mut commands: Commands,
    time: Res<Time>,
    expedition: Res<Expedition>,
    mut env: PlayerSkinEnv,
    mut q: PlayerSkinQueries,
    mut last_breakfast: Local<Option<BreakfastVariant>>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.1);
    let active_protagonist = expedition.world.active_protagonist_id();
    let clothing = expedition
        .world
        .agent_routine(active_protagonist)
        .map_or(ClothingState::Everyday, |r| r.clothing);
    if let Some(sandbox_world::routines::atomic::AtomicKind::PrepareBreakfastVariant(v)) =
        expedition
            .world
            .agent_routine(active_protagonist)
            .and_then(|r| r.active_atomic.as_ref().map(|a| a.kind))
    {
        *last_breakfast = Some(v);
    }
    let outdoors = player_is_outdoors(&expedition.world);
    let precip = expedition.world.weather().precipitation_state;
    let active_props = active_routine_props_with_variant(&expedition.world, *last_breakfast);
    let moving = !expedition.path.is_empty()
        || expedition.stair_motion.is_some()
        || expedition.door_transfer.is_some();
    let hide_indoor_exterior = expedition.force_exterior && expedition.world.is_indoors();
    let fxc_skinned_blocked = env.dx12_compat.as_deref().is_some_and(|c| c.0)
        && crate::adapter::active_dx12_compiler_is_fxc();
    let is_industry = env.visuals.as_deref().is_some_and(|v| v.is_industry);
    let industry_vehicle_shown = env
        .visuals
        .as_deref()
        .is_some_and(|v| v.is_industry && v.industry_vehicle_facing.is_some());
    let version = expedition.world.generation_version();
    let cc0_wanted = (expedition.world.atlas().is_none()
        || version >= SKINNED_EXPLORER_REGION_GENERATOR_VERSION)
        && !fxc_skinned_blocked
        && !is_industry;

    let explorer_sample = q
        .explorers
        .iter()
        .next()
        .map(|(tf, pose_opt)| (tf.translation, pose_opt.copied().unwrap_or_default()));

    // Determine unified player visibility across BOTH ISO & ArchViz (same entity, zero swap!).
    let showcase_hides_player = env.civic_circle.as_deref().is_some_and(|c| c.0)
        || env.seated_dining.as_deref().is_some_and(|s| s.0)
        || (expedition.is_archviz()
            && (std::env::var_os("HIDE_ARCHVIZ_PLAYER").is_some()
                || std::env::var_os("HIDE_DINING_PLAYER").is_some()));

    let shop_controls_yaw = expedition.is_archviz()
        && (expedition.bread.beat.is_some()
            || expedition
                .shelf_reach
                .as_ref()
                .is_some_and(|r| r.presentation(&expedition.world).is_some()));

    let mut active_player_info: Option<(
        Entity,
        Quat,
        PlayerCc0Pose,
        f32,
        Option<(
            Vec3,
            [Quat; sandbox_world::biomech_v12::POSTURE_INERTIAL_BONE_COUNT],
        )>,
        Option<Entity>,
        Option<Entity>,
        Option<Entity>,
        Option<Entity>,
        bool,
        bool,
    )> = None;

    if let Some((explorer_pos, mut pose)) = explorer_sample {
        let world_pos = explorer_pos;
        let cam_too_close = expedition.is_archviz()
            && !shop_controls_yaw
            && q.cameras.iter().next().is_some_and(|cam_tf| {
                cam_tf
                    .translation
                    .distance_squared(world_pos + Vec3::Y * 1.45)
                    < 0.90
            });
        let player_hidden = hide_indoor_exterior
            || industry_vehicle_shown
            || showcase_hides_player
            || cam_too_close;
        let target_vis = if player_hidden {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };

        if cc0_wanted && let Some(registry) = env.registry.as_deref() {
            if let Ok((
                player_ent,
                mut p_state,
                mut actor,
                mut tf,
                mut vis,
                mut sim_link_opt,
                mut unified_rig_opt,
                mut inertial_opt,
                gesture_opt,
            )) = q.players.single_mut()
            {
                // Live wardrobe & DNA rebind when possessing an NPC (`[P]`), crossing thresholds,
                // changing clothes, weather, or F9 seed.
                let seed = expedition.world.seed();
                let seed_changed = p_state.world_seed != seed;
                let protagonist_changed = p_state.agent_id != active_protagonist;
                let outfit_changed = seed_changed
                    || protagonist_changed
                    || p_state.clothing_state != clothing
                    || p_state.outdoors != outdoors
                    || p_state.precip != precip;
                if protagonist_changed {
                    p_state.agent_id = active_protagonist;
                    if let Some(ref mut link) = sim_link_opt {
                        link.0 = active_protagonist;
                    } else {
                        commands
                            .entity(player_ent)
                            .insert(ActorSimLink(active_protagonist));
                    }
                    if let Some(ref mut rig) = unified_rig_opt {
                        rig.agent_id = active_protagonist;
                        rig.is_protagonist = true;
                    }
                    if let Some(ref mut inert) = inertial_opt {
                        inert.reset(0);
                    }
                }
                if outfit_changed {
                    let dna = controlled_identity(
                        expedition.world.agent_store(),
                        active_protagonist,
                        seed,
                    );
                    let spec = player_wardrobe_spec_for_clothing(dna, clothing, outdoors, precip);
                    rebind_canonical_cc0_wardrobe(
                        &mut commands,
                        player_ent,
                        &mut actor,
                        dna,
                        Some(spec),
                        &q.children_q,
                        &q.wardrobe_nodes,
                    );
                    p_state.world_seed = seed;
                    p_state.clothing_state = clothing;
                    p_state.outdoors = outdoors;
                    p_state.precip = precip;
                }

                // Sync root transform, kinematics & visibility identically across ISO and ArchViz.
                actor.prev_speed_mps = actor.move_speed_mps;
                actor.move_speed_mps = pose.move_speed_mps;
                actor.yaw_vel_rad_s = pose.yaw_vel_rad_s;
                actor.desired_posture = pose.sim_posture;
                actor.working = pose.is_working;
                actor.height_scale = CC0_PLAYER_HEIGHT_SCALE;
                tf.translation = world_pos + pose.root_offset;
                tf.scale = Vec3::splat(CC0_PLAYER_HEIGHT_SCALE);
                if !shop_controls_yaw {
                    actor.smoothed_yaw_rad = pose.root_yaw;
                    tf.rotation = Quat::from_rotation_y(pose.root_yaw);
                }
                actor.prev_pos = tf.translation;
                vis.set_if_neq(target_vis);

                // Overlay active per-SKU gesture (`SipTilt`, `HoldUmbrella`, `ApplyMedicine`,
                // `InstallBulb`, `HoldBouquet`, `PageFlip`, etc.) onto protagonist arms/head/jaw!
                let mut jaw_rad = (actor.micro_acting.facs_24[12] * 0.26).clamp(0.0, 0.32);
                // A live fixture owns the hands until the claim is released.
                let world = &expedition.world;
                let fitted = crate::assembly_view::station_pose(world).is_some()
                    || expedition
                        .shelf_reach
                        .as_ref()
                        .is_some_and(|r| r.contact(world).is_some())
                    || crate::assembly_view::bed_motion(world, world.active_protagonist_id())
                        .is_some()
                    || crate::assembly_view::eating_for(world, world.active_protagonist_id())
                        .is_some();
                let gesture_opt = gesture_opt.filter(|_| !fitted);
                let gesture_kind = gesture_opt
                    .filter(|g| g.active)
                    .map_or(crate::unified_motion::SkuGestureKind::None, |g| g.kind);
                if let Some(g) = gesture_opt.filter(|g| g.active) {
                    let gd = evaluate_sku_gesture_overlay(g);
                    if gd.weight > 0.005 {
                        let w = gd.weight;
                        pose.head_pitch += gd.head_pitch_add;
                        jaw_rad = (jaw_rad + gd.jaw_add).clamp(0.0, 0.36);
                        if let Some(wr) = gd.wrist_roll_l {
                            pose.wrist_roll[0] += (wr - pose.wrist_roll[0]) * w;
                        }
                        if let Some(wr) = gd.wrist_roll_r {
                            pose.wrist_roll[1] += (wr - pose.wrist_roll[1]) * w;
                        }
                        if let Some(fc) = gd.finger_curl_l {
                            pose.finger_curl[0] = pose.finger_curl[0].max(fc * w);
                        }
                        if let Some(fc) = gd.finger_curl_r {
                            pose.finger_curl[1] = pose.finger_curl[1].max(fc * w);
                        }
                        for (side_idx, (add_opt, pit_opt, elb_opt)) in [
                            (gd.arm_adduct_l, gd.arm_pitch_l, gd.elbow_flex_l),
                            (gd.arm_adduct_r, gd.arm_pitch_r, gd.elbow_flex_r),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            if let (Some(add), Some(pit), Some(elb)) = (add_opt, pit_opt, elb_opt) {
                                let out_s = if side_idx == 0 { 1.0_f32 } else { -1.0_f32 };
                                let lat = (std::f32::consts::FRAC_PI_4 - add).clamp(-0.35, 1.35);
                                let u_tgt = Vec3::new(
                                    out_s * lat.sin() * pit.cos().max(0.2),
                                    -lat.cos() * pit.cos(),
                                    pit.sin(),
                                )
                                .normalize_or(Vec3::NEG_Y);
                                let fp = pit + elb;
                                let f_tgt = Vec3::new(
                                    out_s * (lat * 0.55).sin(),
                                    -fp.cos() * lat.cos().max(0.15),
                                    fp.sin(),
                                )
                                .normalize_or(u_tgt);
                                pose.upper_arm_dir[side_idx] = pose.upper_arm_dir[side_idx]
                                    .lerp(u_tgt, w)
                                    .normalize_or(u_tgt);
                                pose.forearm_dir[side_idx] = pose.forearm_dir[side_idx]
                                    .lerp(f_tgt, w)
                                    .normalize_or(f_tgt);
                            }
                        }
                    }
                }

                // Bind newly streamed 72-joint CC0 skeleton bones under the unified player actor,
                // caching exact bind-pose `rest_world_rot` for M5 character-space conjugate deltas!
                if !q.unbound_bones.is_empty() {
                    let mut rest_rot_map: std::collections::HashMap<Entity, Quat> =
                        std::collections::HashMap::with_capacity(80);
                    for (bent, rest, _) in &q.cc0_bones {
                        if rest.actor_ent == player_ent {
                            rest_rot_map.insert(bent, rest.rot);
                        }
                    }
                    let mut newly_matched: Vec<(Entity, Cc0BoneRole, Quat, Vec3)> = Vec::new();
                    for (bone_ent, name, bone_tf) in &q.unbound_bones {
                        if !find_player_ancestor(bone_ent, player_ent, &q.parents) {
                            continue;
                        }
                        rest_rot_map.insert(bone_ent, bone_tf.rotation);
                        let Some(role) = Cc0BoneRole::from_name(name.as_str()) else {
                            continue;
                        };
                        // Leave `L_Eye`/`R_Eye` under `sync_living_character_head_gaze` VOR; bind `Jaw`!
                        if matches!(role, Cc0BoneRole::Eye) {
                            continue;
                        }
                        newly_matched.push((bone_ent, role, bone_tf.rotation, bone_tf.translation));
                    }
                    for (bone_ent, role, local_rot, local_pos) in newly_matched {
                        match role {
                            Cc0BoneRole::LHand => p_state.l_hand_ent = Some(bone_ent),
                            Cc0BoneRole::RHand => p_state.r_hand_ent = Some(bone_ent),
                            Cc0BoneRole::Head => p_state.head_ent = Some(bone_ent),
                            Cc0BoneRole::Spine1 => p_state.spine1_ent = Some(bone_ent),
                            _ => {}
                        }
                        let mut chain = [Quat::IDENTITY; 20];
                        let mut len = 0usize;
                        let mut cur = bone_ent;
                        while cur != player_ent && len < chain.len() {
                            if let Some(&r) = rest_rot_map.get(&cur) {
                                chain[len] = r;
                                len += 1;
                            }
                            let Ok(co) = q.parents.get(cur) else {
                                break;
                            };
                            cur = co.parent();
                        }
                        let mut rest_world_rot = Quat::IDENTITY;
                        for r in chain[..len].iter().rev() {
                            rest_world_rot = (rest_world_rot * *r).normalize();
                        }
                        commands.entity(bone_ent).insert(PlayerCc0BoneRest {
                            actor_ent: player_ent,
                            role,
                            rot: local_rot,
                            rest_world_rot,
                            pos: local_pos,
                        });
                    }
                }

                // Spawn textured PBR canvas daypack once `Spine1` streams in.
                if !p_state.daypack_spawned
                    && let Some(spine1_ent) = p_state.spine1_ent
                {
                    spawn_explorer_daypack(
                        &mut commands,
                        spine1_ent,
                        registry,
                        &mut env.meshes,
                        &mut env.materials,
                    );
                    p_state.daypack_spawned = true;
                }

                // M6: Run zero-alloc `C^2` Bollo quintic `PostureInertializer` across all 24 core
                // bones on every protagonist posture/action switch (`0.22–0.36 s`)!
                let inertial_blended = inertial_opt.as_deref_mut().map(|inert| {
                    let core_roles: [Cc0BoneRole; 24] = [
                        Cc0BoneRole::Hips,
                        Cc0BoneRole::Spine,
                        Cc0BoneRole::Spine1,
                        Cc0BoneRole::ChestOrSpine2,
                        Cc0BoneRole::LClavicle,
                        Cc0BoneRole::RClavicle,
                        Cc0BoneRole::Neck,
                        Cc0BoneRole::Head,
                        Cc0BoneRole::LThigh,
                        Cc0BoneRole::RThigh,
                        Cc0BoneRole::LShin,
                        Cc0BoneRole::RShin,
                        Cc0BoneRole::LFoot,
                        Cc0BoneRole::RFoot,
                        Cc0BoneRole::LToe,
                        Cc0BoneRole::RToe,
                        Cc0BoneRole::LUpperArm,
                        Cc0BoneRole::RUpperArm,
                        Cc0BoneRole::LForearm,
                        Cc0BoneRole::RForearm,
                        Cc0BoneRole::LHand,
                        Cc0BoneRole::RHand,
                        Cc0BoneRole::Jaw,
                        Cc0BoneRole::Eye,
                    ];
                    let target_bones: [Quat; 24] = std::array::from_fn(|i| {
                        evaluate_player_cc0_bone_char_rot(core_roles[i], &pose, jaw_rad).1
                    });
                    let pid = posture_state_id(pose.sim_posture, gesture_kind, pose.is_driving);
                    if fitted {
                        inert.follow_contact(pid, pose.hips_delta_pos, &target_bones)
                    } else {
                        inert.evaluate_and_blend(pid, dt, pose.hips_delta_pos, &target_bones)
                    }
                });

                let sockets_ready = p_state.sockets_ready();
                active_player_info = Some((
                    player_ent,
                    tf.rotation,
                    pose,
                    jaw_rad,
                    inertial_blended,
                    p_state.l_hand_ent,
                    p_state.r_hand_ent,
                    p_state.head_ent,
                    p_state.spine1_ent,
                    sockets_ready,
                    player_hidden,
                ));
            } else {
                // Spawn the ONE unified CC0 v3 LOD0 (`72j`, `1.72 m`) player actor from `CharacterAssetRegistry`.
                let seed = expedition.world.seed();
                let dna =
                    controlled_identity(expedition.world.agent_store(), active_protagonist, seed);
                let wardrobe_spec =
                    player_wardrobe_spec_for_clothing(dna, clothing, outdoors, precip);
                let spawn_spec = Cc0ActorSpawnSpec::new(
                    "player_explorer_cc0",
                    dna,
                    Cc0BodyLod::Lod0,
                    world_pos + pose.root_offset,
                    pose.root_yaw,
                )
                .with_name("PlayerCC0_LOD0")
                .with_posture(pose.sim_posture)
                .with_held_prop(ActorHeldProp::None)
                .with_working(pose.is_working)
                .with_height_scale(CC0_PLAYER_HEIGHT_SCALE)
                .with_wardrobe_override(wardrobe_spec)
                .with_visibility(target_vis);

                let actor_ent = spawn_canonical_cc0_actor(&mut commands, registry, spawn_spec);
                commands.entity(actor_ent).insert((
                    PlayerCastActorRoot,
                    ActorSimLink(active_protagonist),
                    Cc0UnifiedActorRig {
                        agent_id: active_protagonist,
                        is_protagonist: true,
                        lod: Cc0BodyLod::Lod0,
                        height_scale: CC0_PLAYER_HEIGHT_SCALE,
                    },
                    ActorLocomotionState::new(dna.seed, CC0_PLAYER_HEIGHT_SCALE),
                    SkuGestureOverlay::default(),
                    ActorPostureInertializer::default(),
                    ExplorerCc0Player {
                        agent_id: active_protagonist,
                        world_seed: seed,
                        clothing_state: clothing,
                        outdoors,
                        precip,
                        l_hand_ent: None,
                        r_hand_ent: None,
                        head_ent: None,
                        spine1_ent: None,
                        daypack_spawned: false,
                    },
                ));
            }
        } else {
            // Hide CC0 actor cleanly if version or FXC compat disallows skinned rendering.
            for (_, _, _, _, mut vis, _, _, _, _) in &mut q.players {
                vis.set_if_neq(Visibility::Hidden);
            }
        }
    }

    // Drive all 72 CC0 skeleton bones directly from `PlayerCc0Pose` using M5 character-space
    // conjugate rest frames and M6 Bollo quintic `PostureInertializer`!
    let cc0_active = active_player_info.is_some_and(|info| info.9);
    let mut hand_world_rots: [Option<Quat>; 2] = [None, None];
    if let Some((
        player_ent,
        root_rot,
        pose,
        jaw_rad,
        inertial_blended,
        l_hand_ent,
        r_hand_ent,
        _,
        _,
        _,
        _,
    )) = active_player_info
    {
        for (_, rest, mut bone_tf) in &mut q.cc0_bones {
            if rest.actor_ent != player_ent {
                continue;
            }
            let (mut delta_pos, mut rot, use_conjugate) =
                evaluate_player_cc0_bone_char_rot(rest.role, &pose, jaw_rad);
            if let Some((blended_hips, blended_bones)) = inertial_blended {
                if rest.role == Cc0BoneRole::Hips {
                    delta_pos = blended_hips;
                }
                if let Some(slot) = posture_inertial_slot(rest.role) {
                    rot = blended_bones[slot];
                }
            }
            bone_tf.translation = rest.pos + delta_pos;
            bone_tf.rotation = if use_conjugate {
                apply_char_space_bone_delta(rest.rot, rest.rest_world_rot, rot)
            } else {
                (rest.rot * rot).normalize()
            };
        }
        // Accumulate exact current-frame world rotations of `L_Hand` and `R_Hand` along the
        // live bone chain so gravity-leveled `RoutineProp`s stay dead-level with zero frame lag.
        for (slot, start_opt) in [(0usize, l_hand_ent), (1usize, r_hand_ent)] {
            if let Some(start) = start_opt {
                let mut chain = [Quat::IDENTITY; 16];
                let mut len = 0usize;
                let mut cur = start;
                while cur != player_ent && len < chain.len() {
                    if let Ok((_, _, btf)) = q.cc0_bones.get(cur) {
                        chain[len] = btf.rotation;
                        len += 1;
                    }
                    let Ok(co) = q.parents.get(cur) else {
                        break;
                    };
                    cur = co.parent();
                }
                let mut acc = root_rot;
                for rot in chain[..len].iter().rev() {
                    acc *= *rot;
                }
                hand_world_rots[slot] = Some(acc.normalize());
            }
        }
    }

    // Hide the rigid procedural fallback whenever the canonical CC0 v3 `LOD0` player skeleton is active
    // (or when hidden by showcase/exterior rules); keep fallback visible only in headless/MinimalPlugins/FXC.
    // Leave industry vehicle/worker visibility exclusively under `follow_explorer`.
    if !is_industry {
        let show_rigid_fallback = !cc0_active && !hide_indoor_exterior && !showcase_hides_player;
        for (joint, mut vis) in &mut q.rigid {
            if matches!(joint, Joint::Body) {
                vis.set_if_neq(if show_rigid_fallback {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
        }
    }

    // Smoothly toggle outdoor canvas daypack (`0.22 s` smoothstep) on CC0 `Spine1`.
    let player_hidden_now = active_player_info.is_some_and(|info| info.10);
    let show_daypack =
        cc0_active && !player_hidden_now && should_wear_explorer_daypack(outdoors, clothing);
    for (mut pack, mut tf, mut vis) in &mut q.daypacks {
        if show_daypack {
            if !pack.ease.active {
                pack.ease.active = true;
                pack.ease.progress_01 = 0.0;
                tf.scale = Vec3::splat(ROUTINE_PROP_MIN_SCALE);
            } else {
                pack.ease.progress_01 =
                    (pack.ease.progress_01 + dt / ROUTINE_PROP_EASE_DURATION_S).clamp(0.0, 1.0);
                tf.scale = Vec3::splat(routine_prop_cubic_smoothstep_scale(pack.ease.progress_01));
            }
            vis.set_if_neq(Visibility::Visible);
        } else if pack.ease.progress_01 > 0.0 {
            pack.ease.progress_01 =
                (pack.ease.progress_01 - dt / ROUTINE_PROP_EASE_DURATION_S).max(0.0);
            if pack.ease.progress_01 > 0.0 {
                tf.scale = Vec3::splat(routine_prop_cubic_smoothstep_scale(pack.ease.progress_01));
                vis.set_if_neq(Visibility::Visible);
            } else {
                pack.ease.active = false;
                tf.scale = Vec3::splat(ROUTINE_PROP_MIN_SCALE);
                vis.set_if_neq(Visibility::Hidden);
            }
        } else {
            pack.ease.active = false;
            tf.scale = Vec3::splat(ROUTINE_PROP_MIN_SCALE);
            vis.set_if_neq(Visibility::Hidden);
        }
    }

    // Re-socket ALL 32 `RoutinePropKind`s onto CC0 `L_Hand` / `R_Hand` / `Head` / `Spine1` once ready,
    // keep gravity-leveled hand props world-upright, and ease scale smoothly over `0.22 s`.
    let body_yaw_q = active_player_info.map_or(Quat::IDENTITY, |info| info.1);
    let moka_pour = active_player_info.map_or(0.0, |info| info.2.moka_pour_01);
    let pour_tilt_cc0 = Quat::from_rotation_z(-0.58 * moka_pour);

    for (prop_ent, prop, mut ease, anchor_opt, socket_opt, resocketed, mut tf, mut vis) in
        &mut q.props
    {
        // One-time re-parent from legacy fallback joints onto canonical CC0 `L_Hand`/`R_Hand`/`Head`/`Spine1`.
        if !resocketed
            && let Some((_, _, _, _, _, l_hand_opt, r_hand_opt, head_opt, spine1_opt, true, _)) =
                active_player_info
        {
            let target_joint = anchor_opt
                .map(|a| a.cc0_joint)
                .or_else(|| socket_opt.map(|s| s.joint));
            let target_ent = match target_joint {
                Some(Cc0PropSocketJoint::LHand) => l_hand_opt,
                Some(Cc0PropSocketJoint::RHand) => r_hand_opt,
                Some(Cc0PropSocketJoint::Head) => head_opt,
                Some(Cc0PropSocketJoint::Spine1) => spine1_opt,
                None => None,
            };
            if let Some(bone_ent) = target_ent {
                if let Some(sock) = socket_opt {
                    tf.translation = sock.cc0_translation;
                    tf.rotation = sock.cc0_rotation;
                } else if let Some(anchor) = anchor_opt {
                    tf.translation = anchor.cc0_palm;
                    tf.rotation = anchor.cc0_extra;
                }
                commands
                    .entity(prop_ent)
                    .insert((ChildOf(bone_ent), Cc0PropResocketed));
            }
        }

        // Update live gravity-leveled / hand-local transforms for re-socketed CC0 hand props.
        if resocketed && let Some(anchor) = anchor_opt {
            let hand_idx = usize::from(anchor.cc0_joint == Cc0PropSocketJoint::RHand);
            if anchor.level_world_up
                && let Some(hand_world_rot) = hand_world_rots[hand_idx]
            {
                let inv_hand = hand_world_rot.inverse();
                let extra = if anchor.kind == RoutinePropKind::MokaPot {
                    anchor.cc0_extra * pour_tilt_cc0
                } else {
                    anchor.cc0_extra
                };
                tf.rotation = (inv_hand * body_yaw_q * extra).normalize();
                tf.translation =
                    anchor.cc0_palm + inv_hand * (body_yaw_q * anchor.cc0_leveled_offset);
            } else {
                tf.translation = anchor.cc0_palm;
                tf.rotation = anchor.cc0_extra;
            }
        }

        let hide_fx = hide_indoor_exterior
            || player_hidden_now
            || (moving && prop.0 == RoutinePropKind::ShowerMist);
        let should_show = !hide_fx && active_props.contains(&Some(prop.0));
        if should_show {
            if !ease.active {
                ease.active = true;
                ease.progress_01 = 0.0;
                tf.scale = Vec3::splat(ROUTINE_PROP_MIN_SCALE);
            } else {
                ease.progress_01 =
                    (ease.progress_01 + dt / ROUTINE_PROP_EASE_DURATION_S).clamp(0.0, 1.0);
                tf.scale = Vec3::splat(routine_prop_cubic_smoothstep_scale(ease.progress_01));
            }
            vis.set_if_neq(Visibility::Visible);
        } else if ease.progress_01 > 0.0 {
            ease.progress_01 = (ease.progress_01 - dt / ROUTINE_PROP_EASE_DURATION_S).max(0.0);
            if ease.progress_01 > 0.0 {
                tf.scale = Vec3::splat(routine_prop_cubic_smoothstep_scale(ease.progress_01));
                vis.set_if_neq(Visibility::Visible);
            } else {
                ease.active = false;
                tf.scale = Vec3::splat(ROUTINE_PROP_MIN_SCALE);
                vis.set_if_neq(Visibility::Hidden);
            }
        } else {
            ease.active = false;
            tf.scale = Vec3::splat(ROUTINE_PROP_MIN_SCALE);
            vis.set_if_neq(Visibility::Hidden);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::explorer_figure::walk::CC0_HIPS_REST_Y;
    use std::collections::HashSet;

    #[test]
    fn a_change_of_clothes_keeps_the_person_who_entered_the_room() {
        use sandbox_world::agents::{AgentStore, AgentWarm};
        let mut store = AgentStore::new();
        let explorer = store.spawn(default(), default()).expect("explorer");
        assert_eq!(explorer, AgentId(0));
        assert_eq!(
            controlled_identity(&store, explorer, 42),
            player_resident_dna(42)
        );
        for stable_id in [471, 19, 2293] {
            let id = store
                .spawn(
                    default(),
                    AgentWarm {
                        stable_id,
                        ..default()
                    },
                )
                .expect("resident");
            assert_eq!(store.dna_of(id), None);
            let dna = controlled_identity(&store, id, 42);
            assert_eq!(Some(dna), store.dna_or_derive(id));
            assert_eq!(controlled_identity(&store, id, 99173), dna);
            let look = |state| {
                player_wardrobe_spec_for_clothing(dna, state, false, PrecipitationState::None)
            };
            let everyday = look(ClothingState::Everyday);
            for state in ClothingState::ALL {
                let changed = look(state);
                assert_eq!(changed.hair_mesh_idx, everyday.hair_mesh_idx);
                assert_eq!(changed.hair_color, everyday.hair_color);
                assert_eq!(changed.face_pca_weights, everyday.face_pca_weights);
            }
            let custom = player_resident_dna(stable_id);
            store.set_dna(id, custom);
            assert_eq!(controlled_identity(&store, id, 42), custom);
            store.set_dna(explorer, custom);
            assert_eq!(controlled_identity(&store, explorer, 42), custom);
        }
    }

    #[test]
    fn canonical_cc0_player_height_has_zero_jump_between_iso_and_archviz() {
        let iso_h = player_height_m_for_view(false);
        let archviz_h = player_height_m_for_view(true);
        assert!(
            (iso_h - CC0_PLAYER_HEIGHT_M).abs() < 1e-6,
            "ISO player height must equal canonical CC0 1.72 m, got {iso_h}"
        );
        assert!(
            (archviz_h - iso_h).abs() < 1e-6,
            "ISO -> ArchViz height delta must be 0.0 m (was +29.4 cm), got {}",
            archviz_h - iso_h
        );
        assert!((CC0_HIPS_REST_Y - 0.9067).abs() < 1e-4);
    }

    #[test]
    fn all_six_clothing_states_map_to_canonical_wardrobe_specs_with_albedo_floor_and_indoor_toggle()
    {
        let dna = player_resident_dna(42);
        let mut signatures = HashSet::new();

        for state in ClothingState::ALL {
            let outdoors =
                player_wardrobe_spec_for_clothing(dna, state, true, PrecipitationState::None);
            let indoors =
                player_wardrobe_spec_for_clothing(dna, state, false, PrecipitationState::None);
            assert!(
                (outdoors.height_scale - 1.0).abs() < 1e-6
                    && (indoors.height_scale - 1.0).abs() < 1e-6,
                "height_scale must stay 1.0 across all outfits"
            );
            // All wardrobe slot indices must stay in canonical 100-mesh ranges.
            for spec in [&outdoors, &indoors] {
                assert!(spec.inner_top_mesh_idx < 12);
                assert!((12..24).contains(&spec.bottom_mesh_idx));
                if let Some(outer) = spec.outer_layer_mesh_idx {
                    assert!((24..36).contains(&outer));
                }
                assert!((36..84).contains(&spec.hair_mesh_idx));
                assert!((84..100).contains(&spec.footwear_mesh_idx));
                for c in [
                    spec.inner_color,
                    spec.bottom_color,
                    spec.outer_color,
                    spec.footwear_color,
                ] {
                    let lin = c.to_linear();
                    assert!(
                        lin.red >= MIN_DARK_GARMENT_ALBEDO_LINEAR - 1e-4
                            && lin.green >= MIN_DARK_GARMENT_ALBEDO_LINEAR - 1e-4
                            && lin.blue >= MIN_DARK_GARMENT_ALBEDO_LINEAR - 1e-4,
                        "garment albedo crushed below floor in {state:?}: {lin:?}"
                    );
                }
            }
            signatures.insert((
                outdoors.inner_top_mesh_idx,
                outdoors.bottom_mesh_idx,
                outdoors.outer_layer_mesh_idx,
                outdoors.footwear_mesh_idx,
            ));
        }
        assert_eq!(
            signatures.len(),
            ClothingState::ALL.len(),
            "all 6 ClothingStates must map to distinct canonical wardrobe silhouettes"
        );

        // Verify indoor threshold sheds everyday parka & daypack, and rain equips rain slicker (slot 30).
        let everyday_out = player_wardrobe_spec_for_clothing(
            dna,
            ClothingState::Everyday,
            true,
            PrecipitationState::None,
        );
        let everyday_in = player_wardrobe_spec_for_clothing(
            dna,
            ClothingState::Everyday,
            false,
            PrecipitationState::None,
        );
        let everyday_rain = player_wardrobe_spec_for_clothing(
            dna,
            ClothingState::Everyday,
            true,
            PrecipitationState::Rain,
        );
        assert_eq!(everyday_out.outer_layer_mesh_idx, Some(31));
        assert_eq!(everyday_in.outer_layer_mesh_idx, None);
        assert_eq!(everyday_rain.outer_layer_mesh_idx, Some(30));

        assert!(should_wear_explorer_daypack(true, ClothingState::Everyday));
        assert!(!should_wear_explorer_daypack(
            false,
            ClothingState::Everyday
        ));
        assert!(!should_wear_explorer_daypack(
            true,
            ClothingState::Sleepwear
        ));
        assert!(!should_wear_explorer_daypack(true, ClothingState::Formal));
    }

    #[test]
    fn q018_routine_prop_cubic_smoothstep_eases_0001_to_1_over_220ms_without_pop_in() {
        assert!((ROUTINE_PROP_EASE_DURATION_S - 0.22).abs() < 1e-6);
        assert!((routine_prop_cubic_smoothstep_scale(0.0) - 0.001).abs() < 1e-6);
        assert!((routine_prop_cubic_smoothstep_scale(0.5) - 0.5005).abs() < 1e-5);
        assert!((routine_prop_cubic_smoothstep_scale(1.0) - 1.0).abs() < 1e-6);
        let mut prev = routine_prop_cubic_smoothstep_scale(0.0);
        for step in 1..=22 {
            let t_s = step as f32 * 0.01;
            let s = routine_prop_cubic_smoothstep_scale(t_s / ROUTINE_PROP_EASE_DURATION_S);
            assert!(s > prev && s <= 1.0, "non-monotonic scale {prev} -> {s}");
            prev = s;
        }
    }

    #[test]
    fn cc0_arm_solver_and_articulated_fingers_eliminate_starfish_hands() {
        let test_dirs = [
            (Vec3::new(0.14, -0.98, 0.12), Vec3::new(0.08, -0.92, 0.38)),
            (Vec3::new(0.28, 0.62, 0.73), Vec3::new(0.12, 0.85, 0.51)),
            (Vec3::new(-0.22, -0.58, 0.78), Vec3::new(0.24, 0.76, 0.60)),
        ];
        for (u_raw, f_raw) in test_dirs {
            let u = u_raw.normalize();
            let f = f_raw.normalize();
            for is_right in [false, true] {
                let sgn = if is_right { 1.0_f32 } else { -1.0_f32 };
                let clav = 0.08_f32;
                let (du, df) = solve_cc0_arm_deltas(is_right, clav, u, f);
                let u_rest_w = Quat::from_rotation_z(-sgn * clav)
                    * Quat::from_rotation_z(
                        std::f32::consts::PI - sgn * std::f32::consts::FRAC_PI_4,
                    );
                let u_out = (u_rest_w * du) * Vec3::Y;
                let f_out = (u_rest_w * du * CC0_FOREARM_REST_LOCAL * df) * Vec3::Y;
                assert!(
                    u_out.distance(u) < 1e-3,
                    "upper arm mismatch: {u_out:?} vs {u:?}"
                );
                assert!(
                    f_out.distance(f) < 1e-3,
                    "forearm mismatch: {f_out:?} vs {f:?}"
                );
            }
        }

        // Bare hands maintain relaxed curl; gripping props deepens finger wrap strictly.
        let bare = PlayerCc0Pose::default();
        let mut gripping = bare;
        gripping.finger_curl = [0.84, 0.84];
        gripping.thumb_grip = [0.68, 0.68];
        for digit in 0..=4 {
            for phalanx in 1..=3 {
                let (_, bare_q) =
                    evaluate_player_cc0_bone_delta(Cc0BoneRole::RFinger { digit, phalanx }, &bare);
                let (_, grip_q) = evaluate_player_cc0_bone_delta(
                    Cc0BoneRole::RFinger { digit, phalanx },
                    &gripping,
                );
                let bare_angle = bare_q.to_axis_angle().1;
                let grip_angle = grip_q.to_axis_angle().1;
                assert!(
                    bare_angle > 0.08,
                    "bare finger ({digit},{phalanx}) must stay relaxed-curled, got {bare_angle}"
                );
                assert!(
                    grip_angle > bare_angle + 0.05,
                    "gripping finger ({digit},{phalanx}) must curl deeper than bare ({grip_angle} vs {bare_angle})"
                );
            }
        }
    }

    #[test]
    fn dark_garment_albedo_helper_lifts_crushed_black_above_floor() {
        let lifted = lift_dark_garment_albedo([0.0, 0.0, 0.0], MIN_DARK_GARMENT_ALBEDO_LINEAR);
        assert!(lifted.iter().all(|&c| c >= MIN_DARK_GARMENT_ALBEDO_LINEAR));
        let skin = [0.82, 0.68, 0.58];
        assert_eq!(
            lift_dark_garment_albedo(skin, MIN_DARK_GARMENT_ALBEDO_LINEAR),
            skin
        );
    }

    #[test]
    fn explorer_sources_contain_zero_legacy_skinned_glb_references() {
        let retired_stem = concat!("explorer-", "skinned");
        let retired_hm08 = concat!("char_", "julien_", "parisian");
        for (name, src) in [
            ("explorer_skin.rs", include_str!("explorer_skin.rs")),
            ("explorer_figure.rs", include_str!("explorer_figure.rs")),
            ("explorer_walk.rs", include_str!("explorer_walk.rs")),
        ] {
            assert!(
                !src.contains(retired_stem),
                "{name} must contain zero references to retired legacy explorer GLBs"
            );
            assert!(
                !src.contains(retired_hm08),
                "{name} must contain zero references to retired HM08 player GLB"
            );
        }
    }

    #[test]
    fn wave6_fix3_slim_chamfered_daypack_and_is_indoors_toggle() {
        use bevy::mesh::VertexAttributeValues;

        assert_eq!(EXPLORER_DAYPACK_DIMS, [0.22, 0.30, 0.10]);
        assert!((EXPLORER_DAYPACK_Z_OFFSET - (-0.135)).abs() < 1e-6);

        let pack = build_chamfered_daypack_mesh(
            EXPLORER_DAYPACK_DIMS[0],
            EXPLORER_DAYPACK_DIMS[1],
            EXPLORER_DAYPACK_DIMS[2],
            0.024,
        );
        assert!(pack.attribute(Mesh::ATTRIBUTE_UV_0).is_some());
        assert!(pack.attribute(Mesh::ATTRIBUTE_TANGENT).is_some());
        let Some(VertexAttributeValues::Float32x3(pos)) = pack.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("daypack mesh must contain positions");
        };
        let (mut min_v, mut max_v) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for &p in pos {
            let v = Vec3::from_array(p);
            min_v = min_v.min(v);
            max_v = max_v.max(v);
        }
        let extent = max_v - min_v;
        assert!((extent.x - 0.22).abs() < 1e-3, "width={}", extent.x);
        assert!((extent.y - 0.30).abs() < 1e-3, "height={}", extent.y);
        assert!((extent.z - 0.10).abs() < 1e-3, "depth={}", extent.z);
        let Some(VertexAttributeValues::Float32x3(norms)) = pack.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("daypack mesh must contain normals");
        };
        for (&p, &n) in pos.iter().zip(norms.iter()) {
            let dot = Vec3::from_array(p).dot(Vec3::from_array(n));
            assert!(
                dot > 0.0,
                "every chamfered daypack face normal must point strictly outward (p={p:?}, n={n:?}, dot={dot})"
            );
        }

        // Outdoor sandbox -> player_is_outdoors() == true -> daypack & parka active.
        let world = sandbox_world::Sandbox::new(42);
        let outdoors = player_is_outdoors(&world);
        assert_eq!(outdoors, !world.is_indoors());
        assert_eq!(
            should_wear_explorer_daypack(outdoors, ClothingState::Everyday),
            !world.is_indoors()
        );
        // Inside any building (`is_indoors() == true`, incl. v400 non-grid) -> coat & daypack off!
        assert!(!should_wear_explorer_daypack(
            false,
            ClothingState::Everyday
        ));
        let dna = player_resident_dna(42);
        let indoors_spec = player_wardrobe_spec_for_clothing(
            dna,
            ClothingState::Everyday,
            false,
            PrecipitationState::None,
        );
        assert_eq!(indoors_spec.outer_layer_mesh_idx, None);
    }
}
