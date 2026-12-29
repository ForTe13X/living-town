//! `v48`–`v52` / Wave 5B `CharGen-ECS` Canonical CC0 v3 Character Assembly, Zero-Clip SDF
//! Coupling & Living Presence.
//!
//! Powered exclusively by [`CharacterAssetRegistry`] (`assets/kits/characters/character_manifest.json`)
//! with zero legacy MakeHuman HM08 (`char_*.glb`) or capsule fallbacks:
//! 1. **`ResidentMeshAssembler` (`ResidentDNA` + `modular_wardrobe_v3_sculpt.glb` / `modular_wardrobe_v3_lod1.glb`):**
//!    Assembles infinite deterministic humans on CC0 `72`-joint `LOD0` (`12` face PCA + `6` soma +
//!    `24` ARKit FACS morphs) and `38`-joint `LOD1`/`LOD2` using `36` garments, `48` hairstyles,
//!    `16` footwear meshes (`FootwearSpecV12`), and 5 shared KTX2 PBR maps (`<= 58 MB` total VRAM)
//!    driven by `ResidentDNA::contextual_wardrobe`.
//! 2. **Whole-Scene `FurnAffordanceSDF` + `zeroclip_v14` Sit/Prop Coupling:**
//!    Pulls chairs (`+16.5 cm`), steers pelvis approach corridors from `t = 0.0 s`, projects
//!    4-probe feet/shins clear of chair legs & stretcher rings, performs ZMP descent and chair
//!    tuck-in (`-9.5 cm`), and runs two-stage zero-clip swivel arm IK for hand props & grips.
//! 3. **WGPU OGC Cloth + Hair XPBD (`cloth_sim::OgcClothSimJob`):**
//!    Uploads canonical `COLOR_0.r = 1.0`-pinned garments onto the `RenderApp` compute solver with
//!    live body + `FurnAffordanceSDF` capsules (`0` GPU->CPU readback).
//! 4. **Expressive Living Presence (`VOR` + `24`-ch `FACS` + `SlmMicroActAdapter`):**
//!    Evaluates `evaluate_social_micro_acting` / optional `SlmMicroActAdapter` (`SlmEndpointConfig`)
//!    for `LOD0` focus actors, driving 24 GPU FACS channels, `15/min` blinks, `0.24 Hz`
//!    breathing, and unified `character_gaze` / `compute_vor_gaze_v13` eyeball & head tracking.
#![warn(clippy::unwrap_used)]
#![allow(deprecated)]

mod tailoring;

use std::collections::HashMap;

use bevy::{
    mesh::{Indices, VertexAttributeValues, skinning::SkinnedMesh},
    prelude::*,
};
use sandbox_world::{
    DinerSeatInput, DiningChoreographyFrame, DiningCourseStage, DiningServiceLedger,
    DiningServicePhase, DiningVenueKind, PrecipitationState, Sandbox,
    SeatedMultiCourseDiningSession, WorldSource,
    ai::{
        social_acting::{
            MicroActingDirective, SlmMicroActAdapter, SocialActingInput, VisemeFrame,
            blend_viseme_timeline, evaluate_facs_micro_wrinkle_zones_4,
            parse_utterance_viseme_timeline,
        },
        traits::Traits,
    },
    biomech_v12::{
        FootwearGaitClass, FootwearSpecV12, InertialSpring1D, LegIkInputV12, PropPendulum1Dof,
        Vec3f as BiomechVec3, compute_foot_bank_rad, compute_sobel_sole_tread_relief,
        compute_vor_gaze_v13, evaluate_sole_ground_guard_v47, pcg_unit_f32, solve_leg_3rocker_v12,
        standard_sole_probes,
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
use worldgen::{
    Point,
    furnishing::affordance::{FurnAffordanceSDF, FurnKind, FurnPrimitive},
};

use crate::{
    Expedition, SlmEndpointConfig,
    alpine_hud::AlpineHudState,
    assembly_view::{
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

pub use crate::character_registry::{
    CC0_LOD0_ASSET_PATH, CC0_LOD1_ASSET_PATH, CC0_LOD2_ASSET_PATH, Cc0BodyLod,
    CharacterAssetRegistry, CharacterCastPostSet, CharacterPbrTextures, CharacterRegistryPlugin,
    CharacterRegistryStartupSet, CharacterVatAssets, FabricWeaveKind, HeldPropAssets,
    MODULAR_WARDROBE_LOD0_ASSET_PATH, MODULAR_WARDROBE_LOD1_ASSET_PATH,
    fabric_weave_for_garment_slot, resolve_wardrobe_lod_handles,
};
pub use crate::unified_motion::{
    ActorLocomotionState, ActorPostureInertializer, ActorSimLink, Cc0UnifiedActorRig,
    SkuActorTrigger, SkuGestureKind, SkuGestureOverlay, SkuGestureOverlayQueue,
    UnifiedLocomotionPose, UnifiedPropKind, evaluate_unified_locomotion,
};
use crate::unified_motion::{
    apply_char_space_bone_delta, build_umbrella_canopy_dome_mesh, compute_foot_char_pitch_delta,
    evaluate_sku_gesture_overlay, posture_inertial_slot, posture_state_id,
    solve_npc_driver_steering_cc0_arms, solve_seated_floor_contact_leg_ik, solve_unified_cc0_arm,
};

/// Backward-compatible alias for `MODULAR_WARDROBE_LOD0_ASSET_PATH`.
pub const MODULAR_WARDROBE_ASSET_PATH: &str = MODULAR_WARDROBE_LOD0_ASSET_PATH;

/// Minimum linear per-channel albedo floor (`>= 0.045` linear, ~`0.24` sRGB) for dark garments
/// and footwear so neither daylight ArchViz nor twilight/night storm produces `RGB(0,0,0)` dead-black
/// trousers or coats.
pub const GARMENT_DARK_ALBEDO_LINEAR_FLOOR: f32 = 0.048;

/// Alpha-mask cutoff for `WardrobeHair` & hair cards matching the mip alpha-coverage target
/// (`0.50`) so feathered low-alpha tip noise (`0.32..0.48`) never leaves stray dark pixels on
/// shirt collars or winter coats.
pub const HAIR_ALPHA_MASK_CUTOFF: f32 = 0.52;

/// Waistband plane in the published wardrobe. A shirt extends below
/// this height so the waistband can cover it throughout a bend.
pub const WAISTBAND_TUCK_CULL_Y_M: f32 = 1.012;

/// Apothem (`m`) of the central `CivicPlaza` reflecting water basin octagon omitted from
/// `CivicPlazaFlagstones2K` (matching `CIVIC_BASIN_LAYOUT.rim_mid_apothem = 2.74 m` plus `+2 cm`
/// rim clearance so the 2K flagstone overlay never covers or Z-fights with the dark slate basin
/// floor (`0.226`), reflecting water (`0.455`), or brushed-graphite coping (`0.510`)).
pub const CIVIC_PLAZA_BASIN_CUTOUT_APOTHEM_M: f32 = 2.76;

/// Vertex-inclusive lower-bottom cull floor (`m`) beneath knee-length closed outer coats &
/// rain slickers (`24` trench, `25` wool overcoat, `30` rain slicker, `32` lab coat, whose hems
/// terminate at `0.539 m` LOD0 / `0.534 m` LOD1), eliminating skirt, shorts, and straddling
/// trouser triangles from bleeding through walking or wind-swept rain slickers.
pub const LONG_COAT_BOTTOM_CULL_Y_M: f32 = 0.38;

/// Vertex-inclusive lower-pelvis/lumbar bottom cull floor (`m`) beneath hip-length closed outer
/// sweaters, cardigans, blazers, parkas, and jackets (`26..=29, 31, 33`, whose hems terminate at
/// `0.797 m` LOD0 / `0.795 m` LOD1), eliminating straddling trouser/skirt glute triangles from
/// slicing through seated sweaters & parkas during `SitTable` hip flexion.
pub const CLOSED_OUTER_BOTTOM_CULL_Y_M: f32 = 0.68;

/// Expanded seated pelvis/lumbar/glute outward shell offset (`m`) applied to closed outer sweaters,
/// jackets, parkas, and coats (`24..=33`) in `y = [0.52..1.04 m]` during `SitTable`/`SitReading`
/// (`+24 mm` clearance over flexed hips & glutes).
pub const SEATED_OUTER_LUMBAR_INFLATE_M: f32 = 0.024;

/// Upper vertical bound (`m`) for occluded bottom culling beneath closed outer coats/sweaters,
/// covering both standard waistbands (`1.031 m`) and carpenter overalls bibs (`1.306 m`).
pub const BOTTOM_UPPER_CULL_MAX_Y_M: f32 = 1.35;

/// Ankle/shoe collar clearance ceiling (`m`) culling long-trouser lower hems below `0.085 m`
/// so sneaker and boot collars never Z-fight with trouser cuffs.
pub const ANKLE_SHOE_CLEARANCE_Y_M: f32 = 0.085;

/// Distance threshold (`m`) beyond which non-hero CC0 rigs step down from `LOD1` (`38j` mid) to
/// `LOD2` (`38j` distant `cc0_human_v3_sculpt_lod2.glb`).
pub const CC0_LOD2_MIN_DISTANCE_M: f32 = 38.0;

/// Skeletal rig detail tier selected for sculpted CC0 characters (canonical alias of [`Cc0BodyLod`]).
pub type Cc0RigLod = Cc0BodyLod;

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

/// Returns `true` for continuous skirts (`13` midi, `16` pencil, `22` flowing A-line).
#[inline]
pub(crate) fn is_skirt_mesh_idx(mesh_idx: usize) -> bool {
    matches!(mesh_idx, 13 | 16 | 22)
}

/// Returns `true` for knee/calf-length closed outer coats (`24` trench, `25` wool overcoat,
/// `30` rain slicker, `32` clinical lab coat).
#[inline]
pub(crate) fn is_long_coat_mesh_idx(mesh_idx: usize) -> bool {
    matches!(mesh_idx, 24 | 25 | 30 | 32)
}

/// Returns `true` for all flowing garments carrying Wave 4 `COLOR_0.r = 1.0` upper-waist/collar
/// OGC pins and free-draping lower hems (`13, 16, 22, 24, 25, 30, 32, 34`).
#[inline]
pub(crate) fn is_flowing_ogc_mesh_idx(mesh_idx: usize) -> bool {
    matches!(mesh_idx, 13 | 16 | 22 | 24 | 25 | 30 | 32 | 34)
}

/// Returns `true` for closed full-sleeve coats, hip-length jackets, and buttoned blazers (`24..=33`)
/// that enclose the full chest/shoulders from `y = 0.80..1.487 m` (excluding `34` chef apron and
/// `35` sleeveless retail waistcoat/hi-vis vest, which layer cleanly over `WardrobeInnerTop`).
#[inline]
pub(crate) fn is_closed_outer_torso_mesh_idx(mesh_idx: usize) -> bool {
    (24..=33).contains(&mesh_idx)
}

/// Cull occluded index-buffer triangles whose 3 vertices all lie inside `[y_min, y_max]`
/// (and optionally `|x| <= max_abs_x`) WITHOUT mutating vertex count or morph-target vertex indices!
pub(crate) fn cull_mesh_triangles_in_y_band(
    mesh: &mut Mesh,
    y_min: f32,
    y_max: f32,
    max_abs_x: Option<f32>,
) -> usize {
    cull_mesh_triangles_in_y_band_mode(mesh, y_min, y_max, max_abs_x, false, None)
}

/// Vertex-inclusive variant culling any triangle where **any** of its 3 vertices lies inside
/// `[y_min, y_max]` (and optionally `|x| <= max_abs_x`), while preserving any triangle whose
/// highest vertex exceeds `max_tri_y_ceiling` (protecting visible neck rings on coarse `LOD1`
/// meshes) WITHOUT mutating vertex count or morph-target vertex indices!
pub(crate) fn cull_mesh_triangles_in_y_band_any_vertex(
    mesh: &mut Mesh,
    y_min: f32,
    y_max: f32,
    max_abs_x: Option<f32>,
    max_tri_y_ceiling: Option<f32>,
) -> usize {
    cull_mesh_triangles_in_y_band_mode(mesh, y_min, y_max, max_abs_x, true, max_tri_y_ceiling)
}

fn cull_mesh_triangles_in_y_band_mode(
    mesh: &mut Mesh,
    y_min: f32,
    y_max: f32,
    max_abs_x: Option<f32>,
    any_vertex: bool,
    max_tri_y_ceiling: Option<f32>,
) -> usize {
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION).cloned()
    else {
        return 0;
    };
    let vert_occluded = |idx: usize| -> bool {
        let Some(&p) = positions.get(idx) else {
            return false;
        };
        let y_ok = p[1] >= y_min && p[1] <= y_max;
        let x_ok = max_abs_x.is_none_or(|lim| p[0].abs() <= lim);
        y_ok && x_ok
    };
    let tri_under_ceiling = |i0: usize, i1: usize, i2: usize| -> bool {
        let Some(ceil) = max_tri_y_ceiling else {
            return true;
        };
        [i0, i1, i2]
            .into_iter()
            .all(|i| positions.get(i).is_some_and(|p| p[1] <= ceil))
    };
    let tri_occluded = |i0: usize, i1: usize, i2: usize| -> bool {
        if !tri_under_ceiling(i0, i1, i2) {
            return false;
        }
        let o0 = vert_occluded(i0);
        let o1 = vert_occluded(i1);
        let o2 = vert_occluded(i2);
        if any_vertex {
            o0 || o1 || o2
        } else {
            o0 && o1 && o2
        }
    };
    let mut removed = 0usize;
    if let Some(indices) = mesh.indices_mut() {
        match indices {
            Indices::U16(v) => {
                let mut kept = Vec::with_capacity(v.len());
                for tri in v.chunks_exact(3) {
                    if tri_occluded(
                        usize::from(tri[0]),
                        usize::from(tri[1]),
                        usize::from(tri[2]),
                    ) {
                        removed += 1;
                    } else {
                        kept.extend_from_slice(tri);
                    }
                }
                *v = kept;
            }
            Indices::U32(v) => {
                let mut kept = Vec::with_capacity(v.len());
                for tri in v.chunks_exact(3) {
                    if tri_occluded(tri[0] as usize, tri[1] as usize, tri[2] as usize) {
                        removed += 1;
                    } else {
                        kept.extend_from_slice(tri);
                    }
                }
                *v = kept;
            }
        }
    }
    removed
}

/// Compute a compact occlusion bitmask for the underlying CC0 body skin mesh based on the active
/// modular wardrobe layers so chest skin, shoulders, pelvis, and covered leg segments never poke
/// through inner tops, trousers, skirts, or long coats while keeping neck, head, face morphs,
/// exposed arms, and exposed lower calves/knees intact.
pub(crate) fn compute_body_occlusion_mask(spec: &AssembledWardrobeSpec) -> u8 {
    let mut mask = 0u8;
    // Bit 0: chest/mid-torso & clavicle band covered by inner top (`00..11`) or outer layer.
    if spec.inner_top_mesh_idx < MODULAR_INNER_TOP_COUNT as usize
        || spec.outer_layer_mesh_idx.is_some()
    {
        mask |= 0x01;
    }
    // Bit 1: pelvis & upper thighs covered by bottoms (`12..23`).
    if (12..=23).contains(&spec.bottom_mesh_idx) {
        mask |= 0x02;
    }
    // Bit 2: full lower legs covered by long trousers/overalls (`12, 14, 15, 17, 19, 20, 21, 23`).
    if matches!(spec.bottom_mesh_idx, 12 | 14 | 15 | 17 | 19 | 20 | 21 | 23) {
        mask |= 0x04;
    }
    let has_long_coat = spec.outer_layer_mesh_idx.is_some_and(is_long_coat_mesh_idx);
    // Bit 3: knee/upper-calf skin covered by midi skirt (`13`) — skipped when a long coat culls
    // the skirt at `LONG_COAT_BOTTOM_CULL_Y_M` (`0.38 m`) so lower knees/calves stay 100% solid!
    if spec.bottom_mesh_idx == 13 && !has_long_coat {
        mask |= 0x08;
    }
    // Bit 4: lower-calf skin covered by flowing A-line skirt (`22`) — skipped under long coats
    // where the skirt is omitted beneath the coat silhouette so legs below `0.539 m` stay solid!
    if spec.bottom_mesh_idx == 22 && !has_long_coat {
        mask |= 0x10;
    }
    // Bit 5: full torso + upper-arm skin covered by long-sleeve shirt or closed outer coat (`24..=33`).
    if matches!(spec.inner_top_mesh_idx, 2..=6 | 9 | 11)
        || spec
            .outer_layer_mesh_idx
            .is_some_and(is_closed_outer_torso_mesh_idx)
    {
        mask |= 0x20;
    }
    // Bit 6: upper-shoulder caps covered by sleeved inner tops (`00..09, 11`, excluding `10` tank)
    // or closed sleeved outer coats (`24..=33`).
    if matches!(spec.inner_top_mesh_idx, 0..=9 | 11)
        || spec
            .outer_layer_mesh_idx
            .is_some_and(is_closed_outer_torso_mesh_idx)
    {
        mask |= 0x40;
    }
    // Bit 7: upper/mid-thigh skin covered by knee-length long coats & rain slickers (`24, 25, 30, 32`)
    // even when wearing short bottoms or pencil skirts (`16, 18`).
    if spec.outer_layer_mesh_idx.is_some_and(is_long_coat_mesh_idx) {
        mask |= 0x80;
    }
    mask
}

/// LOD-aware CC0 body occlusion builder (preserving exact vertex indices so all 42 `LOD0`
/// PCA/soma/FACS morph targets remain bit-exact): when `vertex_inclusive_shoulders` is `true`
/// (`LOD1`/`LOD2`), upper-shoulder and clavicle occlusion switches to vertex-inclusive (`any`
/// vertex in band, capped strictly below the neck ring at `y <= 1.468 m`) so coarse straddling
/// shoulder triangles on `cc0_human_v3_sculpt_lod1.glb` are cleanly culled.
pub(crate) fn build_occluded_cc0_body_mesh_for_lod(
    base: &Mesh,
    mask: u8,
    vertex_inclusive_shoulders: bool,
) -> Mesh {
    const NECK_SAFE_CEILING_Y: f32 = 1.468;
    let mut out = base.clone();
    if (mask & 0x01) != 0 {
        // Cull chest & mid-torso skin strictly below collarbone/neck opening (`y <= 1.40`).
        let _ = cull_mesh_triangles_in_y_band(&mut out, 0.98, 1.40, Some(0.19));
        // Cull upper-chest / clavicle skin (`y = [1.34, 1.445], |x| <= 0.145`), strictly below neck ring.
        if vertex_inclusive_shoulders {
            let _ = cull_mesh_triangles_in_y_band_any_vertex(
                &mut out,
                1.34,
                1.445,
                Some(0.145),
                Some(NECK_SAFE_CEILING_Y),
            );
        } else {
            let _ = cull_mesh_triangles_in_y_band(&mut out, 1.34, 1.445, Some(0.145));
        }
    }
    if (mask & 0x02) != 0 {
        // Cull pelvis & upper-thigh skin inside bottoms waistband/hip shell.
        let _ = cull_mesh_triangles_in_y_band(&mut out, 0.59, 0.995, Some(0.22));
    }
    if (mask & 0x01) != 0 && (mask & 0x02) != 0 {
        // Continuous torso+pelvis cull removes waist-straddling skin triangles (`y ≈ 0.97..1.01`).
        let _ = cull_mesh_triangles_in_y_band(&mut out, 0.59, 1.40, Some(0.19));
    }
    if (mask & 0x04) != 0 {
        // Cull full covered leg skin beneath long trousers (leaving ankle/foot above 0.085 clean).
        let _ = cull_mesh_triangles_in_y_band(&mut out, 0.11, 0.61, Some(0.22));
        if (mask & 0x02) != 0 {
            // Continuous pelvis+leg cull removes thigh-straddling skin triangles (`y ≈ 0.58..0.62`).
            let _ = cull_mesh_triangles_in_y_band(&mut out, 0.11, 0.995, Some(0.22));
        }
    }
    if (mask & 0x08) != 0 {
        // Cull mid-thigh & knee skin occluded inside pleated midi skirt (`y = [0.339, 1.016]`).
        let _ = cull_mesh_triangles_in_y_band(&mut out, 0.39, 0.61, Some(0.22));
        if (mask & 0x02) != 0 {
            let _ = cull_mesh_triangles_in_y_band(&mut out, 0.39, 0.995, Some(0.22));
        }
    }
    if (mask & 0x10) != 0 {
        // Cull calf skin occluded inside flowing A-line skirt (`y = [0.161, 1.016]`).
        let _ = cull_mesh_triangles_in_y_band(&mut out, 0.22, 0.61, Some(0.22));
        if (mask & 0x02) != 0 {
            let _ = cull_mesh_triangles_in_y_band(&mut out, 0.22, 0.995, Some(0.22));
        }
    }
    if (mask & 0x80) != 0 {
        // Cull upper/mid-thigh skin occluded beneath knee-length coats & rain slickers (`y >= 0.55`).
        let _ = cull_mesh_triangles_in_y_band(&mut out, 0.55, 0.995, Some(0.22));
    }
    if (mask & 0x20) != 0 {
        // Cull mid/upper-arm skin inside long-sleeve shirt/coat sleeves (`y <= 1.44`, stopping short of wrists).
        let _ = cull_mesh_triangles_in_y_band(&mut out, 1.08, 1.44, Some(0.44));
        if vertex_inclusive_shoulders {
            let _ = cull_mesh_triangles_in_y_band_any_vertex(
                &mut out,
                1.32,
                1.44,
                Some(0.44),
                Some(NECK_SAFE_CEILING_Y),
            );
        }
    }
    if (mask & 0x40) != 0 {
        // Cull upper-shoulder caps (`y = [1.32, 1.445], |x| <= 0.215`) beneath sleeved tops & coats.
        if vertex_inclusive_shoulders {
            let _ = cull_mesh_triangles_in_y_band_any_vertex(
                &mut out,
                1.32,
                1.445,
                Some(0.215),
                Some(NECK_SAFE_CEILING_Y),
            );
        } else {
            let _ = cull_mesh_triangles_in_y_band(&mut out, 1.32, 1.445, Some(0.215));
        }
    }
    apply_skin_anatomical_micro_shading(&mut out);
    out
}

/// Apply subtle anatomical facial, brow, eye-socket, nasolabial, under-chin, neck, and clavicle
/// micro-shading variation (`Mesh::ATTRIBUTE_COLOR`) to a CC0 body mesh WITHOUT mutating vertex
/// count or triangle indices (preserving all 42 `LOD0` PCA/soma/FACS morph targets bit-exact!).
pub(crate) fn apply_skin_anatomical_micro_shading(mesh: &mut Mesh) {
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION).cloned()
    else {
        return;
    };
    let normals_opt = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(n)) if n.len() == positions.len() => Some(n.clone()),
        _ => None,
    };
    let mut colors = Vec::with_capacity(positions.len());
    for (idx, &p) in positions.iter().enumerate() {
        let [x, y, z] = p;
        let ax = x.abs();
        let n = normals_opt.as_ref().map_or(Vec3::Y, |ns| {
            Vec3::from_array(ns[idx]).normalize_or(Vec3::Y)
        });

        let mut r = 1.0_f32;
        let mut g = 1.0_f32;
        let mut b = 1.0_f32;

        // 1. Orbital eye-socket & upper lid crease AO (`y ∈ [1.572, 1.622], |x| ∈ [0.016, 0.056]`).
        if (1.570..=1.625).contains(&y) && z > 0.045 {
            let dx = (ax - 0.034) / 0.022;
            let dy = (y - 1.595) / 0.019;
            let eye_w = (1.0 - (dx * dx + dy * dy)).clamp(0.0, 1.0);
            let socket_ao = 1.0 - 0.14 * eye_w * eye_w;
            r *= socket_ao;
            g *= socket_ao * (1.0 - 0.02 * eye_w);
            b *= socket_ao * (1.0 - 0.01 * eye_w);
        }

        // 2. Brow ridge & cheekbone sunlit plane highlight + subtle cheek hemoglobin warmth.
        if (1.540..=1.640).contains(&y) && z > 0.040 {
            let brow_dy = (y - 1.622) / 0.016;
            let brow_dx = (ax - 0.032) / 0.034;
            let brow_w = (1.0 - (brow_dx * brow_dx + brow_dy * brow_dy)).clamp(0.0, 1.0);
            let lift = 1.0 + 0.045 * brow_w * n.y.max(0.0);
            r *= lift;
            g *= lift;
            b *= lift;

            let cheek_dx = (ax - 0.048) / 0.028;
            let cheek_dy = (y - 1.564) / 0.024;
            let cheek_w = (1.0 - (cheek_dx * cheek_dx + cheek_dy * cheek_dy)).clamp(0.0, 1.0);
            r *= 1.0 + 0.038 * cheek_w;
            g *= 1.0 - 0.008 * cheek_w;
            b *= 1.0 - 0.014 * cheek_w;
        }

        // 3. Under-nose philtrum & lip-corner crease shadow.
        if (1.522..=1.568).contains(&y) && ax < 0.028 && z > 0.062 && n.y < 0.15 {
            let under_w = ((0.15 - n.y) / 0.75).clamp(0.0, 1.0) * (1.0 - ax / 0.028);
            let k = 1.0 - 0.12 * under_w;
            r *= k;
            g *= k * 0.985;
            b *= k * 0.98;
        }

        // 4. Submental under-chin jawline & neck/collar shadow breaking the smooth-tube look.
        if (1.410..=1.525).contains(&y) && ax < 0.105 {
            let neck_band = (1.0 - ((y - 1.468).abs() / 0.058)).clamp(0.0, 1.0);
            let jaw_shadow = ((-n.y).clamp(0.0, 1.0) * 0.16 + neck_band * 0.085).clamp(0.0, 0.22);
            let k = 1.0 - jaw_shadow;
            r *= k;
            g *= k * 0.99;
            b *= k * 0.985;
        }

        // 5. Ear & side-head hollow micro-AO (`|x| > 0.068, y ∈ [1.54, 1.63]`).
        if (1.540..=1.630).contains(&y) && ax > 0.068 {
            let ear_w = ((ax - 0.068) / 0.035).clamp(0.0, 1.0);
            let k = 1.0 - 0.08 * ear_w;
            r *= k * 1.015;
            g *= k;
            b *= k * 0.99;
        }

        // 6. Gentle ambient skylight directionality on exposed neck/arms/hands (`0.93..1.04`).
        let hemi = 0.96 + 0.04 * n.y.clamp(-1.0, 1.0);
        colors.push([
            (r * hemi).clamp(0.76, 1.06),
            (g * hemi).clamp(0.75, 1.06),
            (b * hemi).clamp(0.74, 1.06),
            1.0,
        ]);
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
}

/// Bake playable-distance tailoring seam, collar/neckline, shoulder-yoke, front-placket,
/// waistband, cuff/hem double-stitch shadow creases, and subtle drape fold AO onto a cleaned
/// wardrobe garment mesh (`Mesh::ATTRIBUTE_COLOR`), preserving exact vertex count & indices.
pub(crate) fn bake_garment_tailoring_ao_colors(mesh: &mut Mesh, mesh_idx: usize) {
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION).cloned()
    else {
        return;
    };
    if positions.is_empty() {
        return;
    }
    let normals_opt = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(n)) if n.len() == positions.len() => Some(n.clone()),
        _ => None,
    };

    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for &p in &positions {
        min_y = min_y.min(p[1]);
        max_y = max_y.max(p[1]);
    }
    let span_y = (max_y - min_y).max(0.10);
    let is_bottom = (12..=23).contains(&mesh_idx);
    let is_skirt = is_skirt_mesh_idx(mesh_idx);
    let has_front_placket = matches!(mesh_idx, 2 | 3 | 7 | 9 | 11 | 24..=33);

    let mut colors = Vec::with_capacity(positions.len());
    for (idx, &p) in positions.iter().enumerate() {
        let [x, y, z] = p;
        let ax = x.abs();
        let n = normals_opt.as_ref().map_or(Vec3::Y, |ns| {
            Vec3::from_array(ns[idx]).normalize_or(Vec3::Y)
        });

        let mut shade = 1.0_f32;

        // 1. Collar / neckline stitched rim shadow (tops & outer coats) or waistband belt crease (bottoms).
        let dist_top = max_y - y;
        if is_bottom {
            // Crisp waistband & hip-yoke tailoring band near top of trousers/skirts (`dist_top <= 0.075 m`).
            if dist_top < 0.072 {
                let wb_line = (1.0 - ((dist_top - 0.044).abs() / 0.016)).clamp(0.0, 1.0);
                let top_rim = (1.0 - (dist_top / 0.022)).clamp(0.0, 1.0);
                shade *= 1.0 - 0.14 * wb_line - 0.08 * top_rim;
            }
            // Trousers inseam/outseam vertical stitched line & knee drape crease.
            if !is_skirt {
                let outseam = (1.0 - ((ax - 0.155).abs() / 0.020)).clamp(0.0, 1.0)
                    * (1.0 - (z.abs() / 0.055)).clamp(0.0, 1.0);
                let fly_seam = (1.0 - (ax / 0.018)).clamp(0.0, 1.0)
                    * ((y - 0.80) / 0.18).clamp(0.0, 1.0)
                    * if z > 0.05 { 1.0_f32 } else { 0.0 };
                let knee_crease = (1.0 - ((y - 0.48).abs() / 0.085)).clamp(0.0, 1.0)
                    * (0.5 + 0.5 * ((y * 54.0 + x * 18.0).sin()));
                shade *= 1.0 - 0.085 * outseam - 0.11 * fly_seam - 0.055 * knee_crease;
            } else {
                // Soft vertical box/knife pleat shading around flowing skirts.
                let az = z.atan2(x);
                let pleat = (az * 14.0).sin();
                shade *= 0.93 + 0.09 * pleat;
            }
        } else {
            // Collar/neckline shadow & stitched collar stand.
            if dist_top < 0.068 && ax < 0.135 {
                let collar_groove = (1.0 - ((dist_top - 0.032).abs() / 0.018)).clamp(0.0, 1.0);
                shade *= 1.0 - 0.14 * collar_groove;
            }
            // Shoulder-yoke & armhole seam ring + under-armpit crease AO.
            if (1.20..=1.47).contains(&y) && (0.145..=0.235).contains(&ax) {
                let armhole_seam = (1.0 - ((ax - 0.185).abs() / 0.022)).clamp(0.0, 1.0);
                let armpit_ao = (1.0 - ((y - 1.265).abs() / 0.065)).clamp(0.0, 1.0)
                    * ((-n.y).clamp(0.0, 1.0) * 0.8 + 0.2);
                shade *= 1.0 - 0.09 * armhole_seam - 0.13 * armpit_ao;
            }
            // Center front button placket / lapel fold / zipper shadow on shirts, jackets & coats.
            if has_front_placket && z > 0.045 && ax < 0.036 {
                let placket = (1.0 - ((ax - 0.012).abs() / 0.012)).clamp(0.0, 1.0);
                shade *= 1.0 - 0.12 * placket;
            }
            // Sleeve wrist cuff stitched band (`|x| > 0.37`).
            if ax > 0.37 {
                let cuff = (1.0 - ((ax - 0.415).abs() / 0.024)).clamp(0.0, 1.0);
                shade *= 1.0 - 0.12 * cuff;
            }
            // Subtle natural torso drape & elbow bend fold shading.
            let fold = ((y * 28.0 + x * 14.0).sin() * (z * 18.0).cos()).clamp(-1.0, 1.0);
            let waist_fold = (1.0 - ((y - 1.06).abs() / 0.12)).clamp(0.0, 1.0);
            shade *= 1.0 + 0.032 * fold * (0.45 + 0.55 * waist_fold);
        }

        // 2. Bottom hem stitched double-line shadow (all tops, coats, skirts & trouser cuffs).
        let dist_bot = y - min_y;
        if dist_bot < 0.042 {
            let hem_stitch = (1.0 - ((dist_bot - 0.024).abs() / 0.012)).clamp(0.0, 1.0);
            let hem_edge = (1.0 - (dist_bot / 0.014)).clamp(0.0, 1.0);
            shade *= 1.0 - 0.10 * hem_stitch - 0.07 * hem_edge;
        }

        // 3. Soft vertical garment lighting gradient & underside occlusion (`0.78..1.05`).
        let v_frac = ((y - min_y) / span_y).clamp(0.0, 1.0);
        let hemi = (0.91 + 0.08 * v_frac) * (0.95 + 0.06 * n.y.clamp(-1.0, 1.0));
        let final_k = (shade * hemi).clamp(0.74, 1.06);
        colors.push([final_k, final_k, final_k, 1.0]);
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
}

/// Clone a raw `modular_wardrobe_v3_sculpt.glb` mesh for clean PBR rendering:
/// 1. Strips `COLOR_0` (which carries OGC cloth sim metadata `pin/layer/bubble/compliance`).
/// 2. Optionally culls inner garment triangles occluded beneath outer skirts/coats, waistbands,
///    or shoe collars (`cull_y_range` / `extra_cull_y_range`).
/// 3. Applies calibrated outward normal shell clearance (`inflate_m`) across `y_range` on BOTH
///    `LOD0` and `LOD1/2`, inflating along the full 3D normal for `y >= 1.34` so top-of-shoulder
///    vertices retain full `+6–8 mm` clearance on `LOD1`.
/// 4. Optionally pushes `WardrobeHair` vertices below `y = 1.49 m` smoothly outward from the neck
///    (`hair_collar_clearance_m`, ramped `1.50 -> 1.30 m`) so shirts/coats never slice hair cards.
/// 5. Remaps `72`-joint `JOINTS_0` indices onto `38`-joint `LOD1`/`LOD2` rigs when `remap_to_lod1`.
#[cfg(test)]
fn prepare_clean_wardrobe_mesh(
    base: &Mesh,
    inflate_m: f32,
    y_range: (f32, f32),
    cull_y_range: Option<(f32, f32)>,
    remap_to_lod1: bool,
) -> Mesh {
    prepare_clean_wardrobe_mesh_ext(
        base,
        inflate_m,
        y_range,
        cull_y_range,
        false,
        None,
        0.0,
        remap_to_lod1,
    )
}

/// Resolve occluded `WardrobeBottom` upper-culling specification `(bucket, y_range, any_vertex)`
/// for a given active outer layer (`outer_opt`). Uses vertex-inclusive (`any_vertex = true`)
/// culling whenever a closed outer sweater, jacket, parka, coat, or rain slicker (`24..=33`) is
/// active so straddling trouser/skirt triangles never pierce outer backs or slicker skirts.
#[inline]
pub(crate) fn bottom_cull_spec_for_outer(
    outer_opt: Option<usize>,
) -> (u8, Option<(f32, f32)>, bool) {
    if outer_opt.is_some_and(is_long_coat_mesh_idx) {
        (
            1,
            Some((LONG_COAT_BOTTOM_CULL_Y_M, BOTTOM_UPPER_CULL_MAX_Y_M)),
            true,
        )
    } else if outer_opt.is_some_and(is_closed_outer_torso_mesh_idx) {
        (
            2,
            Some((CLOSED_OUTER_BOTTOM_CULL_Y_M, BOTTOM_UPPER_CULL_MAX_Y_M)),
            true,
        )
    } else {
        (0, None, false)
    }
}

/// Apply outward shell inflation (`inflate_m`), optional seated pelvis/lumbar/glute shell expansion
/// (`seated_lumbar_inflate_m`, smoothly overriding the `y = [0.52..1.04 m]` glute/lumbar band up
/// to `+24 mm` with smooth fade across `1.04..1.16 m`), and optional lower-hair collar push
/// in-place on a wardrobe mesh's `POSITION` attribute without disturbing `COLOR_0` OGC pins.
pub(crate) fn inflate_wardrobe_mesh_positions_ext(
    mesh: &mut Mesh,
    inflate_m: f32,
    y_range: (f32, f32),
    hair_collar_clearance_m: f32,
    seated_lumbar_inflate_m: f32,
) {
    if (inflate_m > 0.0 || seated_lumbar_inflate_m > 0.0 || hair_collar_clearance_m > 0.0)
        && let Some(VertexAttributeValues::Float32x3(norms)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL).cloned()
        && let Some(VertexAttributeValues::Float32x3(pos)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        if inflate_m > 0.0 || seated_lumbar_inflate_m > 0.0 {
            let (y_bot, y_top) = y_range;
            let fade_band = 0.08_f32;
            for (p, n) in pos.iter_mut().zip(norms.iter()) {
                let y = p[1];
                if y < y_bot || y > y_top {
                    continue;
                }
                let fade_top = ((y_top - y) / fade_band).clamp(0.0, 1.0);
                let fade_bot = if y_bot <= 0.12 {
                    1.0
                } else {
                    ((y - y_bot) / fade_band).clamp(0.0, 1.0)
                };
                let fade = fade_top.min(fade_bot);
                // Seated pelvis/lumbar/glute boost (`+22..24 mm` total across `y = [0.52..1.04 m]`,
                // smoothly tapering back to `inflate_m` across `1.04..1.16 m`).
                let seated_lumbar_w =
                    if seated_lumbar_inflate_m > inflate_m && (0.50..=1.16).contains(&y) {
                        if y <= 1.04 {
                            1.0
                        } else {
                            ((1.16 - y) / 0.12).clamp(0.0, 1.0)
                        }
                    } else {
                        0.0
                    };
                let eff_inflate =
                    inflate_m + (seated_lumbar_inflate_m - inflate_m).max(0.0) * seated_lumbar_w;
                if y >= 1.34 {
                    // Upper-shoulder zone (`y >= 1.34`): remove `n[1].abs() >= 0.78` skip and
                    // inflate along the full 3D normal so `LOD1` shoulders retain `+6–8 mm` clearance.
                    let n3 = Vec3::from_array(*n);
                    let len = n3.length();
                    if len > 1e-4 {
                        let d = (n3 / len) * (eff_inflate * fade);
                        p[0] += d.x;
                        p[1] += d.y;
                        p[2] += d.z;
                    }
                } else if seated_lumbar_w > 0.0 && n[1].abs() >= 0.78 {
                    // Downward-curving seated glute/hem edge: push outward along radial XZ (or
                    // full 3D normal) so flexed glutes never slice through the underside of the hem.
                    let radial = Vec2::new(p[0], p[2]);
                    if radial.length_squared() > 1e-6 {
                        let dir = radial.normalize() * (eff_inflate * fade);
                        p[0] += dir.x;
                        p[2] += dir.y;
                    }
                } else {
                    if n[1].abs() >= 0.78 {
                        continue;
                    }
                    let h = Vec2::new(n[0], n[2]);
                    let len = h.length();
                    if len > 1e-4 {
                        let d = (h / len) * (eff_inflate * fade);
                        p[0] += d.x;
                        p[2] += d.y;
                    }
                }
            }
        }
        if hair_collar_clearance_m > 0.0 {
            // Smoothly push lower hair cards (`y < 1.49 m`) outward away from the neck/collar axis
            // (`+8 mm`, or `+16 mm` when wearing a closed coat, ramped smoothly `1.50 -> 1.30 m`).
            const NECK_CENTER_Z: f32 = -0.015;
            for (p, n) in pos.iter_mut().zip(norms.iter()) {
                let y = p[1];
                if y >= 1.49 {
                    continue;
                }
                let t = ((1.50 - y) / 0.20).clamp(0.0, 1.0);
                let smooth = t * t * (3.0 - 2.0 * t);
                let radial = Vec2::new(p[0], p[2] - NECK_CENTER_Z);
                let dir = if radial.length_squared() > 1e-6 {
                    radial.normalize()
                } else {
                    Vec2::new(n[0], n[2]).normalize_or(Vec2::NEG_Y)
                };
                let push = hair_collar_clearance_m * smooth;
                p[0] += dir.x * push;
                p[2] += dir.y * push;
            }
        }
    }
}

/// Apply outward shell inflation (`inflate_m`) and optional lower-hair collar push in-place on a
/// wardrobe mesh's `POSITION` attribute without disturbing `COLOR_0` OGC cloth pin weights.
pub(crate) fn inflate_wardrobe_mesh_positions(
    mesh: &mut Mesh,
    inflate_m: f32,
    y_range: (f32, f32),
    hair_collar_clearance_m: f32,
) {
    inflate_wardrobe_mesh_positions_ext(mesh, inflate_m, y_range, hair_collar_clearance_m, 0.0);
}

/// Sanitize stray `COLOR_0.r == 1.0` pinned vertices on the bottom hem (`y < 0.65 m`) of long
/// coats & rain slickers (`24, 25, 30, 32`) so GPU OGC cloth wind doesn't snag & crease the
/// outer hem corner into an inverted dark fold.
pub(crate) fn sanitize_ogc_long_coat_hem_pins(mesh: &mut Mesh) {
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION).cloned()
    else {
        return;
    };
    let Some(colors) = mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR) else {
        return;
    };
    match colors {
        VertexAttributeValues::Float32x4(cols) => {
            for (p, c) in positions.iter().zip(cols.iter_mut()) {
                if p[1] < 0.65 && c[0] > 0.85 {
                    c[0] = 0.28;
                }
            }
        }
        VertexAttributeValues::Uint8x4(cols) => {
            for (p, c) in positions.iter().zip(cols.iter_mut()) {
                if p[1] < 0.65 && c[0] > 216 {
                    c[0] = 71;
                }
            }
        }
        _ => {}
    }
}

/// Plane-clip a non-morphing `WardrobeBottom` mesh strictly at `y <= clip_y` (splitting
/// straddling triangles cleanly with interpolated `POSITION`, `NORMAL`, `UV_0`, `JOINTS_0`, and
/// `WEIGHTS_0`) and smoothly tuck surviving vertices in `[tuck_start_y, clip_y]` radially inward
/// by `inward_tuck_m` so trousers continue seamlessly beneath coat/sweater hems with `0` gaps
/// while preserving deep radial clearance beneath outer garments.
///
/// When `back_cull_y` is `Some(y_back)` (e.g. seated `CLOSED_OUTER_BOTTOM_CULL_Y_M = 0.68 m`),
/// any rear/glute/hip triangle (`centroid.z <= 0.035`) touching `y >= y_back` is additionally
/// vertex-inclusively culled so `SitTable` hip flexion never pushes back-pelvis geometry through
/// seated sweaters or coats.
pub(crate) fn clip_and_tuck_wardrobe_bottom_mesh(
    mesh: &mut Mesh,
    clip_y: f32,
    tuck_start_y: f32,
    inward_tuck_m: f32,
    back_cull_y: Option<f32>,
    is_trouser_legs: bool,
) {
    let Some(VertexAttributeValues::Float32x3(mut positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION).cloned()
    else {
        return;
    };
    let Some(VertexAttributeValues::Float32x3(mut normals)) =
        mesh.attribute(Mesh::ATTRIBUTE_NORMAL).cloned()
    else {
        return;
    };
    let mut uvs = match mesh.attribute(Mesh::ATTRIBUTE_UV_0).cloned() {
        Some(VertexAttributeValues::Float32x2(v)) if v.len() == positions.len() => Some(v),
        _ => None,
    };
    let mut joints_u16 = match mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX).cloned() {
        Some(VertexAttributeValues::Uint16x4(v)) if v.len() == positions.len() => Some(v),
        _ => None,
    };
    let mut joints_u8 = match mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX).cloned() {
        Some(VertexAttributeValues::Uint8x4(v)) if v.len() == positions.len() => Some(v),
        _ => None,
    };
    let mut weights = match mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT).cloned() {
        Some(VertexAttributeValues::Float32x4(v)) if v.len() == positions.len() => Some(v),
        _ => None,
    };
    let raw_indices: Vec<u32> = match mesh.indices() {
        Some(Indices::U16(v)) => v.iter().map(|&i| u32::from(i)).collect(),
        Some(Indices::U32(v)) => v.clone(),
        None => return,
    };

    let mut new_indices: Vec<u32> = Vec::with_capacity(raw_indices.len());
    #[allow(clippy::too_many_arguments)]
    fn push_lerp_vert(
        positions: &mut Vec<[f32; 3]>,
        normals: &mut Vec<[f32; 3]>,
        uvs: &mut Option<Vec<[f32; 2]>>,
        joints_u16: &mut Option<Vec<[u16; 4]>>,
        joints_u8: &mut Option<Vec<[u8; 4]>>,
        weights: &mut Option<Vec<[f32; 4]>>,
        ia: usize,
        ib: usize,
        t: f32,
        clip_y: f32,
    ) -> u32 {
        let pa = positions[ia];
        let pb = positions[ib];
        let p = [
            pa[0] + (pb[0] - pa[0]) * t,
            clip_y,
            pa[2] + (pb[2] - pa[2]) * t,
        ];
        let na = Vec3::from_array(normals[ia]);
        let nb = Vec3::from_array(normals[ib]);
        let n = na.lerp(nb, t).normalize_or(Vec3::Z).to_array();
        let idx = positions.len() as u32;
        positions.push(p);
        normals.push(n);
        if let Some(uv_vec) = uvs.as_mut() {
            let ua = uv_vec[ia];
            let ub = uv_vec[ib];
            uv_vec.push([ua[0] + (ub[0] - ua[0]) * t, ua[1] + (ub[1] - ua[1]) * t]);
        }
        let near = if t < 0.5 { ia } else { ib };
        if let Some(j_vec) = joints_u16.as_mut() {
            j_vec.push(j_vec[near]);
        }
        if let Some(j_vec) = joints_u8.as_mut() {
            j_vec.push(j_vec[near]);
        }
        if let Some(w_vec) = weights.as_mut() {
            w_vec.push(w_vec[near]);
        }
        idx
    }

    let orig_len = positions.len();
    for tri in raw_indices.chunks_exact(3) {
        let i0 = tri[0] as usize;
        let i1 = tri[1] as usize;
        let i2 = tri[2] as usize;
        if i0 >= orig_len || i1 >= orig_len || i2 >= orig_len {
            continue;
        }
        let p0 = positions[i0];
        let p1 = positions[i1];
        let p2 = positions[i2];
        if let Some(yb) = back_cull_y {
            let cz = (p0[2] + p1[2] + p2[2]) / 3.0;
            let any_above = p0[1] >= yb || p1[1] >= yb || p2[1] >= yb;
            if cz <= 0.05 && any_above {
                continue;
            }
        }
        let in0 = p0[1] <= clip_y;
        let in1 = p1[1] <= clip_y;
        let in2 = p2[1] <= clip_y;
        let inside_count = usize::from(in0) + usize::from(in1) + usize::from(in2);
        match inside_count {
            0 => {}
            3 => new_indices.extend_from_slice(&[tri[0], tri[1], tri[2]]),
            1 => {
                // Rotate so `a` is the single vertex inside `y <= clip_y`, preserving CCW winding.
                let (a, b, c) = if in0 {
                    (i0, i1, i2)
                } else if in1 {
                    (i1, i2, i0)
                } else {
                    (i2, i0, i1)
                };
                let ya = positions[a][1];
                let yb = positions[b][1];
                let yc = positions[c][1];
                let tab = ((clip_y - ya) / (yb - ya).max(1e-6)).clamp(0.0, 1.0);
                let tac = ((clip_y - ya) / (yc - ya).max(1e-6)).clamp(0.0, 1.0);
                let mab = push_lerp_vert(
                    &mut positions,
                    &mut normals,
                    &mut uvs,
                    &mut joints_u16,
                    &mut joints_u8,
                    &mut weights,
                    a,
                    b,
                    tab,
                    clip_y,
                );
                let mac = push_lerp_vert(
                    &mut positions,
                    &mut normals,
                    &mut uvs,
                    &mut joints_u16,
                    &mut joints_u8,
                    &mut weights,
                    a,
                    c,
                    tac,
                    clip_y,
                );
                new_indices.extend_from_slice(&[a as u32, mab, mac]);
            }
            2 => {
                // Rotate so `c` is the single vertex outside `y > clip_y`, preserving CCW winding.
                let (a, b, c) = if !in0 {
                    (i1, i2, i0)
                } else if !in1 {
                    (i2, i0, i1)
                } else {
                    (i0, i1, i2)
                };
                let ya = positions[a][1];
                let yb = positions[b][1];
                let yc = positions[c][1];
                let tac = ((clip_y - ya) / (yc - ya).max(1e-6)).clamp(0.0, 1.0);
                let tbc = ((clip_y - yb) / (yc - yb).max(1e-6)).clamp(0.0, 1.0);
                let mac = push_lerp_vert(
                    &mut positions,
                    &mut normals,
                    &mut uvs,
                    &mut joints_u16,
                    &mut joints_u8,
                    &mut weights,
                    a,
                    c,
                    tac,
                    clip_y,
                );
                let mbc = push_lerp_vert(
                    &mut positions,
                    &mut normals,
                    &mut uvs,
                    &mut joints_u16,
                    &mut joints_u8,
                    &mut weights,
                    b,
                    c,
                    tbc,
                    clip_y,
                );
                new_indices.extend_from_slice(&[a as u32, b as u32, mbc, a as u32, mbc, mac]);
            }
            _ => {}
        }
    }

    // Smoothly tuck surviving upper overlap vertices radially inward so they stay deeply nested
    // inside the outer coat/sweater hem without exposing any gap below the hem.
    if inward_tuck_m > 0.0 && clip_y > tuck_start_y + 1e-3 {
        let span = clip_y - tuck_start_y;
        for p in &mut positions {
            let y = p[1];
            if y <= tuck_start_y || y > clip_y + 1e-4 {
                continue;
            }
            let t = ((y - tuck_start_y) / span).clamp(0.0, 1.0);
            let smooth = t * t * (3.0 - 2.0 * t);
            let axis_x = if is_trouser_legs && p[0].abs() > 0.02 {
                p[0].signum() * 0.095
            } else {
                0.0
            };
            let radial = Vec2::new(p[0] - axis_x, p[2]);
            let rlen = radial.length();
            if rlen > 0.025 {
                let step = (inward_tuck_m * smooth).min(rlen * 0.22);
                let dir = radial / rlen;
                p[0] -= dir.x * step;
                p[2] -= dir.y * step;
            }
        }
    }

    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    if let Some(uv_vec) = uvs {
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv_vec);
    }
    if let Some(j_vec) = joints_u16 {
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(j_vec),
        );
    } else if let Some(j_vec) = joints_u8 {
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint8x4(j_vec),
        );
    }
    if let Some(w_vec) = weights {
        mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, w_vec);
    }
    let _ = mesh.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
    mesh.insert_indices(Indices::U32(new_indices));
    let _ = ensure_character_tangents(mesh);
}

#[allow(clippy::too_many_arguments)]
fn prepare_clean_wardrobe_mesh_ext(
    base: &Mesh,
    inflate_m: f32,
    y_range: (f32, f32),
    cull_y_range: Option<(f32, f32)>,
    cull_any_vertex: bool,
    extra_any_cull_y_range: Option<(f32, f32)>,
    hair_collar_clearance_m: f32,
    remap_to_lod1: bool,
) -> Mesh {
    let mut out = base.clone();
    let _ = out.remove_attribute(Mesh::ATTRIBUTE_COLOR);

    if let Some((cy_min, cy_max)) = cull_y_range {
        if cull_any_vertex {
            let _ = cull_mesh_triangles_in_y_band_any_vertex(&mut out, cy_min, cy_max, None, None);
        } else {
            let _ = cull_mesh_triangles_in_y_band(&mut out, cy_min, cy_max, None);
        }
    }
    if let Some((ey_min, ey_max)) = extra_any_cull_y_range {
        let _ = cull_mesh_triangles_in_y_band_any_vertex(&mut out, ey_min, ey_max, None, None);
    }

    inflate_wardrobe_mesh_positions(&mut out, inflate_m, y_range, hair_collar_clearance_m);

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

/// Compatibility radius constant (`m`) retained for critic/telemetry parity after direct
/// `spawn_canonical_cc0_actor` transit/clerk migration.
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

/// Universal pickable resident/NPC identifier attached to indoor `figure::Person.root`
/// (`inhabited.rs`, both ISO & ArchViz), `SimCastActor` (living-world & showcase), and `CrowdCC0`
/// entities so LMB ray-picking and hover inspection work identically in ISO and ArchViz modes.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PickableResidentId(pub u64);

/// Deterministic showcase actor ID (bit 63 set so it never collides with live `AgentStore` IDs).
pub fn showcase_pickable_id(actor_key: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for &b in actor_key.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3_u64);
    }
    0x8000_0000_0000_0000_u64 | (h & 0x7fff_ffff_ffff_ffff_u64)
}

/// Returns `true` for groceries, food, beverages, toiletries, pharmacy goods, and daily-life
/// purchases carried home in a physical `WovenMarketTote` instead of a generic leather briefcase.
pub const fn is_market_tote_item(item: sandbox_world::stock::ItemKind) -> bool {
    use sandbox_world::stock::ItemKind;
    matches!(
        item,
        ItemKind::Bread
            | ItemKind::Apple
            | ItemKind::Beans
            | ItemKind::Tea
            | ItemKind::Soap
            | ItemKind::Bandage
            | ItemKind::Antiseptic
            | ItemKind::Preserves
            | ItemKind::Popcorn
            | ItemKind::Ham
            | ItemKind::Bacon
            | ItemKind::Egg
            | ItemKind::Orange
            | ItemKind::SaladGreens
            | ItemKind::Mushrooms
            | ItemKind::CoffeeGrounds
            | ItemKind::OrangeJuice
            | ItemKind::PreparedBreakfast
            | ItemKind::ConvenienceSandwich
            | ItemKind::Toothbrush
            | ItemKind::Milk
            | ItemKind::Meat
            | ItemKind::BlankPaper
            | ItemKind::FruitMash
            | ItemKind::Cloth
            | ItemKind::CornGrain
            | ItemKind::FishFillet
            | ItemKind::PastaPack
            | ItemKind::CraftSoda
            | ItemKind::PastryBox
            | ItemKind::OliveOil
            | ItemKind::ColdMedicine
            | ItemKind::Shampoo
            | ItemKind::Detergent
            | ItemKind::WinterCoat
            | ItemKind::RainBoots
            | ItemKind::Umbrella
            | ItemKind::BedLinens
            | ItemKind::CutFlowers
    )
}

/// Resolve the bone-socketed hand prop for a living or crowd NPC from their carried `ItemKind`
/// and active `ActorPosture` (`0` extra draw calls when returning `ActorHeldProp::None`).
pub const fn held_prop_for_carried_item(
    item: Option<sandbox_world::stock::ItemKind>,
    posture: ActorPosture,
) -> ActorHeldProp {
    use sandbox_world::stock::ItemKind;
    if matches!(
        posture,
        ActorPosture::UseToilet
            | ActorPosture::TakeShower
            | ActorPosture::WashHands
            | ActorPosture::SupineBed
    ) {
        return ActorHeldProp::None;
    }
    if let Some(kind) = item {
        if is_market_tote_item(kind) {
            return ActorHeldProp::WovenMarketTote;
        }
        return match kind {
            ItemKind::ReferenceBook
            | ItemKind::PictureBook
            | ItemKind::Magazine
            | ItemKind::Paperback
            | ItemKind::PhotoBook
            | ItemKind::ReadingGuide
            | ItemKind::Notebook
            | ItemKind::LocalNewspaper
            | ItemKind::DailyNewspaper => ActorHeldProp::OpenBook,
            ItemKind::BrewedCoffee | ItemKind::StonewareMug | ItemKind::GlazedBowl => {
                ActorHeldProp::EspressoCup
            }
            ItemKind::MokaPot
            | ItemKind::CeramicPlate
            | ItemKind::EarthenwareJug
            | ItemKind::CastIronPan => ActorHeldProp::CastIronSkillet,
            ItemKind::LightBulb | ItemKind::BatteryPack | ItemKind::Igniter => {
                ActorHeldProp::BrassLantern
            }
            _ => ActorHeldProp::Briefcase,
        };
    }
    match posture {
        ActorPosture::SitReading => ActorHeldProp::OpenBook,
        ActorPosture::CarryBag => ActorHeldProp::WovenMarketTote,
        ActorPosture::OperateMachine
        | ActorPosture::ShopBrowse
        | ActorPosture::EntertainCheer
        | ActorPosture::CleanSweep
        | ActorPosture::TreatPatient
        | ActorPosture::CookStove
        | ActorPosture::RepairUtility => ActorHeldProp::None,
        _ => ActorHeldProp::from_posture(posture),
    }
}

/// Optional biomech pose refinement for transit vehicle drivers/pilots, cart-pushing porters,
/// and Wave 6 shelf-restocking / freight-dispatching workers without mutating `SimCastActor` fields.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum Cc0PoseHint {
    #[default]
    None,
    DriveVehicle,
    PushCart,
    RestockShelf,
    DispatchFreight,
}

/// Returns `true` for active occupational labor postures (including Wave 6 `CleanSweep`,
/// `TreatPatient`, `CookStove`, and `RepairUtility`).
#[inline]
pub(crate) const fn is_working_posture(posture: ActorPosture) -> bool {
    matches!(
        posture,
        ActorPosture::WorkTending
            | ActorPosture::OperateMachine
            | ActorPosture::CleanSweep
            | ActorPosture::TreatPatient
            | ActorPosture::CookStove
            | ActorPosture::RepairUtility
    )
}

/// Derive a Wave 6 `Cc0PoseHint` refinement from a live `sandbox_world::agents::atomic_code`.
#[inline]
pub(crate) const fn pose_hint_for_atomic_code(code: u8) -> Cc0PoseHint {
    use sandbox_world::agents::atomic_code as ac;
    match code {
        ac::RESTOCK_SHELF => Cc0PoseHint::RestockShelf,
        ac::DISPATCH_FREIGHT => Cc0PoseHint::DispatchFreight,
        _ => Cc0PoseHint::None,
    }
}

/// Live labor role & atomic action context attached alongside `SimCastActor` on living residents
/// and crowd NPCs to drive role-authentic workwear and lazy hand tools without breaking external
/// `SimCastActor` struct literals.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActorLaborContext {
    pub work_role_code: u8,
    pub current_atomic: u8,
}

/// One observed living-world [`sandbox_world::inhabitants::Resident`] projected onto canonical
/// CC0 v3 actors across ISO, ArchViz, hospital patients, and bed-resting residents.
#[derive(Clone, Debug)]
pub struct ObservedLivingResident {
    pub resident_id: u64,
    pub dna: ResidentDNA,
    pub posture: ActorPosture,
    pub held_prop: ActorHeldProp,
    pub carrying_item: Option<sandbox_world::stock::ItemKind>,
    pub sleeping: bool,
    pub is_patient: bool,
    pub current_atomic: u8,
    pub work_role_code: u8,
    pub world_pos: Vec3,
    pub yaw_rad: f32,
    pub phase_offset_s: f32,
    pub visible: bool,
    pub working: bool,
    pub seat_affordance: Option<FurnAffordanceSDF>,
    pub nearby_furn_sdfs: Vec<FurnAffordanceSDF>,
    pub wardrobe_override: Option<AssembledWardrobeSpec>,
}

/// Live bridge written by `assembly_view::inhabited::sync` (`Update`) and consumed by
/// `CharacterCastPlugin` (`PostUpdate`) to render living-world residents with canonical CC0 v3 rigs.
#[derive(Resource, Default, Debug)]
pub struct LivingResidentCastBridge {
    pub active: bool,
    pub residents: Vec<ObservedLivingResident>,
    pub(crate) contacts: rustc_hash::FxHashMap<u64, crate::explorer_figure::PlayerCc0Pose>,
}

/// Marker identifying canonical sculpted CC0 v3 (`72j`/`38j`) procedural character rigs.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Cc0ProceduralRig;

/// Deterministic mapping from a 64-byte `ResidentDNA` onto an archetype tag for legacy telemetry.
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

/// Attached to every live rigged character entity (player, living-world, transit, showcase, or crowd).
#[derive(Component, Clone, Debug)]
pub struct SimCastActor {
    pub actor_key: String,
    pub archetype: ActorArchetype,
    pub dna: ResidentDNA,
    pub is_lod0: bool,
    pub desired_posture: ActorPosture,
    pub active_posture: Option<ActorPosture>,
    pub pose_hint: Cc0PoseHint,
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
    /// Optional explicit modular wardrobe override (used by unified player `ClothingState`,
    /// hospital patient gowns, or custom role uniforms).
    pub wardrobe_override: Option<AssembledWardrobeSpec>,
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
        | ActorPosture::RestStretch
        | ActorPosture::UseToilet
        | ActorPosture::TakeShower
        | ActorPosture::WashHands
        | ActorPosture::SupineBed
        | ActorPosture::OperateMachine
        | ActorPosture::ShopBrowse
        | ActorPosture::EntertainCheer
        | ActorPosture::CleanSweep
        | ActorPosture::TreatPatient
        | ActorPosture::CookStove
        | ActorPosture::RepairUtility => idle_detune.clamp(0.88, 1.12),
    }
}

#[derive(Component, Clone, Copy, Debug)]
pub struct LivingResidentActorRoot(pub u64);

/// Marker attached to the ONE unified CC0 v3 `LOD0` player entity across both ISO and ArchViz
/// (used by `shop_performance`, `shop_contact`, and excluded from NPC `drive_cc0_skeletal_biomech`).
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct PlayerCastActorRoot;

#[derive(Component)]
struct CrowdCc0ActorTag;

/// Marker indicating an actor spawned with the hero `cc0_human_v3_sculpt_lod0.glb` (`72`-joint)
/// rig so living-resident & crowd transitions can detect `LOD0 <-> LOD1 <-> LOD2` tier changes.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Cc0Lod0Rig;

/// Marker indicating an actor spawned with the lightweight distant `cc0_human_v3_sculpt_lod2.glb`
/// rig (`38`-joint skeleton matching `LOD1`).
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Cc0Lod2Rig;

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
struct ThirdPlace2KAnchor(worldgen::Point, u64);

#[derive(Component)]
struct ActorFootwearAttached {
    owner: Entity,
    contact: Option<Entity>,
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct ModularWardrobeAttached;

/// Tag placed on spawned modular garment/hair/footwear child entities so recycled crowd rigs
/// or player wardrobe changes cleanly despawn only old wardrobe meshes while preserving their
/// live skeleton hierarchy.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct WardrobeAttachedGarment;

/// Preserves the pristine un-culled glTF body mesh handle on a `CC0Human*Body` entity so pool
/// recycling across trousers/shorts/skirts always regenerates occlusion from the full mesh.
#[derive(Component, Clone)]
struct Cc0OriginalBodyMesh(Handle<Mesh>);

/// Retry / rebuild marker so `assemble_resident_wardrobe_meshes` only scans newly added
/// `SkinnedMesh` entities or explicit pending rebuilds (0 per-frame scans of world chunks!).
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct PendingActorWardrobeRebuild;

/// Retry / rebuild marker so `polish_v35_character_materials` only scans newly added `Mesh3d` /
/// `MeshMaterial3d` entities or explicit pending rebuilds (0 per-frame scans of 30k+ world meshes!).
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct PendingActorMaterialPolish;

/// Lightweight candidate tag recorded on ALL CC0 `R_Hand`/`L_Hand` bones (Protagonist AND NPCs!)
/// so unified hand prop meshes (`UnifiedPropKind`, `47 <= 64` bits) spawn LAZILY only when needed!
#[derive(Component, Clone, Copy, Debug)]
struct Cc0HandSocketCandidate {
    actor_ent: Entity,
    is_right: bool,
    spawned_mask: u64,
}

#[derive(Component)]
struct Cc0AnimPaused;

#[derive(Component, Clone, Copy, Debug)]
struct Cc0Lod0MorphTarget(Entity);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cc0BoneRole {
    Hips,
    Spine,
    Spine1,
    ChestOrSpine2,
    LClavicle,
    RClavicle,
    Neck,
    Head,
    Eye,
    Jaw,
    LThigh,
    RThigh,
    LShin,
    RShin,
    LFoot,
    RFoot,
    LToe,
    RToe,
    LUpperArm,
    RUpperArm,
    LForearm,
    RForearm,
    LHand,
    RHand,
    /// Relaxed articulated finger bone (`digit`: 0=Thumb, 1=Index, 2=Middle, 3=Ring, 4=Pinky; `phalanx`: 1..=3).
    LFinger {
        digit: u8,
        phalanx: u8,
    },
    RFinger {
        digit: u8,
        phalanx: u8,
    },
}

impl Cc0BoneRole {
    pub(crate) fn from_name(n: &str) -> Option<Self> {
        match n {
            "Hips" => Some(Self::Hips),
            "Spine" => Some(Self::Spine),
            "Spine1" => Some(Self::Spine1),
            "Spine2" | "Chest" => Some(Self::ChestOrSpine2),
            "L_Shoulder" | "L_Clavicle" => Some(Self::LClavicle),
            "R_Shoulder" | "R_Clavicle" => Some(Self::RClavicle),
            "Neck" | "Neck1" => Some(Self::Neck),
            "Head" => Some(Self::Head),
            "L_Eye" | "R_Eye" => Some(Self::Eye),
            "Jaw" => Some(Self::Jaw),
            "L_Thigh" => Some(Self::LThigh),
            "R_Thigh" => Some(Self::RThigh),
            "L_Shin" => Some(Self::LShin),
            "R_Shin" => Some(Self::RShin),
            "L_Foot" => Some(Self::LFoot),
            "R_Foot" => Some(Self::RFoot),
            "L_ToeBase" | "L_Toe" => Some(Self::LToe),
            "R_ToeBase" | "R_Toe" => Some(Self::RToe),
            "L_UpperArm" => Some(Self::LUpperArm),
            "R_UpperArm" => Some(Self::RUpperArm),
            "L_Forearm" => Some(Self::LForearm),
            "R_Forearm" => Some(Self::RForearm),
            "L_Hand" => Some(Self::LHand),
            "R_Hand" => Some(Self::RHand),
            "L_Thumb1" => Some(Self::LFinger {
                digit: 0,
                phalanx: 1,
            }),
            "L_Thumb2" => Some(Self::LFinger {
                digit: 0,
                phalanx: 2,
            }),
            "L_Thumb3" => Some(Self::LFinger {
                digit: 0,
                phalanx: 3,
            }),
            "L_Index1" => Some(Self::LFinger {
                digit: 1,
                phalanx: 1,
            }),
            "L_Index2" => Some(Self::LFinger {
                digit: 1,
                phalanx: 2,
            }),
            "L_Index3" => Some(Self::LFinger {
                digit: 1,
                phalanx: 3,
            }),
            "L_Middle1" => Some(Self::LFinger {
                digit: 2,
                phalanx: 1,
            }),
            "L_Middle2" => Some(Self::LFinger {
                digit: 2,
                phalanx: 2,
            }),
            "L_Middle3" => Some(Self::LFinger {
                digit: 2,
                phalanx: 3,
            }),
            "L_Ring1" => Some(Self::LFinger {
                digit: 3,
                phalanx: 1,
            }),
            "L_Ring2" => Some(Self::LFinger {
                digit: 3,
                phalanx: 2,
            }),
            "L_Ring3" => Some(Self::LFinger {
                digit: 3,
                phalanx: 3,
            }),
            "L_Pinky1" => Some(Self::LFinger {
                digit: 4,
                phalanx: 1,
            }),
            "L_Pinky2" => Some(Self::LFinger {
                digit: 4,
                phalanx: 2,
            }),
            "L_Pinky3" => Some(Self::LFinger {
                digit: 4,
                phalanx: 3,
            }),
            "R_Thumb1" => Some(Self::RFinger {
                digit: 0,
                phalanx: 1,
            }),
            "R_Thumb2" => Some(Self::RFinger {
                digit: 0,
                phalanx: 2,
            }),
            "R_Thumb3" => Some(Self::RFinger {
                digit: 0,
                phalanx: 3,
            }),
            "R_Index1" => Some(Self::RFinger {
                digit: 1,
                phalanx: 1,
            }),
            "R_Index2" => Some(Self::RFinger {
                digit: 1,
                phalanx: 2,
            }),
            "R_Index3" => Some(Self::RFinger {
                digit: 1,
                phalanx: 3,
            }),
            "R_Middle1" => Some(Self::RFinger {
                digit: 2,
                phalanx: 1,
            }),
            "R_Middle2" => Some(Self::RFinger {
                digit: 2,
                phalanx: 2,
            }),
            "R_Middle3" => Some(Self::RFinger {
                digit: 2,
                phalanx: 3,
            }),
            "R_Ring1" => Some(Self::RFinger {
                digit: 3,
                phalanx: 1,
            }),
            "R_Ring2" => Some(Self::RFinger {
                digit: 3,
                phalanx: 2,
            }),
            "R_Ring3" => Some(Self::RFinger {
                digit: 3,
                phalanx: 3,
            }),
            "R_Pinky1" => Some(Self::RFinger {
                digit: 4,
                phalanx: 1,
            }),
            "R_Pinky2" => Some(Self::RFinger {
                digit: 4,
                phalanx: 2,
            }),
            "R_Pinky3" => Some(Self::RFinger {
                digit: 4,
                phalanx: 3,
            }),
            _ => None,
        }
    }

    /// Core visible skeletal joints driven on mid-distance `LOD1`/`LOD2` crowd rigs (`14` bones
    /// instead of `34–54`, eliminating per-frame ECS iteration & propagation on sub-pixel fingers).
    #[inline]
    pub(crate) fn is_lod1_core(self) -> bool {
        matches!(
            self,
            Self::Hips
                | Self::Spine
                | Self::ChestOrSpine2
                | Self::Head
                | Self::LThigh
                | Self::RThigh
                | Self::LShin
                | Self::RShin
                | Self::LFoot
                | Self::RFoot
                | Self::LUpperArm
                | Self::RUpperArm
                | Self::LForearm
                | Self::RForearm
        )
    }
}

#[derive(Component, Clone, Copy, Debug)]
struct Cc0BoneRest {
    actor_ent: Entity,
    role: Cc0BoneRole,
    rot: Quat,
    rest_world_rot: Quat,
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

/// Action-grounded `v44`–Wave 6 physical PBR hand props attached directly to live `R_Hand`/`L_Hand` bones.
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
    BroomMop,
    MedicalClipboard,
    UtilityWrench,
    SupplyCrate,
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

    #[inline]
    pub const fn bit(self) -> u16 {
        1u16 << (self as u16)
    }
}

/// Resolve the active bone-socketed physical hand prop for a `SimCastActor`, honoring explicit
/// `ActorHeldProp` items first and falling back to Wave 6 labor tools (`BroomMop`,
/// `MedicalClipboard`, `CastIronSkillet`, `UtilityWrench`, `SupplyCrate`) driven by live
/// `ActorPosture`, `Cc0PoseHint`, and `ActorLaborContext::current_atomic`.
pub fn resolve_actor_held_prop_kind(
    actor: &SimCastActor,
    labor_ctx: Option<&ActorLaborContext>,
) -> Option<HeldPropKind> {
    use sandbox_world::agents::atomic_code as ac;
    if actor.desired_held_prop != ActorHeldProp::None {
        return HeldPropKind::from_actor_prop(actor.desired_held_prop);
    }
    match actor.desired_posture {
        ActorPosture::CleanSweep => return Some(HeldPropKind::BroomMop),
        ActorPosture::TreatPatient => return Some(HeldPropKind::MedicalClipboard),
        ActorPosture::CookStove => return Some(HeldPropKind::CastIronSkillet),
        ActorPosture::RepairUtility => return Some(HeldPropKind::UtilityWrench),
        _ => {}
    }
    match actor.pose_hint {
        Cc0PoseHint::RestockShelf | Cc0PoseHint::DispatchFreight => {
            return Some(HeldPropKind::SupplyCrate);
        }
        _ => {}
    }
    match labor_ctx.map_or(0, |c| c.current_atomic) {
        ac::CLEAN_RESTROOM => Some(HeldPropKind::BroomMop),
        ac::TREAT_PATIENT => Some(HeldPropKind::MedicalClipboard),
        ac::COOK_STOVE => Some(HeldPropKind::CastIronSkillet),
        ac::REPAIR_UTILITY => Some(HeldPropKind::UtilityWrench),
        ac::RESTOCK_SHELF | ac::DISPATCH_FREIGHT => Some(HeldPropKind::SupplyCrate),
        _ => None,
    }
}

/// Normalize any merged `RoutinePropKind` alias onto its canonical lazy CGI hand prop (`0..=17`)
/// so every SKU trigger & routine prop renders cleanly with `0 B` extra texture VRAM.
#[inline]
pub const fn canonical_unified_hand_prop(prop: UnifiedPropKind) -> UnifiedPropKind {
    match prop {
        UnifiedPropKind::CoffeeMugLeft => UnifiedPropKind::EspressoCup,
        UnifiedPropKind::GroceryBag => UnifiedPropKind::WovenMarketTote,
        UnifiedPropKind::Clipboard => UnifiedPropKind::MedicalClipboard,
        UnifiedPropKind::MokaPot | UnifiedPropKind::Spatula => UnifiedPropKind::CastIronSkillet,
        UnifiedPropKind::Fork => UnifiedPropKind::WoodenTastingSpoon,
        UnifiedPropKind::PrepHam
        | UnifiedPropKind::PrepBacon
        | UnifiedPropKind::PrepGrilledToast
        | UnifiedPropKind::PrepOrangeJuice
        | UnifiedPropKind::PrepSimpleSalad
        | UnifiedPropKind::PrepFriedMushrooms
        | UnifiedPropKind::PrepSandwich
        | UnifiedPropKind::PlateHam
        | UnifiedPropKind::PlateBacon
        | UnifiedPropKind::PlateGrilledToast
        | UnifiedPropKind::PlateOrangeJuice
        | UnifiedPropKind::PlateSimpleSalad
        | UnifiedPropKind::PlateFriedMushrooms
        | UnifiedPropKind::PlateSandwich
        | UnifiedPropKind::BreakfastPlate => UnifiedPropKind::WovenMarketTote,
        UnifiedPropKind::Pen
        | UnifiedPropKind::Handheld
        | UnifiedPropKind::Toothbrush
        | UnifiedPropKind::Microphone
        | UnifiedPropKind::Dumbbell
        | UnifiedPropKind::LeftDumbbell
        | UnifiedPropKind::Headphones
        | UnifiedPropKind::ShowerMist => UnifiedPropKind::Briefcase,
        other => other,
    }
}

/// Resolve the unified lazy hand prop ([`UnifiedPropKind`]) for ANY actor (`Protagonist` or
/// `NPC`), prioritizing live per-SKU gesture overlays (`UmbrellaCanopy`, `BeverageBottle`,
/// `FlowerBouquet`, `MedicinePackBottle`, etc.) before falling back to carried/labor props.
pub fn resolve_actor_unified_prop_kind(
    actor: &SimCastActor,
    labor_ctx: Option<&ActorLaborContext>,
    gesture_opt: Option<&SkuGestureOverlay>,
    is_player: bool,
) -> Option<UnifiedPropKind> {
    if let Some(g) = gesture_opt
        && g.active
        && let Some(p) = g.prop
    {
        return Some(canonical_unified_hand_prop(p));
    }
    if is_player {
        // Protagonist's baseline routine props (mug/plate/book/bag) render via `explorer_skin`,
        // while explicit SKU props (`UmbrellaCanopy`, `BeverageBottle`, `FlowerBouquet`,
        // `MedicinePackBottle`) and checkout/offer handoffs render via this unified lazy spawner!
        return UnifiedPropKind::from_actor_prop(actor.desired_held_prop)
            .map(canonical_unified_hand_prop);
    }
    resolve_actor_held_prop_kind(actor, labor_ctx)
        .map(UnifiedPropKind::from_held_prop)
        .map(canonical_unified_hand_prop)
}

/// Liquid precipitation regimes that trigger outdoor rain umbrellas & raincoats (excludes `Snow`).
#[inline]
pub(crate) const fn is_liquid_rain(precip: PrecipitationState) -> bool {
    matches!(
        precip,
        PrecipitationState::LightRain | PrecipitationState::Rain | PrecipitationState::HeavyStorm
    )
}

/// Deterministic ~60% umbrella vs ~40% raincoat split for outdoor synthetic crowd rainwalkers.
#[inline]
pub(crate) const fn synthetic_actor_carries_umbrella(dna: ResidentDNA) -> bool {
    (dna.seed % 10) < 6
}

/// Curated 8-swatch European rain-street umbrella canopy palette (`>= 0.245` sRGB, `0 B` texture VRAM).
const UMBRELLA_CANOPY_SWATCHES: [[f32; 3]; 8] = [
    [0.245, 0.340, 0.520], // Slate navy
    [0.580, 0.250, 0.285], // Burgundy crimson
    [0.250, 0.440, 0.340], // Pine forest
    [0.740, 0.560, 0.250], // Mustard ochre
    [0.430, 0.275, 0.460], // Plum aubergine
    [0.260, 0.480, 0.520], // Coastal teal
    [0.320, 0.340, 0.380], // Graphite slate
    [0.260, 0.420, 0.660], // Cobalt blue
];

#[inline]
pub(crate) const fn umbrella_canopy_swatch_idx(dna: ResidentDNA) -> usize {
    ((dna.seed >> 4) as usize) % UMBRELLA_CANOPY_SWATCHES.len()
}

/// Per-DNA umbrella canopy RGB tint (paired with zero-VRAM shared untextured `StandardMaterial`s).
#[inline]
pub(crate) const fn umbrella_canopy_tint_for_dna(dna: ResidentDNA) -> [f32; 3] {
    UMBRELLA_CANOPY_SWATCHES[umbrella_canopy_swatch_idx(dna)]
}

/// Curated 4-swatch weatherproof rain slicker colors for outdoor non-umbrella rainwalkers (slot `30`).
const RAINCOAT_SLICKER_SWATCHES: [[f32; 3]; 4] = [
    [0.780, 0.610, 0.245], // Classic yellow rain slicker
    [0.340, 0.440, 0.310], // Waxed olive mac
    [0.250, 0.340, 0.490], // Maritime navy oilskin
    [0.640, 0.340, 0.270], // Brick-terracotta rain anorak
];

/// Evaluate outdoor weather exposure PER ACTOR from its render-local world position (never
/// coupling NPCs to the protagonist's `world.is_indoors()` shelter status!).
pub(crate) fn is_actor_outdoors_at_pos(
    world: &Sandbox,
    render_origin: Point,
    render_pos: Vec3,
    is_player: bool,
) -> bool {
    if is_player {
        return !world.is_indoors() && world.player_level() >= 0;
    }
    if !render_pos.is_finite() {
        return false;
    }
    let pt = Point::new(
        render_origin.x.saturating_add(render_pos.x.round() as i32),
        render_origin.y.saturating_add(render_pos.z.round() as i32),
    );
    if world.tile(pt).terrain == worldgen::Terrain::Floor {
        return false;
    }
    if world.effective_building_id_at(pt).is_some() {
        return false;
    }
    if let WorldSource::Region(region) = world.worldgen()
        && (region.non_grid_building_at_door_or_interior(pt).is_some()
            || region.point_blocked_by_non_grid_building(pt, world.pinned_legacy_building()))
    {
        return false;
    }
    true
}

/// Canonical per-actor rain-umbrella policy covering protagonist, living residents
/// (`LivingResidentActorRoot -> slot_for_stable_id`), and synthetic crowd actors (`id >= 0xC000...`
/// or `agent_slot == None`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn actor_should_raise_umbrella_in_rain(
    world: &Sandbox,
    render_origin: Point,
    render_pos: Vec3,
    dna: ResidentDNA,
    posture: ActorPosture,
    is_player: bool,
    is_crowd: bool,
    resident_stable_id: Option<u64>,
    pickable_id: Option<u64>,
    sim_link: Option<sandbox_world::agents::AgentId>,
) -> bool {
    if !is_liquid_rain(world.weather().precipitation_state) {
        return false;
    }
    if matches!(
        posture,
        ActorPosture::SitTable
            | ActorPosture::SitReading
            | ActorPosture::UseToilet
            | ActorPosture::SupineBed
            | ActorPosture::TakeShower
    ) {
        return false;
    }
    if !is_actor_outdoors_at_pos(world, render_origin, render_pos, is_player) {
        return false;
    }
    if is_player {
        let aid = world.active_protagonist_id();
        return world.agent_bag_item_count(aid, sandbox_world::stock::ItemKind::Umbrella) > 0;
    }
    let is_synthetic_sentinel = pickable_id.is_some_and(|id| id >= 0xC000_0000_0000_0000);
    if is_synthetic_sentinel {
        return synthetic_actor_carries_umbrella(dna);
    }
    let resolved_agent = resident_stable_id
        .and_then(|sid| world.agent_store().slot_for_stable_id(sid))
        .or_else(|| sim_link.filter(|&aid| world.agent_store().is_alive(aid)));
    if let Some(aid) = resolved_agent {
        world.agent_bag_item_count(aid, sandbox_world::stock::ItemKind::Umbrella) > 0
    } else if is_crowd {
        synthetic_actor_carries_umbrella(dna)
    } else {
        false
    }
}

/// Umbrella canopy dome radius (`m`).
pub(crate) const UMBRELLA_CANOPY_RADIUS_M: f32 = 0.48;
/// Umbrella canopy dome height (`m`, rim to apex).
pub(crate) const UMBRELLA_CANOPY_HEIGHT_M: f32 = 0.16;
/// Lifted umbrella shaft length (`m`) connecting handle cleanly up to the overhead dome hub.
pub(crate) const UMBRELLA_SHAFT_LENGTH_M: f32 = 1.00;
/// Umbrella shaft vertical center offset (`m`) above the gripped handle origin.
pub(crate) const UMBRELLA_SHAFT_CENTER_OFFSET_Y_M: f32 = 0.49;
/// Umbrella canopy rim vertical offset (`m`) above the gripped handle origin (`+0.21 m` lift
/// over legacy `0.66 m` so the canopy clears hair crowns with zero face/shoulder clipping).
pub(crate) const UMBRELLA_CANOPY_RIM_OFFSET_Y_M: f32 = 0.87;
/// Gentle natural forward rain tilt (`6.5° <= 12°`) around actor `+X`.
pub(crate) const UMBRELLA_UPRIGHT_FORWARD_TILT_RAD: f32 = 6.5_f32.to_radians();
/// Subtle inward crown-centering tilt (`4.0°`) toward actor `+X` (left / body centerline).
pub(crate) const UMBRELLA_INWARD_CENTER_TILT_RAD: f32 = 4.0_f32.to_radians();
/// Maximum allowed upright tilt angle (`deg`) for held rain umbrellas.
#[cfg(test)]
pub(crate) const UMBRELLA_MAX_UPRIGHT_TILT_DEG: f32 = 12.0;
/// Representative standing/walking `R_Hand` palm grip height (`m`) during `HoldUmbrella`.
#[cfg(test)]
pub(crate) const UMBRELLA_HELD_HAND_GRIP_Y_M: f32 = 1.24;
/// Standing CC0 avatar head/hair-crown top (`m`) (`1.718 m` scalp, `1.775 m` tallest hairstyle).
#[cfg(test)]
pub(crate) const STANDING_AVATAR_HEAD_TOP_Y_M: f32 = 1.78;

/// Desired actor-space orientation for a held rain umbrella: cleanly upright (`~7.6° <= 12°`)
/// with gentle forward tilt into rain and slight inward centering above the walker's hair crown.
#[inline]
pub(crate) fn desired_umbrella_actor_rotation() -> Quat {
    (Quat::from_rotation_x(UMBRELLA_UPRIGHT_FORWARD_TILT_RAD)
        * Quat::from_rotation_z(-UMBRELLA_INWARD_CENTER_TILT_RAD))
    .normalize()
}

/// Convert the live actor-space orientation of `R_Hand` into the exact `R_Hand`-local rotation
/// keeping the gripped umbrella handle aligned in the palm while holding the shaft & canopy
/// cleanly upright (`<= 12°`) above the walker's head across Protagonist, NPC, and all LODs.
#[inline]
pub(crate) fn compute_upright_umbrella_hand_local_rot(hand_actor_rot: Quat) -> Quat {
    (hand_actor_rot.inverse() * desired_umbrella_actor_rotation()).normalize()
}

/// Exact lowest vertical rim height (`m`, actor-local at `height_scale = 1.0`) across the entire
/// circular canopy rim of radius [`UMBRELLA_CANOPY_RADIUS_M`] for a given gripped hand elevation.
#[cfg(test)]
#[inline]
pub(crate) fn held_umbrella_min_canopy_rim_y_m(hand_grip_y_m: f32) -> f32 {
    let rot = desired_umbrella_actor_rotation();
    let up = rot * Vec3::Y;
    let rx = rot * Vec3::X;
    let rz = rot * Vec3::Z;
    let rim_dip = UMBRELLA_CANOPY_RADIUS_M * rx.y.hypot(rz.y);
    hand_grip_y_m + UMBRELLA_CANOPY_RIM_OFFSET_Y_M * up.y - rim_dip
}

/// Pure elevation combiner grounding outdoor shoes flush on BOTH terrain-relative plazas
/// (`plaza.base_y == 0.0`, e.g. `CivicPlaza` lifted onto DEM terrain in `chunk.rs` — including
/// negative coastal DEM elevations such as `raw_ty ≈ -0.35 m` on Seed 42!) AND elevated-DEM /
/// parcel-pad anchored terraces & plazas (`plaza.base_y != 0.0`), matching the draped
/// `CivicPlazaFlagstones2K` surface (`raw_ty + FLOOR + 0.202`) with zero shin slicing & zero float.
#[inline]
pub(crate) fn resolve_plaza_grounded_y_from_sample(
    plaza: worldgen::PlazaSurfaceSample,
    raw_ty: f32,
    base_surface_y: f32,
) -> f32 {
    if plaza.kind == worldgen::PlazaSurfaceKind::FlatTerrain {
        return base_surface_y;
    }
    if plaza.base_y == 0.0 {
        if plaza.walkable {
            let apron_pad = if plaza.kind == worldgen::PlazaSurfaceKind::PlazaOctagonApron {
                0.012
            } else {
                0.002
            };
            return raw_ty + plaza.slab_raise_m + apron_pad;
        }
        return raw_ty + sandbox_world::site_cast_sim::CIVIC_PLAZA_MASONRY_SLAB_Y;
    }
    let slab_base = plaza.base_y.max(raw_ty);
    if plaza.walkable {
        let apron_pad = if plaza.kind == worldgen::PlazaSurfaceKind::PlazaOctagonApron {
            0.012
        } else {
            0.002
        };
        let slab_top =
            (slab_base + plaza.slab_raise_m + apron_pad).max(plaza.surface_y + apron_pad);
        base_surface_y.max(slab_top)
    } else {
        base_surface_y.max(slab_base + sandbox_world::site_cast_sim::CIVIC_PLAZA_MASONRY_SLAB_Y)
    }
}

/// Resolve outdoor citizen/walker shoe-sole `Y` (`m`) cleanly flush onto Civic Plaza masonry
/// slabs, octagon aprons, non-grid sidewalks, parcel pads, and DEM terrain so pedestrians never
/// sink into or hover above draped flagstones across negative, zero, and positive DEM elevations.
pub(crate) fn resolve_outdoor_actor_grounded_y(
    world: &Sandbox,
    render_origin: Point,
    wx: f32,
    wz: f32,
    fallback_y: f32,
) -> f32 {
    let local_x = wx - render_origin.x as f32;
    let local_z = wz - render_origin.y as f32;
    let surf_y = crate::rendered_walkable_surface_y(world, render_origin, local_x, local_z);
    let raw_ty = crate::assembly_view::terrain_y(world, render_origin, local_x, local_z);
    let plaza = world.sample_plaza_or_terrace_surface([wx, wz]);
    let base_surface_y = if plaza.kind != worldgen::PlazaSurfaceKind::FlatTerrain {
        surf_y
    } else {
        fallback_y.max(surf_y)
    };
    resolve_plaza_grounded_y_from_sample(plaza, raw_ty, base_surface_y)
}

/// Cached procedural meshes for Wave 6 labor props + Wave 7 `#660` zero-VRAM per-SKU CGI props
/// (`UmbrellaCanopy`, `BeverageBottle`, `FlowerBouquet`, `MedicinePackBottle`) reusing existing
/// `HeldPropAssets` PBR `StandardMaterial` handles cleanly (`0 B` extra texture VRAM for `G6`!).
#[derive(Clone, Debug)]
struct LaborPropMeshes {
    broom_handle: Handle<Mesh>,
    broom_cap: Handle<Mesh>,
    broom_bristles: Handle<Mesh>,
    clipboard_board: Handle<Mesh>,
    clipboard_paper: Handle<Mesh>,
    clipboard_clip: Handle<Mesh>,
    cross_h: Handle<Mesh>,
    cross_v: Handle<Mesh>,
    wrench_shaft: Handle<Mesh>,
    wrench_jaw: Handle<Mesh>,
    crate_body: Handle<Mesh>,
    crate_band: Handle<Mesh>,
    crate_label: Handle<Mesh>,
    // Wave 7 Track B: 4 new zero-VRAM procedural CGI meshes (#660)
    umbrella_canopy: Handle<Mesh>,
    umbrella_shaft: Handle<Mesh>,
    umbrella_handle: Handle<Mesh>,
    umbrella_canopy_mats: Option<[Handle<StandardMaterial>; 8]>,
    bottle_body: Handle<Mesh>,
    bottle_neck: Handle<Mesh>,
    bottle_cap: Handle<Mesh>,
    bouquet_wrap: Handle<Mesh>,
    bouquet_stem: Handle<Mesh>,
    bouquet_bud: Handle<Mesh>,
    med_box: Handle<Mesh>,
    med_vial: Handle<Mesh>,
    med_cap: Handle<Mesh>,
}

impl LaborPropMeshes {
    fn build(meshes: &mut Assets<Mesh>) -> Self {
        Self {
            broom_handle: meshes.add(Cylinder::new(0.014, 1.24)),
            broom_cap: meshes.add(Cuboid::new(0.24, 0.044, 0.042)),
            broom_bristles: meshes.add(Cuboid::new(0.26, 0.11, 0.054)),
            clipboard_board: meshes.add(Cuboid::new(0.21, 0.012, 0.28)),
            clipboard_paper: meshes.add(Cuboid::new(0.18, 0.008, 0.23)),
            clipboard_clip: meshes.add(Cuboid::new(0.08, 0.016, 0.028)),
            cross_h: meshes.add(Cuboid::new(0.055, 0.009, 0.016)),
            cross_v: meshes.add(Cuboid::new(0.016, 0.009, 0.055)),
            wrench_shaft: meshes.add(Cuboid::new(0.022, 0.014, 0.28)),
            wrench_jaw: meshes.add(Cuboid::new(0.056, 0.016, 0.055)),
            crate_body: meshes.add(Cuboid::new(0.24, 0.20, 0.26)),
            crate_band: meshes.add(Cuboid::new(0.25, 0.024, 0.27)),
            crate_label: meshes.add(Cuboid::new(0.11, 0.006, 0.08)),
            umbrella_canopy: meshes.add(build_umbrella_canopy_dome_mesh(
                UMBRELLA_CANOPY_RADIUS_M,
                UMBRELLA_CANOPY_HEIGHT_M,
            )),
            umbrella_shaft: meshes.add(Cylinder::new(0.009, UMBRELLA_SHAFT_LENGTH_M)),
            umbrella_handle: meshes.add(Cuboid::new(0.024, 0.090, 0.026)),
            umbrella_canopy_mats: None,
            bottle_body: meshes.add(Cylinder::new(0.036, 0.160)),
            bottle_neck: meshes.add(Cylinder::new(0.015, 0.075)),
            bottle_cap: meshes.add(Cylinder::new(0.017, 0.020)),
            bouquet_wrap: meshes.add(Cylinder::new(0.048, 0.190)),
            bouquet_stem: meshes.add(Cylinder::new(0.006, 0.240)),
            bouquet_bud: meshes.add(Sphere::new(0.034)),
            med_box: meshes.add(Cuboid::new(0.095, 0.065, 0.038)),
            med_vial: meshes.add(Cylinder::new(0.018, 0.068)),
            med_cap: meshes.add(Cylinder::new(0.020, 0.016)),
        }
    }

    fn build_with_materials(
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Self {
        let mut built = Self::build(meshes);
        let mats = UMBRELLA_CANOPY_SWATCHES.map(|rgb| {
            materials.add(StandardMaterial {
                base_color: Color::srgb(rgb[0], rgb[1], rgb[2]),
                perceptual_roughness: 0.32,
                metallic: 0.02,
                double_sided: true,
                cull_mode: None,
                ..default()
            })
        });
        built.umbrella_canopy_mats = Some(mats);
        built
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
    kind: UnifiedPropKind,
    base_rot: Quat,
    pendulum: Option<PropPendulum1Dof>,
    /// Smooth `0.28 s` pop-open scale progress for `UmbrellaCanopy` (`1.0` for rigid props).
    open_ease: f32,
}

// ============================================================================
// `ResidentMeshAssembler` (`ResidentDNA` -> CC0 72j/38j + Modular Wardrobe)
// ============================================================================

/// Fully resolved modular CC0 wardrobe, pigment & morph specification for a `ResidentDNA`.
#[derive(Clone, Debug, PartialEq)]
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
        let rain_slicker =
            is_liquid_rain(precip) && !working && !synthetic_actor_carries_umbrella(dna);
        let outer_layer_mesh_idx = if rain_slicker {
            Some(30) // garment_30_rain_slicker for the ~40% non-umbrella outdoor rainwalkers
        } else {
            show_outer.then_some(
                (MODULAR_INNER_TOP_COUNT
                    + MODULAR_BOTTOM_COUNT
                    + (slots[2] % MODULAR_OUTER_LAYER_COUNT)) as usize,
            )
        };

        let hair_mesh_idx =
            HAIR_MESH_OFFSET + (dna.hair_style_id % MODULAR_HAIRSTYLE_COUNT) as usize;
        let footwear_mesh_idx = FOOTWEAR_MESH_OFFSET + (slots[3] % MODULAR_FOOTWEAR_COUNT) as usize;

        let (skin_color, hair_color) = Self::pigment(dna);

        let c_in = Self::palette_rgb(dna.fabric_palettes[0]);
        let c_bot = Self::palette_rgb(dna.fabric_palettes[1]);
        let c_out = if rain_slicker {
            RAINCOAT_SLICKER_SWATCHES[((dna.seed >> 6) as usize) % RAINCOAT_SLICKER_SWATCHES.len()]
        } else {
            Self::palette_rgb(dna.fabric_palettes[2])
        };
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

/// Build a deterministic clinical patient gown [`AssembledWardrobeSpec`] for hospital ward
/// residents rendered via canonical CC0 v3 rigs.
pub fn clinical_patient_wardrobe_spec(dna: ResidentDNA) -> AssembledWardrobeSpec {
    let mut spec = ResidentMeshAssembler::resolve_wardrobe_spec(
        dna,
        12.0,
        PrecipitationState::None,
        22.0,
        false,
    );
    const GOWN_SWATCHES: [[f32; 3]; 4] = [
        [0.678, 0.780, 0.788], // Pale clinical seafoam
        [0.792, 0.784, 0.686], // Warm cotton ecru
        [0.710, 0.757, 0.816], // Soft ward slate-blue
        [0.698, 0.780, 0.722], // Sage hospital linen
    ];
    let g = GOWN_SWATCHES[((dna.seed >> 8) & 3) as usize];
    spec.inner_top_mesh_idx = 0;
    spec.bottom_mesh_idx = 12;
    spec.outer_layer_mesh_idx = Some(32); // Knee-length clinical gown/coat (`32`)
    spec.inner_color = enforce_garment_albedo_floor(Color::srgb(g[0], g[1], g[2]));
    spec.bottom_color = enforce_garment_albedo_floor(Color::srgb(0.635, 0.682, 0.690));
    spec.outer_color = enforce_garment_albedo_floor(Color::srgb(g[0], g[1], g[2]));
    spec.footwear_color = enforce_garment_albedo_floor(Color::srgb(0.55, 0.58, 0.60));
    spec
}

/// Curated zero-VRAM workwear uniform category unifying all 8 `LaborSector`s, all 21
/// `FacilityRole`s, `Sandbox::agent_work_role_code` (`0..=11`), and indoor `Resident.occupation`.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum LaborWorkwearProfile {
    #[default]
    None,
    AgricultureFarm,
    ManufacturingWorkshop,
    LogisticsFreight,
    RetailClerk,
    KitchenHospitality,
    HealthcareClinic,
    SanitationUtility,
    CivicEducation,
    EntertainmentLeisure,
}

impl LaborWorkwearProfile {
    /// Map canonical `Sandbox::agent_work_role_code` (`0..=11`, aligned with `#527` & `#530`)
    /// onto its curated workwear uniform profile (`0=None`, `10=Student`, `11=Retiree` -> `None`).
    pub const fn from_work_role_code(code: u8) -> Self {
        match code {
            1 => Self::AgricultureFarm,
            2 => Self::ManufacturingWorkshop,
            3 => Self::LogisticsFreight,
            4 => Self::RetailClerk,
            5 => Self::KitchenHospitality,
            6 => Self::HealthcareClinic,
            7 => Self::SanitationUtility,
            8 => Self::CivicEducation,
            9 => Self::EntertainmentLeisure,
            _ => Self::None,
        }
    }

    pub const fn to_work_role_code(self) -> u8 {
        match self {
            Self::None => 0,
            Self::AgricultureFarm => 1,
            Self::ManufacturingWorkshop => 2,
            Self::LogisticsFreight => 3,
            Self::RetailClerk => 4,
            Self::KitchenHospitality => 5,
            Self::HealthcareClinic => 6,
            Self::SanitationUtility => 7,
            Self::CivicEducation => 8,
            Self::EntertainmentLeisure => 9,
        }
    }

    /// Map any live `sandbox_world::economy::FacilityRole` onto its visually unmistakable workwear.
    pub const fn from_facility_role(role: sandbox_world::economy::FacilityRole) -> Self {
        use sandbox_world::economy::FacilityRole as FR;
        match role {
            FR::Farm | FR::Mill | FR::Dairy => Self::AgricultureFarm,
            FR::Factory | FR::SoapPaperWorks | FR::TextileApparelWorks => {
                Self::ManufacturingWorkshop
            }
            FR::Warehouse => Self::LogisticsFreight,
            FR::Grocery | FR::ClothingShop | FR::Bookshop | FR::HardwareStore | FR::Laundromat => {
                Self::RetailClerk
            }
            FR::Diner | FR::Cafe | FR::Bakery | FR::Hotel => Self::KitchenHospitality,
            FR::Clinic => Self::HealthcareClinic,
            FR::PublicRestroom | FR::SanitationDepot | FR::UtilityPlant => Self::SanitationUtility,
            FR::School | FR::Library | FR::CivicBankPost => Self::CivicEducation,
            FR::Entertainment => Self::EntertainmentLeisure,
        }
    }

    /// Map any of the 8 `sandbox_world::economy::LaborSector`s onto its canonical workwear profile.
    pub const fn from_labor_sector(sector: sandbox_world::economy::LaborSector) -> Self {
        use sandbox_world::economy::LaborSector as LS;
        match sector {
            LS::AgricultureFood => Self::AgricultureFarm,
            LS::ManufacturingApparel => Self::ManufacturingWorkshop,
            LS::LogisticsFreight => Self::LogisticsFreight,
            LS::RetailHospitality => Self::RetailClerk,
            LS::HealthcarePharmacy => Self::HealthcareClinic,
            LS::SanitationUtilities => Self::SanitationUtility,
            LS::EducationCivic => Self::CivicEducation,
            LS::EntertainmentLeisure => Self::EntertainmentLeisure,
        }
    }

    /// Fallback role-workwear classifier for indoor residents not yet assigned via `HouseholdLedger`.
    pub fn from_occupation_and_use(
        occupation: &str,
        interior_use: worldgen::furnishing::InteriorUse,
    ) -> Self {
        let occ = occupation.to_ascii_lowercase();
        if occ.contains("doctor")
            || occ.contains("nurse")
            || occ.contains("clin")
            || occ.contains("medic")
            || occ.contains("pharm")
            || matches!(
                interior_use,
                worldgen::furnishing::InteriorUse::Clinical
                    | worldgen::furnishing::InteriorUse::Nursing
            )
        {
            return Self::HealthcareClinic;
        }
        if occ.contains("chef")
            || occ.contains("cook")
            || occ.contains("baker")
            || occ.contains("barista")
            || occ.contains("server")
            || occ.contains("kitchen")
            || occ.contains("diner")
        {
            return Self::KitchenHospitality;
        }
        if occ.contains("janitor")
            || occ.contains("sanit")
            || occ.contains("clean")
            || occ.contains("utility")
            || occ.contains("electric")
            || occ.contains("plumb")
            || occ.contains("waterworks")
        {
            return Self::SanitationUtility;
        }
        if occ.contains("clerk")
            || occ.contains("shop")
            || occ.contains("grocer")
            || occ.contains("cashier")
            || occ.contains("merchant")
            || occ.contains("laundr")
            || matches!(interior_use, worldgen::furnishing::InteriorUse::Retail)
        {
            return Self::RetailClerk;
        }
        if occ.contains("farm")
            || occ.contains("dairy")
            || occ.contains("miller")
            || occ.contains("orchard")
            || occ.contains("garden")
        {
            return Self::AgricultureFarm;
        }
        if occ.contains("driver")
            || occ.contains("freight")
            || occ.contains("warehouse")
            || occ.contains("courier")
            || occ.contains("porter")
            || occ.contains("dispatch")
        {
            return Self::LogisticsFreight;
        }
        if occ.contains("factory")
            || occ.contains("machinist")
            || occ.contains("smith")
            || occ.contains("wood")
            || occ.contains("metal")
            || occ.contains("textile")
            || occ.contains("weaver")
            || occ.contains("tailor")
            || occ.contains("engineer")
            || matches!(
                interior_use,
                worldgen::furnishing::InteriorUse::Metalworking
                    | worldgen::furnishing::InteriorUse::Woodworking
            )
        {
            return Self::ManufacturingWorkshop;
        }
        if occ.contains("teacher")
            || occ.contains("librar")
            || occ.contains("bank")
            || occ.contains("postal")
            || occ.contains("civic")
            || occ.contains("steward")
            || occ.contains("architect")
            || occ.contains("office")
        {
            return Self::CivicEducation;
        }
        if occ.contains("music")
            || occ.contains("host")
            || occ.contains("theater")
            || occ.contains("cinema")
            || occ.contains("lounge")
            || occ.contains("bartend")
        {
            return Self::EntertainmentLeisure;
        }
        Self::None
    }
}

/// Curated, deterministic zero-VRAM role workwear resolver shared across `character_cast.rs`,
/// `inhabited.rs`, and `crowd.rs` (`LOD0`/`LOD1`/`LOD2`/`VAT`/`Impostor`), mapping live labor
/// sectors & `FacilityRole`s onto unmistakable combinations of the existing 36 garment slots +
/// calibrated role color palettes (`0` extra textures/VRAM!).
pub fn role_workwear_spec(
    dna: ResidentDNA,
    profile: LaborWorkwearProfile,
    hour: f32,
    precip: PrecipitationState,
    temp_c: f32,
    working: bool,
) -> AssembledWardrobeSpec {
    let mut spec = ResidentMeshAssembler::resolve_wardrobe_spec(dna, hour, precip, temp_c, working);
    if !working || profile == LaborWorkwearProfile::None {
        return spec;
    }

    let is_rain = matches!(
        precip,
        PrecipitationState::LightRain | PrecipitationState::Rain | PrecipitationState::HeavyStorm
    );
    let alt = (dna.seed & 1) == 1;
    let alt2 = ((dna.seed >> 1) & 1) == 1;

    match profile {
        LaborWorkwearProfile::None => {}
        LaborWorkwearProfile::HealthcareClinic => {
            if !alt {
                // Physician / clinician: crisp white clinical lab coat (`32`) over white oxford.
                spec.inner_top_mesh_idx = 2;
                spec.bottom_mesh_idx = 12;
                spec.outer_layer_mesh_idx = Some(32);
                spec.footwear_mesh_idx = 93;
                spec.inner_color = enforce_garment_albedo_floor(Color::srgb(0.88, 0.90, 0.92));
                spec.bottom_color = enforce_garment_albedo_floor(Color::srgb(0.28, 0.34, 0.42));
                spec.outer_color = enforce_garment_albedo_floor(Color::srgb(0.86, 0.89, 0.91));
                spec.footwear_color = enforce_garment_albedo_floor(Color::srgb(0.30, 0.27, 0.26));
            } else {
                // Nurse / medical tech: unmistakable teal clinic scrubs (`8`) + work trousers (`20`).
                spec.inner_top_mesh_idx = 8;
                spec.bottom_mesh_idx = 20;
                spec.outer_layer_mesh_idx = None;
                spec.footwear_mesh_idx = 92;
                spec.inner_color = enforce_garment_albedo_floor(Color::srgb(0.24, 0.54, 0.56));
                spec.bottom_color = enforce_garment_albedo_floor(Color::srgb(0.22, 0.48, 0.50));
                spec.outer_color = spec.inner_color;
                spec.footwear_color = enforce_garment_albedo_floor(Color::srgb(0.82, 0.84, 0.86));
            }
        }
        LaborWorkwearProfile::KitchenHospitality => {
            // Diner / bakery / café: crisp white shirt + charcoal trousers + chef bib apron (`34`).
            spec.inner_top_mesh_idx = if alt { 0 } else { 2 };
            spec.bottom_mesh_idx = if alt { 20 } else { 12 };
            spec.outer_layer_mesh_idx = Some(34);
            spec.footwear_mesh_idx = 89;
            spec.inner_color = enforce_garment_albedo_floor(Color::srgb(0.90, 0.90, 0.88));
            spec.bottom_color = enforce_garment_albedo_floor(Color::srgb(0.26, 0.27, 0.30));
            spec.outer_color = enforce_garment_albedo_floor(if alt2 {
                Color::srgb(0.26, 0.38, 0.30) // Barista forest-green apron
            } else {
                Color::srgb(0.88, 0.89, 0.86) // Crisp chef/baker white apron
            });
            spec.footwear_color = enforce_garment_albedo_floor(Color::srgb(0.28, 0.26, 0.25));
        }
        LaborWorkwearProfile::RetailClerk => {
            // Retail / grocery / laundromat clerk: collared shirt + chinos + shop apron (`34`) or vest (`35`).
            spec.inner_top_mesh_idx = if alt { 7 } else { 2 };
            spec.bottom_mesh_idx = 15;
            spec.outer_layer_mesh_idx = Some(if alt2 { 35 } else { 34 });
            spec.footwear_mesh_idx = if alt { 92 } else { 93 };
            spec.inner_color = enforce_garment_albedo_floor(if alt {
                Color::srgb(0.68, 0.78, 0.86)
            } else {
                Color::srgb(0.85, 0.82, 0.74)
            });
            spec.bottom_color = enforce_garment_albedo_floor(if alt {
                Color::srgb(0.26, 0.32, 0.42)
            } else {
                Color::srgb(0.56, 0.49, 0.38)
            });
            spec.outer_color = enforce_garment_albedo_floor(if alt2 {
                Color::srgb(0.54, 0.24, 0.28) // Claret shop waistcoat
            } else {
                Color::srgb(0.24, 0.50, 0.32) // Grocer forest-green shop apron
            });
            spec.footwear_color = enforce_garment_albedo_floor(Color::srgb(0.32, 0.28, 0.26));
        }
        LaborWorkwearProfile::SanitationUtility => {
            // Sanitation / restroom / utility tech: steel polo + dark navy cargo pants + hi-vis vest (`35`)
            // or hi-vis utility PPE jacket (`33`) + lug-sole combat boots (`88`).
            spec.inner_top_mesh_idx = 7;
            spec.bottom_mesh_idx = 17;
            spec.outer_layer_mesh_idx = Some(if is_rain {
                30
            } else if temp_c < 12.0 || alt2 {
                33
            } else {
                35
            });
            spec.footwear_mesh_idx = 88;
            spec.inner_color = enforce_garment_albedo_floor(Color::srgb(0.42, 0.46, 0.50));
            spec.bottom_color = enforce_garment_albedo_floor(Color::srgb(0.25, 0.29, 0.38));
            spec.outer_color = enforce_garment_albedo_floor(if alt2 && !is_rain {
                Color::srgb(0.86, 0.50, 0.16) // Hi-vis utility safety amber-orange
            } else {
                Color::srgb(0.84, 0.80, 0.20) // Hi-vis safety yellow-lime vest/shell
            });
            spec.footwear_color = enforce_garment_albedo_floor(Color::srgb(0.28, 0.26, 0.25));
        }
        LaborWorkwearProfile::ManufacturingWorkshop => {
            // Factory / soap-paper / apparel works: flannel/henley + cargo/overalls + durable PPE jacket (`33`).
            spec.inner_top_mesh_idx = if alt { 9 } else { 11 };
            spec.bottom_mesh_idx = if alt2 { 23 } else { 17 };
            spec.outer_layer_mesh_idx = Some(33);
            spec.footwear_mesh_idx = 88;
            spec.inner_color = enforce_garment_albedo_floor(Color::srgb(0.54, 0.56, 0.58));
            spec.bottom_color = enforce_garment_albedo_floor(Color::srgb(0.26, 0.35, 0.48));
            spec.outer_color = enforce_garment_albedo_floor(if alt {
                Color::srgb(0.32, 0.42, 0.50) // Durable workshop slate PPE jacket
            } else {
                Color::srgb(0.76, 0.54, 0.22) // Industrial ochre canvas work jacket
            });
            spec.footwear_color = enforce_garment_albedo_floor(Color::srgb(0.32, 0.27, 0.25));
        }
        LaborWorkwearProfile::AgricultureFarm => {
            // Farm / dairy / grain mill: flannel workshirt (`11`) + indigo carpenter overalls (`23`) + field boots (`99`).
            spec.inner_top_mesh_idx = 11;
            spec.bottom_mesh_idx = 23;
            spec.outer_layer_mesh_idx = if is_rain {
                Some(30)
            } else if temp_c < 11.0 {
                Some(27)
            } else {
                None
            };
            spec.footwear_mesh_idx = 99;
            spec.inner_color = enforce_garment_albedo_floor(if alt {
                Color::srgb(0.38, 0.48, 0.32) // Loden olive flannel
            } else {
                Color::srgb(0.66, 0.34, 0.26) // Rust-barn flannel
            });
            spec.bottom_color = enforce_garment_albedo_floor(Color::srgb(0.27, 0.38, 0.52));
            spec.outer_color = enforce_garment_albedo_floor(if is_rain {
                Color::srgb(0.36, 0.46, 0.30)
            } else {
                Color::srgb(0.34, 0.42, 0.52)
            });
            spec.footwear_color = enforce_garment_albedo_floor(Color::srgb(0.38, 0.30, 0.25));
        }
        LaborWorkwearProfile::LogisticsFreight => {
            // Warehouse / freight driver: transit sky polo + dark trousers + cobalt work trucker jacket (`27`).
            spec.inner_top_mesh_idx = 7;
            spec.bottom_mesh_idx = 20;
            spec.outer_layer_mesh_idx = Some(if is_rain { 30 } else { 27 });
            spec.footwear_mesh_idx = 89;
            spec.inner_color = enforce_garment_albedo_floor(Color::srgb(0.56, 0.68, 0.80));
            spec.bottom_color = enforce_garment_albedo_floor(Color::srgb(0.26, 0.30, 0.38));
            spec.outer_color = enforce_garment_albedo_floor(Color::srgb(0.26, 0.36, 0.56));
            spec.footwear_color = enforce_garment_albedo_floor(Color::srgb(0.30, 0.27, 0.25));
        }
        LaborWorkwearProfile::CivicEducation => {
            // Civic hall / bank / school / library: ivory blouse/oxford + wool slacks/skirt + blazer (`26`),
            // tweed sportcoat (`28`), or cardigan (`29`).
            spec.inner_top_mesh_idx = if dna.is_female() { 3 } else { 2 };
            spec.bottom_mesh_idx = if dna.is_female() && !alt { 16 } else { 19 };
            let outer_slot = match dna.seed % 3 {
                0 => 26,
                1 => 28,
                _ => 29,
            };
            spec.outer_layer_mesh_idx = Some(outer_slot);
            spec.footwear_mesh_idx = 93;
            spec.inner_color = enforce_garment_albedo_floor(if alt {
                Color::srgb(0.76, 0.82, 0.88)
            } else {
                Color::srgb(0.88, 0.86, 0.80)
            });
            spec.bottom_color = enforce_garment_albedo_floor(Color::srgb(0.28, 0.30, 0.35));
            spec.outer_color = enforce_garment_albedo_floor(match outer_slot {
                26 => Color::srgb(0.25, 0.31, 0.44), // Tailored civic navy blazer
                28 => Color::srgb(0.52, 0.45, 0.36), // Academic camel tweed sportcoat
                _ => Color::srgb(0.46, 0.28, 0.30),  // Library burgundy cardigan
            });
            spec.footwear_color = enforce_garment_albedo_floor(Color::srgb(0.32, 0.26, 0.25));
        }
        LaborWorkwearProfile::EntertainmentLeisure => {
            // Venue / theater / lounge host: crisp shirt + tailored trousers/skirt + bordeaux/indigo waistcoat (`35`).
            spec.inner_top_mesh_idx = if dna.is_female() { 3 } else { 2 };
            spec.bottom_mesh_idx = if dna.is_female() && !alt { 16 } else { 12 };
            spec.outer_layer_mesh_idx = Some(35);
            spec.footwear_mesh_idx = 93;
            spec.inner_color = enforce_garment_albedo_floor(Color::srgb(0.88, 0.88, 0.86));
            spec.bottom_color = enforce_garment_albedo_floor(Color::srgb(0.26, 0.27, 0.32));
            spec.outer_color = enforce_garment_albedo_floor(if alt {
                Color::srgb(0.28, 0.30, 0.48) // Velvet indigo host waistcoat
            } else {
                Color::srgb(0.52, 0.22, 0.28) // Bordeaux venue waistcoat
            });
            spec.footwear_color = enforce_garment_albedo_floor(Color::srgb(0.28, 0.26, 0.26));
        }
    }

    spec
}

#[derive(Component)]
pub(crate) struct CastMaterialPolished;

/// Canonical CC0 v3 character cast handle bundle & runtime mesh/material/OGC cache.
///
/// Delegates 100% of asset loading to [`CharacterAssetRegistry`] (ZERO HM08 GLB/48-clip loads,
/// ZERO duplicate texture/mesh loads, distinct `LOD0` `72j` and `LOD1`/`LOD2` `38j` wardrobes).
#[derive(Resource)]
pub struct CharacterCastAssets {
    pub lod0_scene: Handle<WorldAsset>,
    pub lod0_graph: Handle<AnimationGraph>,
    pub lod0_idle_node: AnimationNodeIndex,
    pub lod1_scene: Handle<WorldAsset>,
    pub lod1_graph: Handle<AnimationGraph>,
    pub lod1_idle_node: AnimationNodeIndex,
    pub lod2_scene: Handle<WorldAsset>,
    pub lod2_graph: Handle<AnimationGraph>,
    pub lod2_idle_node: AnimationNodeIndex,
    /// `LOD0` (`72j`) modular wardrobe primitive handles (`modular_wardrobe_v3_sculpt.glb`).
    pub wardrobe_meshes: Vec<Handle<Mesh>>,
    /// `LOD1`/`LOD2` (`38j`) decimated modular wardrobe handles (`modular_wardrobe_v3_lod1.glb`).
    pub wardrobe_lod1_meshes: Vec<Handle<Mesh>>,
    wardrobe_clean_cache: HashMap<(usize, bool, u8), Handle<Mesh>>,
    body_occluded_cache: HashMap<(AssetId<Mesh>, u8, bool), Handle<Mesh>>,
    wardrobe_material_cache: HashMap<(u8, u8, [u8; 3]), Handle<StandardMaterial>>,
    #[allow(dead_code)]
    prewarmed_pso_materials: Vec<Handle<StandardMaterial>>,
    ogc_cloth_cache: HashMap<usize, OgcClothMeshData>,
    skin_tex: CharacterPbrTextures,
    eye_tex: CharacterPbrTextures,
    fabric_tex: CharacterPbrTextures,
    fabric_weaves: [CharacterPbrTextures; 5],
    hair_tex: CharacterPbrTextures,
    hair_anisotropy_tex: Option<Handle<Image>>,
    footwear_tex: CharacterPbrTextures,
    props: HeldPropAssets,
    labor_props: Option<LaborPropMeshes>,
}

/// Lift dark hair pigment gently (`>= 0.024` linear) so dark brunette/jet-black hair retains
/// readable root-to-tip depth and anisotropic specular highlight bands instead of dead-black caps.
#[inline]
pub(crate) fn lift_hair_albedo_floor(color: Color) -> Color {
    let lin = color.to_linear();
    Color::linear_rgba(
        lin.red.max(0.024),
        lin.green.max(0.022),
        lin.blue.max(0.020),
        lin.alpha,
    )
}

/// Soft warm-desaturated cloth sheen specular tint mimicking OpenPBR grazing microfiber velvet/wool.
#[inline]
fn cloth_sheen_specular_tint(base: Color) -> Color {
    let lin = base.to_linear();
    Color::linear_rgba(
        (lin.red * 0.52 + 0.48).clamp(0.50, 1.0),
        (lin.green * 0.52 + 0.48).clamp(0.50, 1.0),
        (lin.blue * 0.52 + 0.48).clamp(0.50, 1.0),
        1.0,
    )
}

/// Subtle warm keratin secondary specular tint for layered anisotropic hair highlights.
#[inline]
fn hair_anisotropic_specular_tint(base: Color) -> Color {
    let lin = base.to_linear();
    Color::linear_rgba(
        (lin.red * 0.45 + 0.55).clamp(0.55, 1.0),
        (lin.green * 0.42 + 0.54).clamp(0.52, 0.98),
        (lin.blue * 0.38 + 0.49).clamp(0.46, 0.94),
        1.0,
    )
}

/// Build a physically calibrated OpenPBR garment `StandardMaterial` tailored to `weave`,
/// keeping `GARMENT_DARK_ALBEDO_LINEAR_FLOOR >= 0.048` linear and `0` untextured materials (`G6`).
pub(crate) fn build_openpbr_garment_material(
    color: Color,
    weave: FabricWeaveKind,
    tex_set: &CharacterPbrTextures,
) -> StandardMaterial {
    let safe_color = enforce_garment_albedo_floor(color);
    let _ = cloth_sheen_specular_tint(safe_color);
    let (rough, refl, clearcoat, cc_rough) = match weave {
        FabricWeaveKind::Twill => (0.94, 0.22, 0.0, 0.82),
        FabricWeaveKind::Herringbone => (0.96, 0.20, 0.0, 0.84),
        FabricWeaveKind::RibKnit => (0.98, 0.18, 0.0, 0.86),
        FabricWeaveKind::WoolFelt => (0.98, 0.19, 0.0, 0.86),
        FabricWeaveKind::CoatedTech => (0.90, 0.24, 0.0, 0.64),
    };
    StandardMaterial {
        base_color: safe_color,
        base_color_texture: Some(tex_set.diffuse.clone()),
        normal_map_texture: Some(tex_set.normal.clone()),
        metallic_roughness_texture: Some(tex_set.arm.clone()),
        occlusion_texture: Some(tex_set.arm.clone()),
        perceptual_roughness: rough,
        metallic: 0.0,
        reflectance: refl,
        clearcoat,
        clearcoat_perceptual_roughness: cc_rough,
        alpha_mode: AlphaMode::Opaque,
        double_sided: true,
        cull_mode: None,
        ..default()
    }
}

/// Build an anisotropic layered hair-strand `StandardMaterial` preserving `HAIR_ALPHA_MASK_CUTOFF = 0.52`.
pub(crate) fn build_openpbr_hair_material(
    color: Color,
    hair_tex: &CharacterPbrTextures,
    hair_anisotropy_tex: Option<&Handle<Image>>,
) -> StandardMaterial {
    let safe_color = lift_hair_albedo_floor(color);
    StandardMaterial {
        base_color: safe_color,
        base_color_texture: Some(hair_tex.diffuse.clone()),
        normal_map_texture: Some(hair_tex.normal.clone()),
        metallic_roughness_texture: Some(hair_tex.arm.clone()),
        occlusion_texture: Some(hair_tex.arm.clone()),
        perceptual_roughness: 0.92,
        metallic: 0.0,
        reflectance: 0.36,
        specular_tint: hair_anisotropic_specular_tint(safe_color),
        clearcoat: 0.10,
        clearcoat_perceptual_roughness: 0.42,
        anisotropy_strength: 0.62,
        anisotropy_rotation: 0.0,
        anisotropy_texture: hair_anisotropy_tex.cloned(),
        alpha_mode: AlphaMode::Mask(HAIR_ALPHA_MASK_CUTOFF),
        double_sided: true,
        cull_mode: None,
        ..default()
    }
}

/// Build a crisp semi-gloss pebbled leather footwear `StandardMaterial` contrasting cleanly
/// against matte woven cotton/wool garments.
pub(crate) fn build_openpbr_footwear_material(
    color: Color,
    footwear_tex: &CharacterPbrTextures,
) -> StandardMaterial {
    StandardMaterial {
        base_color: enforce_garment_albedo_floor(color),
        base_color_texture: Some(footwear_tex.diffuse.clone()),
        normal_map_texture: Some(footwear_tex.normal.clone()),
        metallic_roughness_texture: Some(footwear_tex.arm.clone()),
        occlusion_texture: Some(footwear_tex.arm.clone()),
        perceptual_roughness: 0.86,
        metallic: 0.03,
        reflectance: 0.48,
        clearcoat: 0.24,
        clearcoat_perceptual_roughness: 0.26,
        alpha_mode: AlphaMode::Opaque,
        double_sided: false,
        cull_mode: Some(bevy::render::render_resource::Face::Back),
        ..default()
    }
}

impl CharacterCastAssets {
    pub fn cc0_scene_for_lod(&self, lod: Cc0RigLod) -> Handle<WorldAsset> {
        match lod {
            Cc0RigLod::Lod0 => self.lod0_scene.clone(),
            Cc0RigLod::Lod1 => self.lod1_scene.clone(),
            Cc0RigLod::Lod2 => self.lod2_scene.clone(),
        }
    }

    pub fn wardrobe_handles_for_lod(&self, lod: Cc0RigLod) -> &[Handle<Mesh>] {
        match lod {
            Cc0RigLod::Lod0 => &self.wardrobe_meshes,
            Cc0RigLod::Lod1 | Cc0RigLod::Lod2 => &self.wardrobe_lod1_meshes,
        }
    }

    pub fn fabric_tex_for_weave(&self, weave: FabricWeaveKind) -> &CharacterPbrTextures {
        &self.fabric_weaves[weave.as_index()]
    }

    /// Build [`CharacterCastAssets`] directly from the single canonical [`CharacterAssetRegistry`]
    /// without issuing any duplicate asset loads or legacy HM08 loads.
    pub fn from_registry(
        registry: &CharacterAssetRegistry,
        materials: &mut Assets<StandardMaterial>,
    ) -> Self {
        let skin_tex = registry.skin_tex.clone();
        let eye_tex = registry.eye_tex.clone();
        let fabric_tex = registry.fabric_tex.clone();
        let fabric_weaves = registry.fabric_weaves.clone();
        let hair_tex = registry.hair_tex.clone();
        let hair_anisotropy_tex = registry.hair_anisotropy_tex.clone();
        let footwear_tex = registry.footwear_tex.clone();

        // Startup cold PSO material pre-warming: keep all 5 canonical textured StandardMaterial
        // bind-group layouts (skin SSS, double-sided OpenPBR fabric, anisotropic AlphaMode::Mask(0.52)
        // hair, semi-gloss clearcoat leather footwear, and specular textured eye) registered from frame 0.
        let prewarmed_pso_materials = vec![
            materials.add(StandardMaterial {
                base_color: Color::srgb(0.84, 0.68, 0.58),
                base_color_texture: Some(skin_tex.diffuse.clone()),
                normal_map_texture: Some(skin_tex.normal.clone()),
                metallic_roughness_texture: Some(skin_tex.arm.clone()),
                occlusion_texture: Some(skin_tex.arm.clone()),
                perceptual_roughness: 0.96,
                reflectance: 0.38,
                diffuse_transmission: 0.20,
                thickness: 0.018,
                clearcoat: 0.05,
                clearcoat_perceptual_roughness: 0.38,
                ..default()
            }),
            materials.add(build_openpbr_garment_material(
                Color::srgb(0.36, 0.42, 0.50),
                FabricWeaveKind::Twill,
                &fabric_weaves[FabricWeaveKind::Twill.as_index()],
            )),
            materials.add(build_openpbr_hair_material(
                Color::srgb(0.22, 0.16, 0.12),
                &hair_tex,
                hair_anisotropy_tex.as_ref(),
            )),
            materials.add(build_openpbr_footwear_material(
                Color::srgb(0.24, 0.18, 0.14),
                &footwear_tex,
            )),
            materials.add(StandardMaterial {
                base_color: Color::WHITE,
                base_color_texture: Some(eye_tex.diffuse.clone()),
                normal_map_texture: Some(eye_tex.normal.clone()),
                metallic_roughness_texture: Some(eye_tex.arm.clone()),
                occlusion_texture: Some(eye_tex.arm.clone()),
                perceptual_roughness: 0.05,
                reflectance: 0.62,
                clearcoat: 0.98,
                clearcoat_perceptual_roughness: 0.025,
                ..default()
            }),
        ];

        Self {
            lod0_scene: registry.lod0_scene.clone(),
            lod0_graph: registry.lod0_graph.clone(),
            lod0_idle_node: registry.lod0_idle_node,
            lod1_scene: registry.lod1_scene.clone(),
            lod1_graph: registry.lod1_graph.clone(),
            lod1_idle_node: registry.lod1_idle_node,
            lod2_scene: registry.lod2_scene.clone(),
            lod2_graph: registry.lod2_graph.clone(),
            lod2_idle_node: registry.lod2_idle_node,
            wardrobe_meshes: registry.wardrobe_lod0_meshes.clone(),
            wardrobe_lod1_meshes: registry.wardrobe_lod1_meshes.clone(),
            wardrobe_clean_cache: HashMap::new(),
            body_occluded_cache: HashMap::new(),
            wardrobe_material_cache: HashMap::new(),
            prewarmed_pso_materials,
            ogc_cloth_cache: HashMap::new(),
            skin_tex,
            eye_tex,
            fabric_tex,
            fabric_weaves,
            hair_tex,
            hair_anisotropy_tex,
            footwear_tex,
            props: registry.props.clone(),
            labor_props: None,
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

/// Step dt-invariant [`ActorLocomotionState`] & [`SkuGestureOverlay`] on ALL unified CC0 actors
/// (`Protagonist` and `NPC`, `LOD0`/`LOD1`/`LOD2`), drain [`SkuGestureOverlayQueue`] pushed by
/// `sku_interaction_fx.rs`/`crowd.rs`/`lib.rs`, auto-raise `UmbrellaCanopy` outdoors in rain,
/// and fire [`ActiveTwoActorHandoffs`] on checkout/offer events (`#558` + `#660`).
#[allow(clippy::type_complexity)]
fn step_unified_actor_locomotion_and_gestures(
    time: Res<Time>,
    expedition: Option<Res<Expedition>>,
    mut queue: ResMut<SkuGestureOverlayQueue>,
    mut handoffs: ResMut<ActiveTwoActorHandoffs>,
    mut actors: Query<
        (
            Entity,
            &SimCastActor,
            &mut Transform,
            Option<&ActorSimLink>,
            Option<&LivingResidentActorRoot>,
            Option<&PickableResidentId>,
            Has<CrowdCc0ActorTag>,
            Has<PlayerCastActorRoot>,
            Option<&Visibility>,
            Option<&mut ActorLocomotionState>,
            Option<&mut SkuGestureOverlay>,
        ),
        With<Cc0ProceduralRig>,
    >,
) {
    use sandbox_world::agents::AgentId;

    let dt = time.delta_secs().clamp(1.0 / 240.0, 0.1);
    let exp_ref = expedition.as_deref();
    let active_protagonist = exp_ref.map_or(AgentId(0), |e| e.world.active_protagonist_id());

    // Build O(1) lookup from `AgentId` -> `(Entity, stable_id, world_pos)` for pending SKU triggers.
    let pending_triggers: Vec<SkuActorTrigger> = queue.pending.drain(..).collect();
    if !pending_triggers.is_empty() {
        let mut by_agent: HashMap<AgentId, (Entity, u64, Vec3)> =
            HashMap::with_capacity(actors.iter().len());
        for (ent, actor, tf, link_opt, res_opt, _, _, is_player, vis_opt, _, _) in &actors {
            if vis_opt == Some(&Visibility::Hidden) {
                continue;
            }
            let agent_id = if is_player {
                active_protagonist
            } else if let Some(link) = link_opt {
                link.0
            } else if let Some(res) = res_opt
                && let Some(exp) = exp_ref
                && let Some(slot) = exp.world.agent_store().slot_for_stable_id(res.0)
            {
                slot
            } else {
                continue;
            };
            let stable_id = res_opt.map_or(actor.dna.seed, |r| r.0);
            by_agent.insert(agent_id, (ent, stable_id, tf.translation));
        }

        for trig in pending_triggers {
            if let Some(&(actor_ent, giver_sid, giver_pos)) = by_agent.get(&trig.actor) {
                if let Ok((_, _, _, _, _, _, _, _, _, _, Some(mut overlay))) =
                    actors.get_mut(actor_ent)
                {
                    overlay.trigger(trig.gesture, trig.prop, trig.duration_s, trig.tint_rgb);
                }
                if trig.trigger_handoff
                    && let Some(target_id) = trig.target_actor
                    && let Some(&(_, recv_sid, recv_pos)) = by_agent.get(&target_id)
                {
                    let prop = trig.prop.map_or(
                        ActorHeldProp::WovenMarketTote,
                        UnifiedPropKind::to_actor_prop,
                    );
                    handoffs.begin_handoff(giver_sid, recv_sid, prop, 1, giver_pos, recv_pos);
                }
            }
        }
    }

    // Step dt-invariant integrated stride phase & gesture envelopes for every visible CC0 rig!
    let outdoor_plaza_reconcile = exp_ref.and_then(|e| {
        (!e.world.is_indoors() && e.world.player_level() == 0)
            .then(|| (&e.world, e.render_origin, ground(e.render_origin)))
    });
    for (
        _,
        actor,
        mut tf,
        link_opt,
        res_opt,
        pick_opt,
        is_crowd,
        is_player,
        vis_opt,
        loco_opt,
        gesture_opt,
    ) in &mut actors
    {
        if vis_opt == Some(&Visibility::Hidden) {
            continue;
        }
        // Keep outdoor `CrowdCC0` walkers flush on draped terrain-relative plazas (`base_y == 0.0`,
        // including negative coastal DEM elevations where `crowd.rs` clamped at `0.0 + slab_y`).
        if is_crowd
            && tf.translation.is_finite()
            && let Some((world, ro_pt, ro)) = outdoor_plaza_reconcile
        {
            let wx = ro.x + tf.translation.x;
            let wz = ro.z + tf.translation.z;
            let plaza = world.sample_plaza_or_terrace_surface([wx, wz]);
            if plaza.kind != worldgen::PlazaSurfaceKind::FlatTerrain && plaza.base_y == 0.0 {
                tf.translation.y =
                    resolve_outdoor_actor_grounded_y(world, ro_pt, wx, wz, tf.translation.y);
            }
        }
        if let Some(mut loco) = loco_opt {
            let fw = actor.dna.footwear_spec();
            let climbing = actor.desired_posture == ActorPosture::ClimbStairs;
            let eff_speed = if actor.desired_posture.is_locomotion() {
                actor.move_speed_mps
            } else {
                0.0
            };
            loco.advance(
                eff_speed,
                actor.smoothed_yaw_rad,
                dt,
                actor.height_scale,
                fw.stride_multiplier(),
                climbing,
            );
        }
        if let Some(mut gesture) = gesture_opt {
            gesture.step(dt);
            if let Some(exp) = exp_ref {
                let should_raise = actor_should_raise_umbrella_in_rain(
                    &exp.world,
                    exp.render_origin,
                    tf.translation,
                    actor.dna,
                    actor.desired_posture,
                    is_player,
                    is_crowd,
                    res_opt.map(|r| r.0),
                    pick_opt.map(|p| p.0),
                    link_opt.map(|l| l.0),
                );
                if gesture.active && gesture.kind == SkuGestureKind::HoldUmbrella && !should_raise {
                    gesture.active = false;
                    gesture.prop = None;
                } else if !gesture.active && should_raise {
                    gesture.trigger(
                        SkuGestureKind::HoldUmbrella,
                        Some(UnifiedPropKind::UmbrellaCanopy),
                        1.5,
                        umbrella_canopy_tint_for_dna(actor.dna),
                    );
                }
            }
        }
    }
}

/// Step live two-actor handoffs cleanly outside `shop_encounter` (`shop_performance` owns inside-shop
/// bread exchanges), synchronizing facing yaw, zero-clip stance, and exact custody prop transfer
/// identically for BOTH Protagonist and NPCs!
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
            Has<PlayerCastActorRoot>,
        ),
        With<Cc0ProceduralRig>,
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
        for (_, actor, tf, res, vis, is_player) in &actors {
            if is_player
                || !actor.is_lod0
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
    for (_, mut actor, mut tf, res, _, is_player) in &mut actors {
        let id = res.map_or(actor.dna.seed, |r| r.0);
        if let Some((reach_w, target_yaw, held_opt)) = handoffs.actor_state(id) {
            if !is_player {
                let dyaw = shortest_angle_delta(actor.smoothed_yaw_rad, target_yaw);
                actor.smoothed_yaw_rad += dyaw * (1.0 - (-10.0 * dt).exp());
                tf.rotation = Quat::from_rotation_y(actor.smoothed_yaw_rad);
            }
            if reach_w > 0.05 {
                if !is_player {
                    actor.desired_posture = ActorPosture::IdleRelaxed;
                }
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
        // Place the 5-actor `PlazaCouncilHuddle` on the open sunlit mid-ground flagstones east of
        // the fountain basin (`>= 5.8 m` ahead of the ArchViz camera eye, `>= 1.9 m` clear of lamps,
        // stele, and planters) so zero foreground torsos occlude the lens and all shoes read flush!
        let center_wx = plaza.spawn_point.x as f32 + 3.25;
        let center_wz = plaza.spawn_point.y as f32 - 3.15;
        let center_gy = resolve_outdoor_actor_grounded_y(
            &exp.world,
            exp.render_origin,
            center_wx,
            center_wz,
            sandbox_world::site_cast_sim::CIVIC_PLAZA_MASONRY_SLAB_Y,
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
                    PickableResidentId(showcase_pickable_id(&key)),
                    Cc0ProceduralRig,
                    Cc0Lod0Rig,
                    SimCastActor {
                        actor_key: key.clone(),
                        archetype: archetype_for_dna(dna),
                        dna,
                        is_lod0: true,
                        desired_posture: ActorPosture::ConverseNatural,
                        active_posture: None,
                        pose_hint: Cc0PoseHint::None,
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
                        wardrobe_override: None,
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
        (!e.world.is_indoors() && e.world.player_level() == 0)
            .then(|| (&e.world, e.render_origin, ground(e.render_origin)))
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
        if let Some((world, ro_pt, ro)) = outdoor_ctx {
            let (wx, wz) = crate::assembly_view::crowd::nudge_off_raised_plaza_obstacle(
                world,
                ro.x + target_pos.x,
                ro.z + target_pos.z,
            );
            target_pos.x = wx - ro.x;
            target_pos.z = wz - ro.z;
            target_pos.y = resolve_outdoor_actor_grounded_y(world, ro_pt, wx, wz, target_pos.y);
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
                PickableResidentId(showcase_pickable_id(&key)),
                Cc0ProceduralRig,
                Cc0Lod0Rig,
                SimCastActor {
                    actor_key: key.clone(),
                    archetype: archetype_for_dna(dna),
                    dna,
                    is_lod0: true,
                    desired_posture: ActorPosture::SitTable,
                    active_posture: None,
                    pose_hint: Cc0PoseHint::None,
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
                    wardrobe_override: None,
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
                PickableResidentId(showcase_pickable_id(&key)),
                Cc0ProceduralRig,
                Cc0Lod0Rig,
                SimCastActor {
                    actor_key: key.clone(),
                    archetype: archetype_for_dna(server_dna),
                    dna: server_dna,
                    is_lod0: true,
                    desired_posture: ActorPosture::WorkTending,
                    active_posture: None,
                    pose_hint: Cc0PoseHint::None,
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
                    wardrobe_override: None,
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

/// Resolve desired `Cc0RigLod` for a crowd actor relative to camera/player `focus` (NOT
/// `render_origin`!) with hysteresis around `CC0_LOD2_MIN_DISTANCE_M = 38 m`.
pub(crate) fn crowd_cc0_rig_lod_for_focus(
    world_pos: Vec3,
    focus: Vec3,
    is_lod0: bool,
    currently_lod2: bool,
) -> Cc0RigLod {
    if is_lod0 {
        return Cc0RigLod::Lod0;
    }
    let dist_sq = world_pos.distance_squared(focus);
    let threshold = if currently_lod2 {
        CC0_LOD2_MIN_DISTANCE_M - 2.25
    } else {
        CC0_LOD2_MIN_DISTANCE_M + 2.25
    };
    if dist_sq > threshold * threshold {
        Cc0RigLod::Lod2
    } else {
        Cc0RigLod::Lod1
    }
}

/// Canonical height scale shared identically across `CrowdCC0` (`LOD0`/`LOD1`/`LOD2`) and `VAT`.
#[inline]
pub(crate) fn crowd_height_scale_from_dna(dna: ResidentDNA) -> f32 {
    (dna.height_meters() / 1.718).clamp(0.75, 1.15)
}

/// Canonical spawn specification for any CC0 v3 character actor (player, transit riders,
/// vehicle drivers, clerks, porters, showcases, or crowd citizens).
#[derive(Clone, Debug)]
pub struct Cc0ActorSpawnSpec {
    pub name: String,
    pub actor_key: String,
    pub pickable_id: Option<u64>,
    pub dna: ResidentDNA,
    pub lod: Cc0BodyLod,
    pub world_pos: Vec3,
    pub yaw_rad: f32,
    pub posture: ActorPosture,
    pub pose_hint: Cc0PoseHint,
    pub held_prop: ActorHeldProp,
    pub working: bool,
    pub phase_offset_s: f32,
    pub move_speed_mps: f32,
    pub height_scale: Option<f32>,
    pub wardrobe_override: Option<AssembledWardrobeSpec>,
    pub visibility: Visibility,
}

impl Cc0ActorSpawnSpec {
    pub fn new(
        actor_key: impl Into<String>,
        dna: ResidentDNA,
        lod: Cc0BodyLod,
        world_pos: Vec3,
        yaw_rad: f32,
    ) -> Self {
        let key = actor_key.into();
        let name = format!("CanonicalCC0_{key}");
        Self {
            name,
            actor_key: key,
            pickable_id: None,
            dna,
            lod,
            world_pos,
            yaw_rad,
            posture: ActorPosture::IdleRelaxed,
            pose_hint: Cc0PoseHint::None,
            held_prop: ActorHeldProp::None,
            working: false,
            phase_offset_s: (dna.seed & 31) as f32 * 0.13,
            move_speed_mps: 0.0,
            height_scale: None,
            wardrobe_override: None,
            visibility: Visibility::Visible,
        }
    }

    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    pub fn with_pickable_id(mut self, id: u64) -> Self {
        self.pickable_id = Some(id);
        self
    }

    pub fn with_posture(mut self, posture: ActorPosture) -> Self {
        self.posture = posture;
        self
    }

    pub fn with_pose_hint(mut self, pose_hint: Cc0PoseHint) -> Self {
        self.pose_hint = pose_hint;
        self
    }

    pub fn with_held_prop(mut self, prop: ActorHeldProp) -> Self {
        self.held_prop = prop;
        self
    }

    pub fn with_working(mut self, working: bool) -> Self {
        self.working = working;
        self
    }

    pub fn with_phase_offset_s(mut self, phase: f32) -> Self {
        self.phase_offset_s = phase;
        self
    }

    pub fn with_move_speed_mps(mut self, speed: f32) -> Self {
        self.move_speed_mps = speed;
        self
    }

    pub fn with_height_scale(mut self, scale: f32) -> Self {
        self.height_scale = Some(scale);
        self
    }

    pub fn with_wardrobe_override(mut self, spec: AssembledWardrobeSpec) -> Self {
        self.wardrobe_override = Some(spec);
        self
    }

    pub fn with_visibility(mut self, visibility: Visibility) -> Self {
        self.visibility = visibility;
        self
    }
}

/// Spawn a canonical CC0 v3 character actor directly from [`CharacterAssetRegistry`].
///
/// Attaches [`Cc0ProceduralRig`], [`SimCastActor`], [`WorldAssetRoot`], optional
/// [`PickableResidentId`], and [`Cc0Lod0Rig`] / [`Cc0Lod2Rig`] so wardrobe assembly,
/// biomechanics, hand props, and VOR gaze engage automatically in `PostUpdate`.
pub fn spawn_canonical_cc0_actor(
    commands: &mut Commands,
    registry: &CharacterAssetRegistry,
    spec: Cc0ActorSpawnSpec,
) -> Entity {
    let detune = actor_speed_detune(&spec.actor_key);
    let archetype = archetype_for_dna(spec.dna);
    let h_scale = spec
        .height_scale
        .unwrap_or_else(|| crowd_height_scale_from_dna(spec.dna));
    let is_lod0 = spec.lod == Cc0BodyLod::Lod0;
    let scene = registry.body_scene(spec.lod);
    let working = spec.working || is_working_posture(spec.posture);
    let mut ent_cmd = commands.spawn((
        Name::new(spec.name),
        Cc0ProceduralRig,
        Cc0UnifiedActorRig {
            agent_id: sandbox_world::agents::AgentId(spec.pickable_id.unwrap_or(0) as u32),
            is_protagonist: false,
            lod: spec.lod,
            height_scale: h_scale,
        },
        ActorSimLink(sandbox_world::agents::AgentId(
            spec.pickable_id.unwrap_or(0) as u32,
        )),
        ActorLocomotionState::new(spec.dna.seed, h_scale),
        SkuGestureOverlay::default(),
        ActorPostureInertializer::default(),
        SimCastActor {
            actor_key: spec.actor_key,
            archetype,
            dna: spec.dna,
            is_lod0,
            desired_posture: spec.posture,
            active_posture: None,
            pose_hint: spec.pose_hint,
            desired_held_prop: spec.held_prop,
            working,
            phase_offset_s: spec.phase_offset_s,
            move_speed_mps: spec.move_speed_mps,
            prev_speed_mps: spec.move_speed_mps,
            smoothed_yaw_rad: spec.yaw_rad,
            yaw_vel_rad_s: 0.0,
            idle_speed_detune: detune,
            prev_pos: spec.world_pos,
            wardrobe_tint: living_wardrobe_tint(spec.dna.seed),
            height_scale: h_scale,
            yaw_inertial: InertialSpring1D::default(),
            vor_head_yaw_rad: 0.0,
            micro_acting: MicroActingDirective::default(),
            seat_affordance: None,
            nearby_furn_sdfs: Vec::new(),
            sit_elapsed_s: 0.0,
            wardrobe_override: spec.wardrobe_override,
        },
        WorldAssetRoot(scene),
        Transform::from_translation(spec.world_pos)
            .with_rotation(Quat::from_rotation_y(spec.yaw_rad))
            .with_scale(Vec3::splat(h_scale)),
        spec.visibility,
    ));
    if let Some(pick_id) = spec.pickable_id {
        ent_cmd.insert(PickableResidentId(pick_id));
    }
    match spec.lod {
        Cc0BodyLod::Lod0 => {
            ent_cmd.insert(Cc0Lod0Rig);
        }
        Cc0BodyLod::Lod2 => {
            ent_cmd.insert(Cc0Lod2Rig);
        }
        Cc0BodyLod::Lod1 => {}
    }
    ent_cmd.id()
}

/// Update an existing canonical CC0 actor's world transform, yaw inertialization, posture, and
/// held prop (shared cleanly across transit, clerks, porters, and crowd agents).
#[allow(clippy::too_many_arguments)]
pub fn update_canonical_cc0_actor(
    actor: &mut SimCastActor,
    tf: &mut Transform,
    world_pos: Vec3,
    target_yaw_rad: f32,
    posture: ActorPosture,
    move_speed_mps: f32,
    held_prop: ActorHeldProp,
    dt: f32,
    elapsed_s: f32,
) {
    update_crowd_cc0_actor_timed(
        actor,
        tf,
        world_pos,
        target_yaw_rad,
        posture,
        move_speed_mps,
        held_prop,
        dt,
        elapsed_s,
    );
}

/// Rebind an existing canonical CC0 actor's DNA and/or explicit [`AssembledWardrobeSpec`] in place,
/// despawning stale [`WardrobeAttachedGarment`] children and marking `CC0HumanLOD*Body`/`Eyes`
/// children for immediate face-morph, skin-material, and modular wardrobe re-assembly.
#[allow(clippy::type_complexity)]
pub fn rebind_canonical_cc0_wardrobe(
    commands: &mut Commands,
    actor_ent: Entity,
    actor: &mut SimCastActor,
    new_dna: ResidentDNA,
    wardrobe_override: Option<AssembledWardrobeSpec>,
    children_q: &Query<&Children>,
    wardrobe_nodes: &Query<(Option<&Name>, Has<WardrobeAttachedGarment>)>,
) {
    actor.dna = new_dna;
    actor.archetype = archetype_for_dna(new_dna);
    actor.wardrobe_tint = living_wardrobe_tint(new_dna.seed);
    actor.wardrobe_override = wardrobe_override;

    let mut stack = Vec::with_capacity(48);
    stack.push(actor_ent);
    while let Some(cur) = stack.pop() {
        if let Ok(children) = children_q.get(cur) {
            for child in children.iter() {
                if let Ok((name_opt, is_wardrobe)) = wardrobe_nodes.get(child) {
                    if is_wardrobe {
                        commands.entity(child).try_despawn();
                        continue;
                    }
                    let nm = name_opt.map_or("", Name::as_str);
                    if nm.contains("CC0HumanLOD0Body")
                        || nm.contains("CC0HumanLOD1Body")
                        || nm.contains("CC0HumanLOD2Body")
                        || nm.contains("CC0HumanLOD0Eyes")
                        || nm.contains("CC0HumanLOD1Eyes")
                        || nm.contains("CC0HumanLOD2Eyes")
                    {
                        commands
                            .entity(child)
                            .remove::<ModularWardrobeAttached>()
                            .remove::<CastMaterialPolished>()
                            .insert((PendingActorWardrobeRebuild, PendingActorMaterialPolish));
                    }
                }
                stack.push(child);
            }
        }
    }
}

/// Spawn a crowd CC0 actor with an explicit `ActorHeldProp`, `ActorLaborContext`, `working`
/// shift flag, `Cc0PoseHint`, and universal [`PickableResidentId`] for ISO + ArchViz inspection.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_crowd_cc0_actor_for_focus_with_labor(
    commands: &mut Commands,
    assets: &CharacterCastAssets,
    id: u64,
    dna: ResidentDNA,
    is_lod0: bool,
    world_pos: Vec3,
    focus: Vec3,
    yaw_rad: f32,
    posture: ActorPosture,
    held_prop: ActorHeldProp,
    move_speed_mps: f32,
    phase_offset_s: f32,
    work_role_code: u8,
    current_atomic: u8,
    working: bool,
    pose_hint: Cc0PoseHint,
) -> Entity {
    let key = format!("crowd_{id}");
    let detune = actor_speed_detune(&key);
    let archetype = archetype_for_dna(dna);
    let h_scale = crowd_height_scale_from_dna(dna);
    let rig_lod = if is_lod0 {
        Cc0RigLod::Lod0
    } else if world_pos.distance_squared(focus) > CC0_LOD2_MIN_DISTANCE_M * CC0_LOD2_MIN_DISTANCE_M
    {
        Cc0RigLod::Lod2
    } else {
        Cc0RigLod::Lod1
    };
    let scene = assets.cc0_scene_for_lod(rig_lod);
    let body_lod = match rig_lod {
        Cc0RigLod::Lod0 => Cc0BodyLod::Lod0,
        Cc0RigLod::Lod1 => Cc0BodyLod::Lod1,
        Cc0RigLod::Lod2 => Cc0BodyLod::Lod2,
    };
    let mut ent_cmd = commands.spawn((
        Name::new(format!("CrowdCC0_{id}")),
        CrowdCc0ActorTag,
        PickableResidentId(id),
        Cc0ProceduralRig,
        Cc0UnifiedActorRig {
            agent_id: sandbox_world::agents::AgentId(id as u32),
            is_protagonist: false,
            lod: body_lod,
            height_scale: h_scale,
        },
        ActorSimLink(sandbox_world::agents::AgentId(id as u32)),
        ActorLocomotionState::new(dna.seed, h_scale),
        SkuGestureOverlay::default(),
        ActorPostureInertializer::default(),
        ActorLaborContext {
            work_role_code,
            current_atomic,
        },
        SimCastActor {
            actor_key: key,
            archetype,
            dna,
            is_lod0,
            desired_posture: posture,
            active_posture: None,
            pose_hint,
            desired_held_prop: held_prop,
            working: working || is_working_posture(posture),
            phase_offset_s,
            move_speed_mps,
            prev_speed_mps: move_speed_mps,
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
            wardrobe_override: None,
        },
        WorldAssetRoot(scene),
        Transform::from_translation(world_pos)
            .with_rotation(Quat::from_rotation_y(yaw_rad))
            .with_scale(Vec3::splat(h_scale)),
        Visibility::Visible,
    ));
    if rig_lod == Cc0RigLod::Lod0 {
        ent_cmd.insert(Cc0Lod0Rig);
    } else if rig_lod == Cc0RigLod::Lod2 {
        ent_cmd.insert(Cc0Lod2Rig);
    }
    ent_cmd.id()
}

/// Spawn a crowd CC0 actor with an explicit `ActorHeldProp` (e.g. `WovenMarketTote`, `OpenBook`)
/// and universal [`PickableResidentId`] attached for ISO + ArchViz inspection.
#[allow(dead_code, clippy::too_many_arguments)]
pub(crate) fn spawn_crowd_cc0_actor_for_focus_with_prop(
    commands: &mut Commands,
    assets: &CharacterCastAssets,
    id: u64,
    dna: ResidentDNA,
    is_lod0: bool,
    world_pos: Vec3,
    focus: Vec3,
    yaw_rad: f32,
    posture: ActorPosture,
    held_prop: ActorHeldProp,
    move_speed_mps: f32,
    phase_offset_s: f32,
) -> Entity {
    spawn_crowd_cc0_actor_for_focus_with_labor(
        commands,
        assets,
        id,
        dna,
        is_lod0,
        world_pos,
        focus,
        yaw_rad,
        posture,
        held_prop,
        move_speed_mps,
        phase_offset_s,
        0,
        0,
        is_working_posture(posture),
        Cc0PoseHint::None,
    )
}

/// Update an existing `CrowdCC0` actor with velocity-locked gait speed, smooth inertial yaw
/// turning (`0` 1-frame `180°` snaps!), `compute_foot_bank_rad` turn banking, and `compute_vor_gaze_v13`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn update_crowd_cc0_actor_timed(
    actor: &mut SimCastActor,
    tf: &mut Transform,
    world_pos: Vec3,
    target_yaw_rad: f32,
    posture: ActorPosture,
    move_speed_mps: f32,
    held_prop: ActorHeldProp,
    dt: f32,
    elapsed_s: f32,
) {
    let dt = dt.clamp(1.0 / 240.0, 0.1);
    let teleported = tf.translation.distance_squared(world_pos) > 16.0;
    actor.prev_speed_mps = actor.move_speed_mps;
    if teleported {
        actor.move_speed_mps = move_speed_mps;
        actor.smoothed_yaw_rad = target_yaw_rad;
        actor.yaw_vel_rad_s = 0.0;
        actor.yaw_inertial = InertialSpring1D::default();
        actor.vor_head_yaw_rad = 0.0;
    } else {
        let speed_alpha = 1.0 - (-10.0 * dt).exp();
        actor.move_speed_mps += (move_speed_mps - actor.move_speed_mps) * speed_alpha;
        let dyaw = shortest_angle_delta(actor.smoothed_yaw_rad, target_yaw_rad);
        if dyaw.abs() > 0.65 && actor.yaw_inertial.elapsed_s >= actor.yaw_inertial.duration_s {
            actor.yaw_inertial = InertialSpring1D::start(-dyaw * 0.28, actor.yaw_vel_rad_s, 0.30);
        }
        let yaw_alpha = 1.0 - (-8.5 * dt).exp();
        let max_step = 4.4 * dt;
        let step = (dyaw * yaw_alpha).clamp(-max_step, max_step);
        actor.smoothed_yaw_rad += step;
        let yv_alpha = 1.0 - (-9.5 * dt).exp();
        actor.yaw_vel_rad_s += ((step / dt) - actor.yaw_vel_rad_s) * yv_alpha;
    }
    let inert_off = actor.yaw_inertial.step(dt);
    let vor = compute_vor_gaze_v13(
        actor.smoothed_yaw_rad,
        actor.yaw_vel_rad_s,
        target_yaw_rad,
        elapsed_s + actor.phase_offset_s,
    );
    actor.vor_head_yaw_rad = vor.head_yaw_local_rad;
    actor.desired_posture = if posture.is_locomotion()
        && posture != ActorPosture::CarryBag
        && actor.move_speed_mps < 0.08
    {
        ActorPosture::IdleRelaxed
    } else {
        posture
    };
    actor.desired_held_prop = held_prop;
    actor.working = is_working_posture(actor.desired_posture);
    actor.prev_pos = world_pos;
    tf.translation = world_pos;
    // M4: NEVER rock root Transform from ankles! Pure yaw only; bank/lean live in pelvis/spine.
    tf.rotation = Quat::from_rotation_y(actor.smoothed_yaw_rad + inert_off * 0.22);
}

/// Rebind a recycled pooled `CrowdCC0` entity in place to a new `agent.id` + `ResidentDNA`:
/// updates height, stature scale, DNA, tint, despawns old modular wardrobe children, and flags
/// `CC0Human*Body`/`Eyes` for immediate face-morph, skin-tone, and outfit re-assembly!
#[allow(dead_code, clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn rebind_crowd_cc0_actor_identity(
    commands: &mut Commands,
    ent: Entity,
    actor: &mut SimCastActor,
    tf: &mut Transform,
    id: u64,
    dna: ResidentDNA,
    is_lod0: bool,
    world_pos: Vec3,
    yaw_rad: f32,
    posture: ActorPosture,
    move_speed_mps: f32,
    phase_offset_s: f32,
    children_q: &Query<&Children>,
    wardrobe_nodes: &Query<(Option<&Name>, Has<WardrobeAttachedGarment>)>,
) {
    rebind_crowd_cc0_actor_identity_with_prop(
        commands,
        ent,
        actor,
        tf,
        id,
        dna,
        is_lod0,
        world_pos,
        yaw_rad,
        posture,
        ActorHeldProp::from_posture(posture),
        move_speed_mps,
        phase_offset_s,
        children_q,
        wardrobe_nodes,
    );
}

/// Rebind a recycled pooled `CrowdCC0` entity with an explicit `ActorHeldProp` and updated
/// [`PickableResidentId`] so picking & carried props stay 1:1 synchronized on recycle.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn rebind_crowd_cc0_actor_identity_with_prop(
    commands: &mut Commands,
    ent: Entity,
    actor: &mut SimCastActor,
    tf: &mut Transform,
    id: u64,
    dna: ResidentDNA,
    is_lod0: bool,
    world_pos: Vec3,
    yaw_rad: f32,
    posture: ActorPosture,
    held_prop: ActorHeldProp,
    move_speed_mps: f32,
    phase_offset_s: f32,
    children_q: &Query<&Children>,
    wardrobe_nodes: &Query<(Option<&Name>, Has<WardrobeAttachedGarment>)>,
) {
    let key = format!("crowd_{id}");
    let h_scale = crowd_height_scale_from_dna(dna);
    commands.entity(ent).insert(PickableResidentId(id));
    actor.actor_key = key.clone();
    actor.is_lod0 = is_lod0;
    actor.desired_posture = posture;
    actor.active_posture = None;
    actor.pose_hint = Cc0PoseHint::None;
    actor.desired_held_prop = held_prop;
    actor.working = is_working_posture(posture);
    actor.phase_offset_s = phase_offset_s;
    actor.move_speed_mps = move_speed_mps;
    actor.prev_speed_mps = move_speed_mps;
    actor.smoothed_yaw_rad = yaw_rad;
    actor.yaw_vel_rad_s = 0.0;
    actor.idle_speed_detune = actor_speed_detune(&key);
    actor.prev_pos = world_pos;
    actor.height_scale = h_scale;
    actor.yaw_inertial = InertialSpring1D::default();
    actor.vor_head_yaw_rad = 0.0;
    tf.translation = world_pos;
    tf.rotation = Quat::from_rotation_y(yaw_rad);
    tf.scale = Vec3::splat(h_scale);

    rebind_canonical_cc0_wardrobe(commands, ent, actor, dna, None, children_q, wardrobe_nodes);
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

fn find_actor_ancestor_with_labor(
    start: Entity,
    parents: &Query<&ChildOf>,
    actors: &Query<(&SimCastActor, Option<&ActorLaborContext>)>,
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
    cc0_rigs: &Query<(), (With<Cc0ProceduralRig>, Without<PlayerCastActorRoot>)>,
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
    existing_cast: Option<Res<CharacterCastAssets>>,
    registry: Option<Res<CharacterAssetRegistry>>,
    server: Option<Res<AssetServer>>,
    graphs: Option<ResMut<Assets<AnimationGraph>>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut images: Option<ResMut<Assets<Image>>>,
) {
    if existing_cast.is_some() {
        return;
    }
    let Some(mut materials) = materials else {
        return;
    };
    if let Some(reg) = registry.as_deref() {
        let mut bundle = CharacterCastAssets::from_registry(reg, &mut materials);
        if let Some(mut meshes) = meshes {
            bundle.labor_props = Some(LaborPropMeshes::build_with_materials(
                &mut meshes,
                &mut materials,
            ));
        }
        commands.insert_resource(bundle);
    } else if let (Some(server), Some(mut graphs), Some(mut meshes)) = (server, graphs, meshes) {
        // Headless/isolated test fallback when `CharacterCastPlugin` runs without `CharacterRegistryPlugin`.
        let reg = CharacterAssetRegistry::load_with_images(
            &server,
            &mut graphs,
            &mut meshes,
            &mut materials,
            images.as_deref_mut(),
        );
        let mut bundle = CharacterCastAssets::from_registry(&reg, &mut materials);
        bundle.labor_props = Some(LaborPropMeshes::build_with_materials(
            &mut meshes,
            &mut materials,
        ));
        commands.insert_resource(reg);
        commands.insert_resource(bundle);
    }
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
            FurnKind::Chair
                | FurnKind::DiningChair
                | FurnKind::Barstool
                | FurnKind::TransitSeat
                | FurnKind::Armchair
                | FurnKind::Sofa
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
                    | FurnKind::Armchair
                    | FurnKind::Sofa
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

/// Project seated left (`side_sign = -1.0`) or right (`+1.0`) outward-positive thigh lateral
/// splay (`rad`, `> 0` spreads knee outward) via `zeroclip_v14::project_foot_clear_of_chair_and_table`
/// in rotated world XZ at actual storey `y` (`M5` symmetric splay sign fix!).
pub fn project_seated_thigh_splay_rad(actor: &SimCastActor, side_sign: f32) -> f32 {
    let default_outward = if actor.seat_affordance.is_some() {
        0.06_f32
    } else {
        0.04_f32
    };
    if actor.seat_affordance.is_none() && actor.nearby_furn_sdfs.is_empty() {
        return default_outward;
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
    // Outward deflection is along `side_sign` (`-1` for left, `+1` for right in this frame);
    // return outward-positive splay (`> 0` moves each thigh away from the midline!).
    (side_sign * local_lateral_delta * 0.6 + default_outward * 0.65).clamp(-0.14, 0.22)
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
        let castle = region.citadel()?;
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

/// Returns `true` when `(dx, dz)` relative to a `CivicPlaza` center lies inside the central
/// octagonal reflecting water basin cutout (`oct_proj <= apothem_m`, matching `CIVIC_BASIN_LAYOUT`
/// in `third_places.rs` and `plaza_elevation.rs`).
#[inline]
pub(crate) fn civic_plaza_point_in_basin_cutout(dx: f32, dz: f32, apothem_m: f32) -> bool {
    const OCT_COS_22_5: f32 = 0.923_879_5;
    const OCT_SIN_22_5: f32 = 0.382_683_4;
    let adx = dx.abs();
    let adz = dz.abs();
    let oct_proj = adx.max(adz) * OCT_COS_22_5 + adx.min(adz) * OCT_SIN_22_5;
    oct_proj <= apothem_m
}

/// Resolve the base terrain or parcel-pad elevation (`m`) for a third-place 2K overlay anchor so
/// `CivicPlazaFlagstones2K` tracks DEM `terrain_y` (`chunk.rs:1400`) and `CafePatioFlagstones2K` /
/// `TavernTerraceCobble2K` track their building parcel `pad_y` (`chunk.rs:1556`) to `0.000 mm`.
pub(crate) fn third_place_2k_anchor_base_y(
    world: &Sandbox,
    site: &worldgen::regional::ThirdPlaceSite,
) -> f32 {
    let (wi, di) = site.kind.footprint_m();
    match site.kind {
        worldgen::regional::ThirdPlaceKind::CivicPlaza => {
            let cx = wi as f32 * 0.5 - 0.5;
            let cz = di as f32 * 0.5 - 0.5;
            crate::assembly_view::terrain_y(world, site.min, cx, cz)
        }
        worldgen::regional::ThirdPlaceKind::Cafe
        | worldgen::regional::ThirdPlaceKind::TavernPub => {
            let sandbox_world::WorldSource::Region(region) = world.worldgen() else {
                return 0.0;
            };
            region
                .parcel_pad_at(site.id)
                .map_or(0.0, |pad| pad.pad_cm as f32 * 0.01)
        }
    }
}

/// Build the per-vertex DEM-draped `CivicPlazaFlagstones2K` mesh at `terrain_y + slab_local_y`
/// (stored relative to `anchor_base_y` on the `ThirdPlace2K_CivicPlaza` root) while omitting all
/// triangles inside the central octagonal reflecting water basin (`r <= 2.76 m`, matching
/// `CIVIC_BASIN_LAYOUT` in `third_places.rs`) so the 2K flagstones never submerge or Z-fight with
/// the dark slate floor (`0.226`), reflecting water (`0.455`), or graphite coping (`0.510`).
pub(crate) fn build_draped_civic_plaza_flagstone_mesh(
    w: f32,
    d: f32,
    slab_local_y: f32,
    uv_tile_m: f32,
    anchor_base_y: f32,
    sample_terrain_y: impl Fn(f32, f32) -> f32,
) -> Mesh {
    let nx = 48usize;
    let nz = 48usize;
    let width_x = (w - 0.44).max(4.0);
    let depth_z = (d - 0.44).max(4.0);
    let cx = w * 0.5;
    let cz = d * 0.5;
    let tile = uv_tile_m.max(0.25);

    let mut positions = Vec::with_capacity((nx + 1) * (nz + 1));
    let mut normals = Vec::with_capacity((nx + 1) * (nz + 1));
    let mut uvs = Vec::with_capacity((nx + 1) * (nz + 1));
    let mut in_basin = Vec::with_capacity((nx + 1) * (nz + 1));

    for iz in 0..=nz {
        let vz = iz as f32 / nz as f32;
        let lz = cz + (vz - 0.5) * depth_z;
        for ix in 0..=nx {
            let ux = ix as f32 / nx as f32;
            let lx = cx + (ux - 0.5) * width_x;
            let ty = sample_terrain_y(lx, lz);
            let along_x = sample_terrain_y(lx + 0.5, lz) - sample_terrain_y(lx - 0.5, lz);
            let along_z = sample_terrain_y(lx, lz + 0.5) - sample_terrain_y(lx, lz - 0.5);
            let normal = Vec3::new(-along_x, 1.0, -along_z)
                .normalize_or(Vec3::Y)
                .to_array();
            positions.push([lx, slab_local_y + (ty - anchor_base_y), lz]);
            normals.push(normal);
            uvs.push([(ux * width_x) / tile, (vz * depth_z) / tile]);
            in_basin.push(civic_plaza_point_in_basin_cutout(
                lx - cx,
                lz - cz,
                CIVIC_PLAZA_BASIN_CUTOUT_APOTHEM_M,
            ));
        }
    }

    let mut indices = Vec::with_capacity(nx * nz * 6);
    let stride = (nx + 1) as u32;
    let emit_if_outside_basin = |indices: &mut Vec<u32>, i0: u32, i1: u32, i2: u32| {
        let a = i0 as usize;
        let b = i1 as usize;
        let c = i2 as usize;
        if in_basin[a] || in_basin[b] || in_basin[c] {
            return;
        }
        let mx = (positions[a][0] + positions[b][0] + positions[c][0]) / 3.0 - cx;
        let mz = (positions[a][2] + positions[b][2] + positions[c][2]) / 3.0 - cz;
        if civic_plaza_point_in_basin_cutout(mx, mz, CIVIC_PLAZA_BASIN_CUTOUT_APOTHEM_M) {
            return;
        }
        indices.extend_from_slice(&[i0, i1, i2]);
    };
    for iz in 0..nz as u32 {
        for ix in 0..nx as u32 {
            let a = iz * stride + ix;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            emit_if_outside_basin(&mut indices, a, c, b);
            emit_if_outside_basin(&mut indices, b, c, d);
        }
    }

    let mut mesh = Mesh::new(
        bevy::mesh::PrimitiveTopology::TriangleList,
        bevy::asset::RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    let _ = mesh.generate_tangents();
    mesh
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
    let world_seed = expedition.as_deref().map_or(0, |e| e.world.seed());
    let targets: Vec<(
        worldgen::Point,
        worldgen::regional::ThirdPlaceKind,
        Vec3,
        f32,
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
                        let anchor_base_y = third_place_2k_anchor_base_y(&exp.world, site);
                        let base = ground(site.min) - ro
                            + Vec3::new(-0.5, crate::assembly_view::FLOOR + anchor_base_y, -0.5);
                        Some((
                            site.min,
                            site.kind,
                            base,
                            wi as f32,
                            di as f32,
                            anchor_base_y,
                        ))
                    } else {
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    let mut existing: HashMap<(worldgen::Point, u64), Entity> = HashMap::new();
    for (ent, tag, _) in &anchors {
        existing.insert((tag.0, tag.1), ent);
    }

    if !targets.is_empty() {
        use crate::assembly_view::alpine_sanctuary::{
            build_tiled_ground_mesh, load_tiled_pbr_material,
        };
        let mut flagstone_mat: Option<Handle<StandardMaterial>> = None;
        let mut cobble_mat: Option<Handle<StandardMaterial>> = None;

        for (site_min, kind, base, w, d, anchor_base_y) in targets {
            if let Some(ent) = existing.remove(&(site_min, world_seed)) {
                if let Ok((_, _, mut tf)) = anchors.get_mut(ent) {
                    tf.translation = base;
                }
                continue;
            }
            let root = commands
                .spawn((
                    Name::new(format!("ThirdPlace2K_{kind:?}")),
                    ThirdPlace2KAnchor(site_min, world_seed),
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
                    let draped_mesh = if let Some(exp) = expedition.as_deref() {
                        build_draped_civic_plaza_flagstone_mesh(
                            w,
                            d,
                            0.202,
                            2.05,
                            anchor_base_y,
                            |lx, lz| {
                                crate::assembly_view::terrain_y(
                                    &exp.world,
                                    site_min,
                                    lx - 0.5,
                                    lz - 0.5,
                                )
                            },
                        )
                    } else {
                        build_draped_civic_plaza_flagstone_mesh(
                            w,
                            d,
                            0.202,
                            2.05,
                            anchor_base_y,
                            |_, _| anchor_base_y,
                        )
                    };
                    commands.spawn((
                        Name::new("CivicPlazaFlagstones2K"),
                        crate::assembly_view::surfaces::PendingExtendedSurfaceUpgrade::Flagstone,
                        Mesh3d(meshes.add(draped_mesh)),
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
                        crate::assembly_view::surfaces::PendingExtendedSurfaceUpgrade::Flagstone,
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
                        crate::assembly_view::surfaces::PendingExtendedSurfaceUpgrade::Cobble,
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
                    if dyaw.abs() > 0.55
                        && actor.yaw_inertial.elapsed_s >= actor.yaw_inertial.duration_s
                    {
                        actor.yaw_inertial =
                            InertialSpring1D::start(-dyaw * 0.30, actor.yaw_vel_rad_s, 0.28);
                    }
                    let yaw_alpha = 1.0 - (-12.0 * dt).exp();
                    let max_step = 4.2 * dt;
                    let step = (dyaw * yaw_alpha).clamp(-max_step, max_step);
                    actor.smoothed_yaw_rad += step;
                    let yv_alpha = 1.0 - (-9.5 * dt).exp();
                    let spd_alpha = 1.0 - (-10.0 * dt).exp();
                    actor.yaw_vel_rad_s += ((step / dt) - actor.yaw_vel_rad_s) * yv_alpha;
                    actor.prev_speed_mps = actor.move_speed_mps;
                    actor.move_speed_mps +=
                        (spec.move_speed_mps - actor.move_speed_mps) * spd_alpha;
                    actor.prev_pos = target_pos;
                    actor.seat_affordance = seat_sdf;
                    actor.nearby_furn_sdfs = nearby_sdfs;
                    actor.working = matches!(spec.posture, ActorPosture::WorkTending);

                    let inert_off = actor.yaw_inertial.step(dt);
                    let vor = compute_vor_gaze_v13(
                        actor.smoothed_yaw_rad,
                        actor.yaw_vel_rad_s,
                        spec.yaw_rad,
                        time.elapsed_secs() + actor.phase_offset_s,
                    );
                    actor.vor_head_yaw_rad = vor.head_yaw_local_rad;
                    // M4: NEVER rock or slide root `Transform` from ankles! Keep feet planted flat;
                    // contrapposto sway, cornering bank, and 0.24 Hz breathing apply inside pelvis/spine.
                    let yaw_rot = Quat::from_rotation_y(actor.smoothed_yaw_rad + inert_off * 0.25);
                    tf.translation = target_pos;
                    tf.rotation = yaw_rot;
                    actor.desired_posture = spec.posture;
                    actor.desired_held_prop = spec.held_prop;
                }
            } else {
                let detune = actor_speed_detune(spec.actor_id);
                let archetype = spec.archetype;
                let h_scale = 1.0_f32;
                commands.spawn((
                    Name::new(format!("SimCast_{}", spec.actor_id)),
                    PickableResidentId(showcase_pickable_id(spec.actor_id)),
                    Cc0ProceduralRig,
                    Cc0Lod0Rig,
                    Cc0UnifiedActorRig {
                        agent_id: sandbox_world::agents::AgentId(0),
                        is_protagonist: false,
                        lod: Cc0BodyLod::Lod0,
                        height_scale: h_scale,
                    },
                    ActorLocomotionState::new(spec.dna.seed, h_scale),
                    SkuGestureOverlay::default(),
                    ActorPostureInertializer::default(),
                    SimCastActor {
                        actor_key: spec.actor_id.to_string(),
                        archetype,
                        dna: spec.dna,
                        is_lod0: true,
                        desired_posture: spec.posture,
                        active_posture: None,
                        pose_hint: Cc0PoseHint::None,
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
                        wardrobe_override: None,
                    },
                    WorldAssetRoot(assets.lod0_scene.clone()),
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

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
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
            Has<Cc0Lod0Rig>,
            Has<Cc0Lod2Rig>,
            Has<crate::assembly_view::inhabited::PatientFigure>,
            Option<&mut ActorLaborContext>,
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
    children_q: Query<&Children>,
    wardrobe_nodes: Query<(Option<&Name>, Has<WardrobeAttachedGarment>)>,
) {
    let Some(assets) = assets.as_deref() else {
        return;
    };

    if !bridge.active || bridge.residents.is_empty() {
        for (ent, _, _, _, _, _, _, _, _) in &spawned {
            commands.entity(ent).try_despawn();
        }
        return;
    }

    let in_shop = expedition
        .as_deref()
        .is_some_and(crate::shop_encounter::in_shop);
    let cam_pos = cameras
        .iter()
        .next()
        .map_or(Vec3::ZERO, |tf| tf.translation);
    let mut by_id: HashMap<u64, Entity> = HashMap::new();
    for (ent, tag, _, _, _, _, _, _, _) in &spawned {
        by_id.insert(tag.0, ent);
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
        (!e.world.is_indoors() && e.world.player_level() == 0)
            .then(|| (&e.world, e.render_origin, ground(e.render_origin)))
    });
    for (idx, obs) in bridge.residents.iter().enumerate() {
        let is_supine = obs.sleeping || obs.posture == ActorPosture::SupineBed;
        let fitted = bridge.contacts.contains_key(&obs.resident_id);
        // A high isometric camera can be several floors away from the
        // hands at the centre of the image. Keep the articulated fingers
        // on visible contacts in the current floor's near-to-far budget.
        let needs_hands = in_shop || (fitted && obs.visible && idx < MAX_LOD0_HERO_ENTITIES);
        let resolved_override = obs.wardrobe_override.clone().or_else(|| {
            obs.is_patient
                .then(|| clinical_patient_wardrobe_spec(obs.dna))
        });
        let mut obs_world_pos = obs.world_pos;
        if !is_supine && let Some((world, ro_pt, ro)) = outdoor_grounding_ctx {
            let (wx, wz) = crate::assembly_view::crowd::nudge_off_raised_plaza_obstacle(
                world,
                ro.x + obs_world_pos.x,
                ro.z + obs_world_pos.z,
            );
            obs_world_pos.x = wx - ro.x;
            obs_world_pos.z = wz - ro.z;
            obs_world_pos.y =
                resolve_outdoor_actor_grounded_y(world, ro_pt, wx, wz, obs_world_pos.y);
        }
        let vis = if obs.visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        let organic_yaw_bias =
            ((obs.resident_id.wrapping_mul(2_654_435_761) & 0xff) as f32 / 255.0 - 0.5) * 0.22;
        let existing_ent = by_id.remove(&obs.resident_id);
        let mut respawn_existing = false;
        if let Some(ent) = existing_ent
            && let Ok((
                _,
                _,
                mut actor,
                mut tf,
                mut cur_vis,
                is_lod0_rig,
                is_lod2_rig,
                has_patient_marker,
                mut labor_ctx_opt,
            )) = spawned.get_mut(ent)
        {
            let cur_lod = if is_lod0_rig {
                Cc0RigLod::Lod0
            } else if is_lod2_rig {
                Cc0RigLod::Lod2
            } else {
                Cc0RigLod::Lod1
            };
            let dist_sq = obs_world_pos.distance_squared(cam_pos);
            let lod0_r = LOD0_MAX_DISTANCE_M + if is_lod0_rig { 2.0 } else { -2.0 };
            let want_lod0 = needs_hands
                || (obs.visible && idx < MAX_LOD0_HERO_ENTITIES && dist_sq <= lod0_r * lod0_r);
            let want_lod = if want_lod0 {
                Cc0RigLod::Lod0
            } else {
                crowd_cc0_rig_lod_for_focus(obs_world_pos, cam_pos, false, is_lod2_rig)
            };
            if want_lod != cur_lod {
                commands.entity(ent).try_despawn();
                respawn_existing = true;
            } else {
                if obs.is_patient && !has_patient_marker {
                    commands
                        .entity(ent)
                        .insert(crate::assembly_view::inhabited::PatientFigure(
                            obs.resident_id,
                        ));
                } else if !obs.is_patient && has_patient_marker {
                    commands
                        .entity(ent)
                        .remove::<crate::assembly_view::inhabited::PatientFigure>();
                }
                let prev_role_code = labor_ctx_opt.as_ref().map_or(0, |c| c.work_role_code);
                let workwear_changed =
                    actor.working != obs.working || prev_role_code != obs.work_role_code;
                if let Some(ref mut ctx) = labor_ctx_opt {
                    ctx.work_role_code = obs.work_role_code;
                    ctx.current_atomic = obs.current_atomic;
                } else {
                    commands.entity(ent).insert(ActorLaborContext {
                        work_role_code: obs.work_role_code,
                        current_atomic: obs.current_atomic,
                    });
                }
                actor.working = obs.working;
                actor.pose_hint = pose_hint_for_atomic_code(obs.current_atomic);
                if actor.wardrobe_override != resolved_override
                    || (resolved_override.is_none() && workwear_changed)
                {
                    rebind_canonical_cc0_wardrobe(
                        &mut commands,
                        ent,
                        &mut actor,
                        obs.dna,
                        resolved_override.clone(),
                        &children_q,
                        &wardrobe_nodes,
                    );
                } else {
                    actor.dna = obs.dna;
                }
                actor.is_lod0 = want_lod0;

                if is_supine || fitted {
                    // The surveyed seat, bed or panel fixes the actor's
                    // position and yaw in the frame of the fitting.
                    actor.sit_elapsed_s = 0.0;
                    actor.prev_speed_mps = 0.0;
                    actor.move_speed_mps = 0.0;
                    actor.yaw_vel_rad_s = 0.0;
                    actor.smoothed_yaw_rad = obs.yaw_rad;
                    actor.prev_pos = obs_world_pos;
                    actor.seat_affordance = None;
                    actor.nearby_furn_sdfs = obs.nearby_furn_sdfs.clone();
                    actor.desired_posture = if is_supine {
                        ActorPosture::SupineBed
                    } else {
                        obs.posture
                    };
                    actor.desired_held_prop = ActorHeldProp::None;
                    tf.translation = obs_world_pos;
                    tf.rotation = Quat::from_rotation_y(obs.yaw_rad);
                    cur_vis.set_if_neq(vis);
                } else {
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
                        let delta_xz =
                            Vec2::new(tf.translation.x - prev.x, tf.translation.z - prev.z);
                        let inst_speed = delta_xz.length() / dt;
                        let spd_alpha = 1.0 - (-8.0 * dt).exp();
                        actor.move_speed_mps = if departure.is_some() {
                            inst_speed
                        } else {
                            actor.move_speed_mps + (inst_speed - actor.move_speed_mps) * spd_alpha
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
                        if dyaw.abs() > 0.55
                            && actor.yaw_inertial.elapsed_s >= actor.yaw_inertial.duration_s
                        {
                            actor.yaw_inertial =
                                InertialSpring1D::start(-dyaw * 0.28, actor.yaw_vel_rad_s, 0.28);
                        }
                        let limit = if departure.is_some() {
                            5.85 * dt
                        } else {
                            3.8 * dt
                        };
                        let step = (dyaw * yaw_alpha).clamp(-limit, limit);
                        actor.smoothed_yaw_rad += step;
                        let yv_alpha = 1.0 - (-9.0 * dt).exp();
                        actor.yaw_vel_rad_s += ((step / dt) - actor.yaw_vel_rad_s) * yv_alpha;
                    }
                    actor.prev_pos = tf.translation;
                    actor.seat_affordance = active_seat_sdf;
                    actor.nearby_furn_sdfs = active_nearby_sdfs;

                    let inert_off = actor.yaw_inertial.step(dt);
                    let vor = compute_vor_gaze_v13(
                        actor.smoothed_yaw_rad,
                        actor.yaw_vel_rad_s,
                        obs.yaw_rad,
                        time.elapsed_secs() + actor.phase_offset_s,
                    );
                    actor.vor_head_yaw_rad = vor.head_yaw_local_rad;
                    // M4: Pure root yaw only — NEVER rock root Transform from ankles!
                    tf.rotation = Quat::from_rotation_y(actor.smoothed_yaw_rad + inert_off * 0.22);

                    let effective_posture =
                        if seated_pose || matches!(obs.posture, ActorPosture::UseToilet) {
                            obs.posture
                        } else if let Some(t) = departure {
                            if (0.16..0.91).contains(&t) {
                                if obs.carrying_item.is_some() {
                                    ActorPosture::CarryBag
                                } else {
                                    ActorPosture::WalkNatural
                                }
                            } else {
                                ActorPosture::IdleRelaxed
                            }
                        } else if actor.move_speed_mps > 0.16 {
                            if obs.carrying_item.is_some() {
                                ActorPosture::CarryBag
                            } else if obs.posture.is_locomotion() {
                                obs.posture
                            } else {
                                ActorPosture::WalkNatural
                            }
                        } else if obs.posture.is_locomotion()
                            && obs.posture != ActorPosture::CarryBag
                            && actor.move_speed_mps < 0.08
                        {
                            ActorPosture::IdleRelaxed
                        } else {
                            obs.posture
                        };
                    actor.desired_posture = effective_posture;
                    actor.desired_held_prop = if obs.held_prop != ActorHeldProp::None {
                        obs.held_prop
                    } else {
                        held_prop_for_carried_item(obs.carrying_item, effective_posture)
                    };
                    cur_vis.set_if_neq(vis);
                }
            }
        }
        if existing_ent.is_none() || respawn_existing {
            let key = format!("resident_{}", obs.resident_id);
            let detune = actor_speed_detune(&key);
            let tint = living_wardrobe_tint(obs.dna.seed);
            let archetype = archetype_for_dna(obs.dna);
            let h_scale = living_height_scale(obs.dna.seed);
            let rig_lod = if needs_hands {
                Cc0RigLod::Lod0
            } else {
                select_cc0_rig_lod(obs_world_pos.distance(cam_pos), obs.visible, idx)
            };
            let is_lod0 = rig_lod == Cc0RigLod::Lod0;
            let scene = assets.cc0_scene_for_lod(rig_lod);
            let init_yaw = if is_supine
                || fitted
                || matches!(
                    obs.posture,
                    ActorPosture::SitTable | ActorPosture::UseToilet
                ) {
                obs.yaw_rad
            } else {
                obs.yaw_rad + organic_yaw_bias
            };
            let init_posture = if is_supine {
                ActorPosture::SupineBed
            } else if obs.posture.is_locomotion() && obs.posture != ActorPosture::CarryBag {
                ActorPosture::IdleRelaxed
            } else {
                obs.posture
            };
            let init_prop = if is_supine || fitted {
                ActorHeldProp::None
            } else if obs.held_prop != ActorHeldProp::None {
                obs.held_prop
            } else {
                held_prop_for_carried_item(obs.carrying_item, init_posture)
            };
            let linked_agent = expedition
                .as_deref()
                .and_then(|e| e.world.agent_store().slot_for_stable_id(obs.resident_id))
                .unwrap_or(sandbox_world::agents::AgentId(0));
            let body_lod = match rig_lod {
                Cc0RigLod::Lod0 => Cc0BodyLod::Lod0,
                Cc0RigLod::Lod1 => Cc0BodyLod::Lod1,
                Cc0RigLod::Lod2 => Cc0BodyLod::Lod2,
            };
            let mut spawned_ent = commands.spawn((
                Name::new(format!("LivingResidentCC0_{}", obs.resident_id)),
                LivingResidentActorRoot(obs.resident_id),
                PickableResidentId(obs.resident_id),
                Cc0ProceduralRig,
                Cc0UnifiedActorRig {
                    agent_id: linked_agent,
                    is_protagonist: false,
                    lod: body_lod,
                    height_scale: h_scale,
                },
                ActorSimLink(linked_agent),
                ActorLocomotionState::new(obs.dna.seed, h_scale),
                SkuGestureOverlay::default(),
                ActorPostureInertializer::default(),
                ActorLaborContext {
                    work_role_code: obs.work_role_code,
                    current_atomic: obs.current_atomic,
                },
                SimCastActor {
                    actor_key: key,
                    archetype,
                    dna: obs.dna,
                    is_lod0,
                    desired_posture: init_posture,
                    active_posture: None,
                    pose_hint: pose_hint_for_atomic_code(obs.current_atomic),
                    desired_held_prop: init_prop,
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
                    seat_affordance: if is_supine {
                        None
                    } else {
                        obs.seat_affordance.clone()
                    },
                    nearby_furn_sdfs: obs.nearby_furn_sdfs.clone(),
                    sit_elapsed_s: 0.0,
                    wardrobe_override: resolved_override,
                },
                WorldAssetRoot(scene),
                Transform::from_translation(obs_world_pos)
                    .with_rotation(Quat::from_rotation_y(init_yaw))
                    .with_scale(Vec3::splat(h_scale)),
                vis,
            ));
            if obs.is_patient {
                spawned_ent.insert(crate::assembly_view::inhabited::PatientFigure(
                    obs.resident_id,
                ));
            }
            if rig_lod == Cc0RigLod::Lod0 {
                spawned_ent.insert(Cc0Lod0Rig);
            } else if rig_lod == Cc0RigLod::Lod2 {
                spawned_ent.insert(Cc0Lod2Rig);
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

/// Attaches modular `modular_wardrobe_v3_sculpt.glb` (`LOD0` `72j`) or
/// `modular_wardrobe_v3_lod1.glb` (`LOD1`/`LOD2` `38j`) garments, hairstyles, and footwear onto
/// newly spawned CC0 characters sharing their `SkinnedMesh`, honors `actor.wardrobe_override` 1:1,
/// wires WGPU OGC cloth XPBD (`OgcClothSimJob` + `OgcGarmentMaterial`) for `LOD0` flowing
/// primitives (`<= 8` jobs), and writes initial `12` face PCA morph weights!
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn assemble_resident_wardrobe_meshes(
    mut commands: Commands,
    mut assets: Option<ResMut<CharacterCastAssets>>,
    circadian: Option<Res<CircadianLightingState>>,
    expedition: Option<Res<Expedition>>,
    parents: Query<&ChildOf>,
    actors: Query<(&SimCastActor, Option<&ActorLaborContext>)>,
    actor_transforms: Query<&Transform, With<SimCastActor>>,
    player_roots: Query<(), With<PlayerCastActorRoot>>,
    existing_ogc_jobs: Query<(), With<OgcClothSimJob>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut buffers: ResMut<Assets<bevy::render::storage::ShaderBuffer>>,
    mut ogc_materials: ResMut<Assets<OgcGarmentMaterial>>,
    mut bodies: Query<
        (
            Entity,
            Option<&Name>,
            &SkinnedMesh,
            &Mesh3d,
            Option<&Cc0OriginalBodyMesh>,
            Option<&mut MorphWeights>,
        ),
        (
            Without<ModularWardrobeAttached>,
            Or<(Added<SkinnedMesh>, With<PendingActorWardrobeRebuild>)>,
        ),
    >,
) {
    let Some(assets) = assets.as_deref_mut() else {
        return;
    };
    const MAX_ACTIVE_OGC_CLOTH_JOBS: usize = 8;
    let mut active_ogc_jobs = existing_ogc_jobs.iter().count();
    let (hour, temp_c) = circadian.as_deref().map_or((14.0, 18.0), |c| {
        (f32::from(c.minute_of_day) / 60.0, c.ambient_temp_c)
    });
    let precip = expedition.as_deref().map_or(PrecipitationState::None, |e| {
        e.world.weather().precipitation_state
    });

    for (body_ent, name_opt, skinned, body_mesh_h, orig_body_opt, morph_opt) in &mut bodies {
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
        let Some(actor_ent) = find_actor_ancestor_with_labor(body_ent, &parents, &actors) else {
            continue;
        };
        let Ok((actor, labor_ctx)) = actors.get(actor_ent) else {
            continue;
        };

        let actor_precip = if let Some(exp) = expedition.as_deref()
            && let Ok(actor_tf) = actor_transforms.get(actor_ent)
        {
            if is_actor_outdoors_at_pos(
                &exp.world,
                exp.render_origin,
                actor_tf.translation,
                player_roots.contains(actor_ent),
            ) {
                precip
            } else {
                PrecipitationState::None
            }
        } else {
            precip
        };
        let spec = actor.wardrobe_override.clone().unwrap_or_else(|| {
            let role_profile = labor_ctx.map_or(LaborWorkwearProfile::None, |c| {
                LaborWorkwearProfile::from_work_role_code(c.work_role_code)
            });
            role_workwear_spec(
                actor.dna,
                role_profile,
                hour,
                actor_precip,
                temp_c,
                actor.working,
            )
        });

        // Apply deterministic 12 face PCA morph targets immediately on spawn while keeping the
        // 6 body somatotype morph channels at 0.0 so non-morphing modular wardrobe garments
        // preserve exact sculpted multi-layer clearances (`0` poke-through!).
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
            ent_cmd
                .remove::<PendingActorWardrobeRebuild>()
                .insert(ModularWardrobeAttached);
            if name.contains("CC0HumanLOD0Eyes") {
                ent_cmd.insert(Cc0Lod0MorphTarget(actor_ent));
            }
            continue;
        }

        // Wait until all active wardrobe primitives from the rig's LOD wardrobe GLB finish
        // async loading so no actor ever attaches a partial outfit and marks `ModularWardrobeAttached`.
        let active_mesh_ready = [
            Some(spec.inner_top_mesh_idx),
            Some(spec.bottom_mesh_idx),
            Some(spec.hair_mesh_idx),
            Some(spec.footwear_mesh_idx),
            spec.outer_layer_mesh_idx,
        ]
        .into_iter()
        .flatten()
        .all(|idx| {
            let h_opt = if actor.is_lod0 {
                assets.wardrobe_meshes.get(idx)
            } else {
                assets.wardrobe_lod1_meshes.get(idx)
            };
            h_opt.and_then(|h| meshes.get(h)).is_some()
        });
        if !active_mesh_ready {
            commands
                .entity(body_ent)
                .insert(PendingActorWardrobeRebuild);
            continue;
        }

        let Some(parent_of_body) = parents.get(body_ent).ok().map(ChildOf::parent) else {
            commands
                .entity(body_ent)
                .insert(PendingActorWardrobeRebuild);
            continue;
        };

        // Cull occluded body skin triangles beneath inner tops, trousers, skirts, and coats while
        // preserving exact vertex indices (100% compatible with 42 LOD0 face/FACS morph targets).
        // On LOD1/LOD2, upper-shoulder occlusion is vertex-inclusive (`any` vertex in covered band)
        // so coarse straddling shoulder tris on `cc0_human_v3_sculpt_lod1.glb` never poke through.
        let base_body_handle = orig_body_opt
            .map(|o| o.0.clone())
            .unwrap_or_else(|| body_mesh_h.0.clone());
        let body_occ_mask = compute_body_occlusion_mask(&spec);
        let vertex_inclusive_shoulders = !actor.is_lod0;
        if let Some(orig_body_mesh) = meshes.get(&base_body_handle).cloned() {
            let body_cache_key = (
                base_body_handle.id(),
                body_occ_mask,
                vertex_inclusive_shoulders,
            );
            let occluded_h = if let Some(h) = assets.body_occluded_cache.get(&body_cache_key) {
                h.clone()
            } else {
                let culled = build_occluded_cc0_body_mesh_for_lod(
                    &orig_body_mesh,
                    body_occ_mask,
                    vertex_inclusive_shoulders,
                );
                let h = meshes.add(culled);
                assets.body_occluded_cache.insert(body_cache_key, h.clone());
                h
            };
            commands
                .entity(body_ent)
                .insert((Cc0OriginalBodyMesh(base_body_handle), Mesh3d(occluded_h)));
        } else if orig_body_opt.is_none() {
            commands
                .entity(body_ent)
                .insert(Cc0OriginalBodyMesh(base_body_handle));
        }

        let outer_opt = spec.outer_layer_mesh_idx;
        let has_long_coat = outer_opt.is_some_and(is_long_coat_mesh_idx);
        let has_closed_outer = outer_opt.is_some_and(is_closed_outer_torso_mesh_idx);
        let bottom_is_skirt = is_skirt_mesh_idx(spec.bottom_mesh_idx);
        let bottom_is_overalls = spec.bottom_mesh_idx == 23;
        let bottom_needs_ankle_clearance = !bottom_is_skirt && spec.bottom_mesh_idx != 18;
        let actor_is_seated = matches!(
            actor.desired_posture,
            ActorPosture::SitTable | ActorPosture::SitReading | ActorPosture::UseToilet
        );

        // Determine occluded inner-garment culling bands so trousers/shirts/skirts NEVER punch
        // through closed outer coats, sweaters, parkas, or rain slickers during walking or sitting!
        // When a closed full-torso outer layer (`24..=33`) is worn, omit `WardrobeInnerTop`
        // completely, expand seated outer-sweater pelvis/lumbar shells to `+24 mm`, and apply
        // vertex-inclusive bottom culling (`0.68 m` closed sweaters / `0.38 m` long rain coats)
        // paired with exact hem plane-clipping + inward tuck on long trousers so legs/ankles stay
        // 100% solid below hems with `0` gaps!
        let (bottom_base_bucket, bottom_upper_cull, bottom_cull_any) =
            bottom_cull_spec_for_outer(outer_opt);
        let omit_skirt_under_long_coat = has_long_coat && bottom_is_skirt;
        let use_hem_clip_for_bottom = has_closed_outer
            && !omit_skirt_under_long_coat
            && !(has_long_coat && spec.bottom_mesh_idx == 18);
        let bottom_bucket = bottom_base_bucket
            | (u8::from(bottom_needs_ankle_clearance) << 4)
            | (u8::from(actor_is_seated) << 5)
            | (u8::from(use_hem_clip_for_bottom) << 6);
        let bottom_ankle_cull =
            bottom_needs_ankle_clearance.then_some((0.0_f32, ANKLE_SHOE_CLEARANCE_Y_M));

        // Layered shell clearances (`inflate_m`) across BOTH LOD0 & LOD1/2:
        // Body < InnerTop (+4.5/7.0mm up to y=1.52m) <= Bottom (+2.0..7.5mm, tucked tightly under
        // closed coats/sweaters) < OuterLayer (+16.0/18.5mm standing, +24.0mm seated lumbar/glute
        // up to y=1.54m), plus Hair collar push.
        #[allow(clippy::type_complexity)]
        let mut slots: Vec<(
            &'static str,
            usize,
            Color,
            &CharacterPbrTextures,
            f32,
            bool,
            f32,
            (f32, f32),
            (
                u8,
                Option<(f32, f32)>,
                bool,
                Option<(f32, f32)>,
                f32,
                f32,
                Option<(f32, f32, f32, Option<f32>, bool)>,
            ),
        )> = Vec::with_capacity(5);
        if !has_closed_outer {
            slots.push((
                "WardrobeInnerTop",
                spec.inner_top_mesh_idx,
                spec.inner_color,
                &assets.fabric_tex,
                1.0,
                false,
                if actor.is_lod0 { 0.0045 } else { 0.0070 },
                (0.96, 1.52),
                (1, None, false, None, 0.0, 0.0, None),
            ));
        }
        let bottom_inflate_m = if has_long_coat {
            if actor.is_lod0 { 0.0020 } else { 0.0030 }
        } else if has_closed_outer {
            if actor.is_lod0 { 0.0035 } else { 0.0055 }
        } else if bottom_is_overalls {
            if actor.is_lod0 { 0.0095 } else { 0.0115 }
        } else if bottom_is_skirt {
            if actor.is_lod0 { 0.0065 } else { 0.0085 }
        } else if actor.is_lod0 {
            0.0055
        } else {
            0.0075
        };
        if !omit_skirt_under_long_coat {
            let bottom_hem_clip = if use_hem_clip_for_bottom {
                if has_long_coat {
                    // Long trousers beneath long coats/rain slickers (`hem = 0.539 m`): plane-clip
                    // strictly at `0.542 m` and tuck `[0.38..0.542 m]` inward `-10 mm` (`0` gaps,
                    // `0` knee bleed even in wind!).
                    Some((
                        0.542_f32,
                        LONG_COAT_BOTTOM_CULL_Y_M,
                        0.010_f32,
                        actor_is_seated.then_some(LONG_COAT_BOTTOM_CULL_Y_M),
                        !bottom_is_skirt,
                    ))
                } else {
                    // Bottoms beneath hip-length closed sweaters/coats (`hem = 0.797 m`): plane-clip
                    // cleanly at `0.788 m`, tuck `[0.68..0.788 m]` inward `-10 mm`, and when seated
                    // vertex-inclusively cull all rear/glute/hip triangles touching `>= 0.68 m`!
                    Some((
                        0.788_f32,
                        CLOSED_OUTER_BOTTOM_CULL_Y_M,
                        0.010_f32,
                        actor_is_seated.then_some(CLOSED_OUTER_BOTTOM_CULL_Y_M),
                        !bottom_is_skirt,
                    ))
                }
            } else {
                None
            };
            let effective_upper_cull = if bottom_hem_clip.is_some() {
                None
            } else {
                bottom_upper_cull
            };
            slots.push((
                "WardrobeBottom",
                spec.bottom_mesh_idx,
                spec.bottom_color,
                &assets.fabric_tex,
                1.0,
                actor.is_lod0
                    && is_flowing_ogc_mesh_idx(spec.bottom_mesh_idx)
                    && !has_long_coat
                    && !actor_is_seated,
                bottom_inflate_m,
                if bottom_is_overalls {
                    (0.06, 1.34)
                } else {
                    (0.06, 1.03)
                },
                (
                    bottom_bucket,
                    effective_upper_cull,
                    bottom_cull_any,
                    bottom_ankle_cull,
                    0.0,
                    0.0,
                    bottom_hem_clip,
                ),
            ));
        }
        slots.push((
            "WardrobeHair",
            spec.hair_mesh_idx,
            spec.hair_color,
            &assets.hair_tex,
            1.0,
            false,
            0.0,
            (1.10, 1.80),
            (
                u8::from(has_closed_outer),
                None,
                false,
                None,
                if has_closed_outer { 0.016 } else { 0.008 },
                0.0,
                None,
            ),
        ));
        slots.push((
            "WardrobeFootwear",
            spec.footwear_mesh_idx,
            spec.footwear_color,
            &assets.footwear_tex,
            1.0,
            false,
            0.0,
            (0.0, 0.35),
            (0, None, false, None, 0.0, 0.0, None),
        ));
        if let Some(outer_idx) = outer_opt {
            let seated_lumbar_m = if actor_is_seated && is_closed_outer_torso_mesh_idx(outer_idx) {
                SEATED_OUTER_LUMBAR_INFLATE_M
            } else {
                0.0
            };
            slots.push((
                "WardrobeOuterLayer",
                outer_idx,
                spec.outer_color,
                &assets.fabric_tex,
                1.0,
                actor.is_lod0 && is_flowing_ogc_mesh_idx(outer_idx) && !actor_is_seated,
                if actor.is_lod0 { 0.0160 } else { 0.0185 },
                (0.44, 1.54),
                (
                    u8::from(seated_lumbar_m > 0.0),
                    None,
                    false,
                    None,
                    0.0,
                    seated_lumbar_m,
                    None,
                ),
            ));
        }

        for (
            slot_name,
            mesh_idx,
            color,
            tex_set,
            roughness,
            allow_ogc,
            inflate_m,
            y_range,
            (
                cull_bucket,
                cull_y_range,
                cull_any_vertex,
                extra_any_cull,
                hair_collar_clearance_m,
                seated_lumbar_inflate_m,
                bottom_hem_clip,
            ),
        ) in slots
        {
            let Some(raw_handle) = if actor.is_lod0 {
                assets.wardrobe_meshes.get(mesh_idx)
            } else {
                assets.wardrobe_lod1_meshes.get(mesh_idx)
            }
            .cloned() else {
                continue;
            };
            let Some(raw_mesh) = meshes.get(&raw_handle).cloned() else {
                continue;
            };

            // Extract OGC cloth metadata from inflated positions while retaining raw `COLOR_0`
            // pin weights (sanitizing stray `pin = 1.0` hem corner vertices on long coats so wind
            // never snags & creases the outer hem into an inverted dark blotch!).
            if allow_ogc && actor.is_lod0 && !assets.ogc_cloth_cache.contains_key(&mesh_idx) {
                let mut ogc_src = raw_mesh.clone();
                if is_long_coat_mesh_idx(mesh_idx) {
                    sanitize_ogc_long_coat_hem_pins(&mut ogc_src);
                }
                inflate_wardrobe_mesh_positions_ext(
                    &mut ogc_src,
                    inflate_m,
                    y_range,
                    hair_collar_clearance_m,
                    seated_lumbar_inflate_m,
                );
                tailoring::fit(&raw_mesh, &mut ogc_src, slot_name == "WardrobeInnerTop");
                if let Some(data) =
                    build_ogc_cloth_data_from_mesh(&ogc_src, (actor.dna.seed & 0xffff) as u32)
                {
                    assets.ogc_cloth_cache.insert(mesh_idx, data);
                }
            }

            let is_hair = slot_name == "WardrobeHair";
            let is_shoe = slot_name == "WardrobeFootwear";

            // Build or fetch cached clean mesh (COLOR_0 stripped, occluded inner triangles culled,
            // calibrated shell clearance + seated lumbar expansion + hem clip/tuck + hair collar
            // push + garment tailoring/fold AO applied; `modular_wardrobe_v3_lod1.glb` is natively 38j!).
            let cache_key = (mesh_idx, actor.is_lod0, cull_bucket);
            let clean_handle = if let Some(h) = assets.wardrobe_clean_cache.get(&cache_key) {
                h.clone()
            } else {
                let mut clean = prepare_clean_wardrobe_mesh_ext(
                    &raw_mesh,
                    if seated_lumbar_inflate_m > 0.0 {
                        0.0
                    } else {
                        inflate_m
                    },
                    y_range,
                    cull_y_range,
                    cull_any_vertex,
                    extra_any_cull,
                    hair_collar_clearance_m,
                    false,
                );
                if seated_lumbar_inflate_m > 0.0 {
                    inflate_wardrobe_mesh_positions_ext(
                        &mut clean,
                        inflate_m,
                        y_range,
                        0.0,
                        seated_lumbar_inflate_m,
                    );
                }
                if is_hair {
                    tailoring::line_roots(&mut clean);
                } else if !is_shoe {
                    tailoring::fit(&raw_mesh, &mut clean, slot_name == "WardrobeInnerTop");
                }
                if let Some((clip_y, tuck_start_y, inward_tuck_m, back_cull_y, is_legs)) =
                    bottom_hem_clip
                {
                    clip_and_tuck_wardrobe_bottom_mesh(
                        &mut clean,
                        clip_y,
                        tuck_start_y,
                        inward_tuck_m,
                        back_cull_y,
                        is_legs,
                    );
                }
                if !is_hair && !is_shoe {
                    bake_garment_tailoring_ao_colors(&mut clean, mesh_idx);
                }
                // Fitting a hem or a collar changes the mesh after import.
                // Compute the joint bounds once for this tailored variant.
                // The new child entities below don't inherit the bounds
                // policy of the body that supplied the skeleton.
                if let Err(e) = clean.generate_skinned_mesh_bounds() {
                    warn_once!("Wardrobe slot {mesh_idx} lacks skin bounds: {e:?}");
                }
                let h = meshes.add(clean);
                assets.wardrobe_clean_cache.insert(cache_key, h.clone());
                h
            };

            let _ = (tex_set, roughness);
            let weave = fabric_weave_for_garment_slot(mesh_idx);
            let base_mat = if is_hair {
                build_openpbr_hair_material(
                    color,
                    &assets.hair_tex,
                    assets.hair_anisotropy_tex.as_ref(),
                )
            } else if is_shoe {
                build_openpbr_footwear_material(color, &assets.footwear_tex)
            } else {
                build_openpbr_garment_material(color, weave, assets.fabric_tex_for_weave(weave))
            };
            let safe_color = base_mat.base_color;

            let is_player_actor = player_roots.contains(actor_ent);
            let mut use_ogc = false;
            if allow_ogc
                && actor.is_lod0
                && (active_ogc_jobs < MAX_ACTIVE_OGC_CLOTH_JOBS
                    || (is_player_actor && active_ogc_jobs <= MAX_ACTIVE_OGC_CLOTH_JOBS))
                && let Some(data) = assets.ogc_cloth_cache.get(&mesh_idx)
                && data.has_free_cloth
                && !data.edges.is_empty()
            {
                let lin = safe_color.to_linear();
                let (job, ogc_mat) = create_ogc_garment_resources(
                    data,
                    actor_ent,
                    Vec3::new(0.12, 0.0, 0.99),
                    1.45,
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
                    bevy::camera::visibility::DynamicSkinnedMeshBounds,
                    job,
                    CastMaterialPolished,
                    ModularWardrobeAttached,
                    WardrobeAttachedGarment,
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    ChildOf(parent_of_body),
                ));
                active_ogc_jobs += 1;
                use_ogc = true;
            }

            if !use_ogc {
                let (slot_kind, weave_tag) = if is_hair {
                    (1_u8, 0_u8)
                } else if is_shoe {
                    (2_u8, 0_u8)
                } else {
                    (0_u8, weave.as_index() as u8)
                };
                let mat_key = (slot_kind, weave_tag, quantize_color_key(safe_color));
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
                    bevy::camera::visibility::DynamicSkinnedMeshBounds,
                    CastMaterialPolished,
                    ModularWardrobeAttached,
                    WardrobeAttachedGarment,
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    ChildOf(parent_of_body),
                ));
            }
        }

        let mut body_cmd = commands.entity(body_ent);
        body_cmd
            .remove::<PendingActorWardrobeRebuild>()
            .insert(ModularWardrobeAttached);
        if name.contains("CC0HumanLOD0Body") {
            body_cmd.insert(Cc0Lod0MorphTarget(actor_ent));
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn polish_v35_character_materials(
    mut commands: Commands,
    parents: Query<&ChildOf>,
    actors: Query<&SimCastActor>,
    assets: Option<Res<CharacterCastAssets>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cc0_skin_mat_cache: Local<HashMap<(u8, [u8; 3]), Handle<StandardMaterial>>>,
    mut candidates: Query<
        (
            Entity,
            Option<&Name>,
            &Mesh3d,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        (
            Without<CastMaterialPolished>,
            Or<(
                Added<Mesh3d>,
                Added<MeshMaterial3d<StandardMaterial>>,
                With<PendingActorMaterialPolish>,
            )>,
        ),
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
            commands.entity(entity).insert(PendingActorMaterialPolish);
            continue;
        };
        let mesh_name = name_opt.map_or("", Name::as_str);
        if let Some(mut mesh) = meshes.get_mut(&mesh_h.0) {
            let _ = ensure_character_tangents(&mut mesh);
        }

        let mut polished = orig_mat;
        match classify_v35_mesh_slot(mesh_name) {
            V35MaterialSlot::Skin => {
                if mesh_name.contains("CC0Human") {
                    let skin_color = actor
                        .wardrobe_override
                        .as_ref()
                        .map(|s| s.skin_color)
                        .unwrap_or_else(|| ResidentMeshAssembler::pigment(actor.dna).0);
                    polished.base_color = skin_color;
                    if let Some(ref ca) = assets {
                        polished.base_color_texture = Some(ca.skin_tex.diffuse.clone());
                        polished.normal_map_texture = Some(ca.skin_tex.normal.clone());
                        polished.metallic_roughness_texture = Some(ca.skin_tex.arm.clone());
                        polished.occlusion_texture = Some(ca.skin_tex.arm.clone());
                    }
                    polished.perceptual_roughness = 0.96;
                    polished.metallic = 0.0;
                    polished.reflectance = 0.38;
                    polished.diffuse_transmission = 0.20;
                    polished.thickness = 0.018;
                    polished.clearcoat = 0.05;
                    polished.clearcoat_perceptual_roughness = 0.38;
                } else {
                    polished.perceptual_roughness = (0.52 + pcg_micro * 0.5).clamp(0.46, 0.58);
                    polished.reflectance = 0.38;
                    polished.diffuse_transmission = 0.20;
                    polished.thickness = 0.018;
                    polished.clearcoat = 0.06;
                    polished.clearcoat_perceptual_roughness = 0.38;
                }
            }
            V35MaterialSlot::Eye => {
                if mesh_name.contains("CC0Human") {
                    polished.base_color = Color::WHITE;
                    if let Some(ref ca) = assets {
                        polished.base_color_texture = Some(ca.eye_tex.diffuse.clone());
                        polished.normal_map_texture = Some(ca.eye_tex.normal.clone());
                        polished.metallic_roughness_texture = Some(ca.eye_tex.arm.clone());
                        polished.occlusion_texture = Some(ca.eye_tex.arm.clone());
                    }
                }
                polished.perceptual_roughness = 0.05;
                polished.reflectance = 0.62;
                polished.clearcoat = 0.98;
                polished.clearcoat_perceptual_roughness = 0.025;
            }
            V35MaterialSlot::HairCards => {
                polished.base_color = lift_hair_albedo_floor(polished.base_color);
                polished.alpha_mode = AlphaMode::Mask(HAIR_ALPHA_MASK_CUTOFF);
                polished.double_sided = true;
                polished.cull_mode = None;
                if let Some(ref ca) = assets {
                    polished.base_color_texture = Some(ca.hair_tex.diffuse.clone());
                    polished.normal_map_texture = Some(ca.hair_tex.normal.clone());
                    polished.metallic_roughness_texture = Some(ca.hair_tex.arm.clone());
                    polished.occlusion_texture = Some(ca.hair_tex.arm.clone());
                    polished.anisotropy_texture = ca.hair_anisotropy_tex.clone();
                }
                polished.perceptual_roughness = (0.90 + pcg_micro * 0.5).clamp(0.84, 0.96);
                polished.reflectance = 0.42;
                polished.specular_tint = hair_anisotropic_specular_tint(polished.base_color);
                polished.anisotropy_strength = 0.72;
                polished.anisotropy_rotation = 0.0;
                polished.clearcoat = 0.14;
                polished.clearcoat_perceptual_roughness = 0.36;
            }
            V35MaterialSlot::ScalpCap => {
                polished.perceptual_roughness = 0.88;
                polished.reflectance = 0.18;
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
                polished.reflectance = (0.48 - sobel.roughness_delta * 0.4).clamp(0.34, 0.56);
                polished.clearcoat = coat.clamp(0.20, 0.28);
                polished.clearcoat_perceptual_roughness = 0.28;
                polished.metallic = 0.03;
            }
            V35MaterialSlot::Garment => {
                let base_lin = polished.base_color.to_linear();
                polished.base_color = Color::linear_rgba(
                    (base_lin.red * actor.wardrobe_tint[0]).max(GARMENT_DARK_ALBEDO_LINEAR_FLOOR),
                    (base_lin.green * actor.wardrobe_tint[1]).max(GARMENT_DARK_ALBEDO_LINEAR_FLOOR),
                    (base_lin.blue * actor.wardrobe_tint[2]).max(0.052),
                    base_lin.alpha,
                );
                if let Some(ref ca) = assets {
                    let weave =
                        FabricWeaveKind::ALL[(actor_seed as usize) % FabricWeaveKind::ALL.len()];
                    let tex = ca.fabric_tex_for_weave(weave);
                    polished.base_color_texture = Some(tex.diffuse.clone());
                    polished.normal_map_texture = Some(tex.normal.clone());
                    polished.metallic_roughness_texture = Some(tex.arm.clone());
                    polished.occlusion_texture = Some(tex.arm.clone());
                }
                polished.perceptual_roughness = (0.94 + pcg_micro * 0.5).clamp(0.86, 0.99);
                polished.reflectance = 0.20;
                polished.clearcoat = 0.0;
                polished.anisotropy_strength = 0.0;
                polished.metallic = 0.0;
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
        commands
            .entity(entity)
            .remove::<PendingActorMaterialPolish>()
            .insert(CastMaterialPolished);
    }
}

fn drive_sim_cast_animations(
    mut commands: Commands,
    assets: Option<Res<CharacterCastAssets>>,
    parents: Query<&ChildOf>,
    mut actors: Query<(&mut SimCastActor, Has<Cc0Lod2Rig>)>,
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
        let Ok((mut actor, is_lod2)) = actors.get_mut(actor_ent) else {
            continue;
        };

        let graph = if actor.is_lod0 {
            &assets.lod0_graph
        } else if is_lod2 {
            &assets.lod2_graph
        } else {
            &assets.lod1_graph
        };
        // Stop glTF clip playback on canonical procedural CC0 rigs so Bevy's `AnimationSystems`
        // never overwrites `drive_cc0_skeletal_biomech` or `explorer_figure` bones with frozen
        // `t = 0` A-pose keyframes.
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
    }
}

/// Canonical eye position estimate for CC0 v3 rigs (`1.718 m` base stature -> `1.592 m` eye line).
pub(crate) fn acting_eye_position(actor: &SimCastActor, root: &GlobalTransform) -> Vec3 {
    let seated = matches!(
        actor.desired_posture,
        ActorPosture::SitTable | ActorPosture::SitReading
    );
    if seated {
        return root.translation()
            + Vec3::Y * crate::camera_lens::eye_height(actor.height_scale, true);
    }
    root.transform_point(Vec3::new(0.0, 1.592, 0.088))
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
        Option<&ActorSimLink>,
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
            || actors.iter().any(|(_, actor, _, _, _, visible, _, _, _)| {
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
    for (_, actor, gtf, resident, _, visible, _, player, is_crowd) in &actors {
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
    for (actor_ent, mut actor, gtf, resident, sim_link, visible, procedural, is_player, _) in
        &mut actors
    {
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
        let source = expedition.as_deref().and_then(|e| {
            let world = &e.world;
            let id = if is_player {
                world.active_protagonist_id()
            } else if let Some(link) = sim_link {
                link.0
            } else {
                world.agent_store().slot_for_stable_id(resident?.0)?
            };
            let warm = world.agent_store().get_warm(id)?;
            Some((world, id, warm))
        });
        let has_sim_source = source.is_some();
        let traits = if resident.is_some() || has_sim_source {
            Traits::from_stable_id(me)
        } else {
            Traits {
                sociability: ((actor.dna.gait_personality[3] as i32) * 80 / 127) as i8,
                curiosity: ((actor.dna.gait_personality[2] as i32) * 80 / 127) as i8,
                ..Default::default()
            }
        };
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
            social: if has_sim_source {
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

        if !at_counter {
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
        let meal = source.and_then(|(world, id, _)| crate::assembly_view::eating_for(world, id));
        if let Some(bite) = meal {
            dir.facs_24[12] += (bite.jaw - dir.facs_24[12]) * bite.reach;
        }
        let resting = source
            .and_then(|(world, id, _)| crate::assembly_view::sleep_phase(world, id))
            .map_or(0., |phase| ((phase - 0.55) / 0.35).clamp(0., 1.));
        dir.facs_24[0] = dir.facs_24[0].max(resting);
        dir.facs_24[1] = dir.facs_24[1].max(resting);
        let wrinkle_4 =
            evaluate_facs_micro_wrinkle_zones_4(&dir.facs_24, f32::from(actor.dna.age_years));
        if let Some(ref mut g) = groups {
            g.micro_wrinkles_by_actor.insert(actor_ent, wrinkle_4);
        }
        if procedural {
            facs_by_actor.insert(actor_ent, dir.facs_24);
            // Drive live VOR cervical gaze (`compute_vor_gaze_v13`) toward the selected nearby
            // social partner whenever not already locked by an active `GroupSocialCircle`.
            let in_group = groups
                .as_deref()
                .is_some_and(|g| g.member_pose_by_id.contains_key(&me));
            if !in_group
                && let Some(partner) = dir.gaze_target_id
                && let Ok(index) = actor_positions.binary_search_by_key(&partner, |p| p.0)
            {
                let delta_w = actor_positions[index].1 - my_pos;
                if delta_w.x.hypot(delta_w.z) > 0.15 {
                    let target_bearing = delta_w.x.atan2(delta_w.z);
                    let vor = compute_vor_gaze_v13(
                        actor.smoothed_yaw_rad,
                        actor.yaw_vel_rad_s,
                        target_bearing,
                        t + actor.phase_offset_s,
                    );
                    actor.vor_head_yaw_rad = vor.head_yaw_local_rad;
                }
            }
        }
        // Populate two-stage VOR head + eyeball gaze (`character_gaze::Attention`) for ALL LOD0
        // actors (including canonical `Cc0ProceduralRig` living residents, shop staff, and showcases).
        let angles = dir.gaze_target_id.and_then(|partner| {
            let index = actor_positions
                .binary_search_by_key(&partner, |p| p.0)
                .ok()?;
            crate::character_gaze::sight_angles(to_local * (actor_positions[index].1 - my_pos))
        });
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
        let mut focus = crate::character_gaze::attention(angles, reading, actor.vor_head_yaw_rad);
        if let Some(bite) = meal {
            focus = focus.follow_contact(Vec2::new(-0.04, -0.15 + 0.06 * bite.lift), bite.reach);
        }
        bridge
            .attention
            .insert(actor_ent, focus.follow_contact(Vec2::ZERO, resting));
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

#[derive(Clone, Copy, Debug)]
pub(crate) struct PrecomputedActorBiomech {
    pub ph: f32,
    pub posture: ActorPosture,
    pub gesture_kind: SkuGestureKind,
    pub driving: bool,
    pub reading: bool,
    pub breath_024: f32,
    pub vor_head_yaw_rad: f32,
    pub eye_pitch_facs: f32,
    pub eye_glance_yaw: f32,
    pub eye_glance_pitch: f32,
    pub jaw_rad: f32,
    pub hips_offset: Vec3,
    pub hips_yaw: f32,
    pub hips_pitch: f32,
    pub hips_roll: f32,
    pub spine_pitch: f32,
    pub spine_roll: f32,
    pub spine1_pitch: f32,
    pub spine1_yaw: f32,
    pub chest_pitch: f32,
    pub chest_yaw: f32,
    pub head_yaw_extra: f32,
    pub head_pitch_extra: f32,
    pub head_roll_extra: f32,
    // Leg 3-rocker IK outputs (`solve_leg_3rocker_v12` + `evaluate_sole_ground_guard_v47`)
    pub hip_pitch_l: f32,
    pub hip_pitch_r: f32,
    pub hip_splay_l: f32,
    pub hip_splay_r: f32,
    pub knee_flex_l: f32,
    pub knee_flex_r: f32,
    /// Desired WORLD-SPACE ankle dorsiflexion (`+` toes UP, `0` flat, `-` heel lift); shin tilt
    /// is subtracted via `compute_foot_char_pitch_delta` in `drive_cc0_skeletal_biomech` (M5)!
    pub ankle_pitch_l: f32,
    pub ankle_pitch_r: f32,
    pub foot_bank_rad: f32,
    pub mtp_toe_l: f32,
    pub mtp_toe_r: f32,
    // Arm Codman 2:1 + 3-capsule anti-clip outputs (`solve_unified_cc0_arm` / steering IK)
    pub clavicle_lift_l: f32,
    pub clavicle_lift_r: f32,
    pub clavicle_protract_l: f32,
    pub clavicle_protract_r: f32,
    pub arm_adduct_l: f32,
    pub arm_adduct_r: f32,
    pub arm_pitch_l: f32,
    pub arm_pitch_r: f32,
    pub arm_yaw_l: f32,
    pub arm_yaw_r: f32,
    pub elbow_flex_l: f32,
    pub elbow_flex_r: f32,
    /// Optional direct singularity-free CC0 arm local deltas from `solve_unified_cc0_arm` / steering IK.
    pub arm_ik_deltas_l: Option<(Quat, Quat)>,
    pub arm_ik_deltas_r: Option<(Quat, Quat)>,
    pub wrist_flex_l: f32,
    pub wrist_flex_r: f32,
    pub wrist_roll_l: f32,
    pub wrist_roll_r: f32,
    pub finger_curl_l: f32,
    pub finger_curl_r: f32,
    pub finger_splay_l: f32,
    pub finger_splay_r: f32,
}

/// Pure, unit-testable Wave 7 CC0 skeletal biomechanics solver coupling:
/// - M1–M6 unified `evaluate_unified_locomotion` (true stance/swing, dt-invariant phase, exact
///   `2*amp = stride_len/2` stride lock, smooth `-cos(2*tau)` pelvis vault, contrapposto idle)
/// - `biomech_v12::solve_leg_3rocker_v12` + wired `evaluate_sole_ground_guard_v47` (`+2.0 mm` flush)
/// - `solve_seated_floor_contact_leg_ik` (`0 mm` seated toe floor clip!)
/// - `solve_unified_cc0_arm` (`solve_arm_3capsule_v12` cleared `(u,f)` -> singularity-free CC0 IK)
/// - `solve_npc_driver_steering_cc0_arms` (real steering-wheel IK for NPC drivers!)
/// - `evaluate_sku_gesture_overlay` (per-SKU upper-body gestures!)
#[allow(dead_code)]
pub(crate) fn evaluate_cc0_biomech_pose(
    actor: &SimCastActor,
    t: f32,
    handoff_reach_w: f32,
    foot_dy_l: f32,
    foot_dy_r: f32,
    cross_slope_rad: f32,
) -> PrecomputedActorBiomech {
    evaluate_cc0_biomech_pose_with_state(
        actor,
        None,
        None,
        t,
        handoff_reach_w,
        foot_dy_l,
        foot_dy_r,
        [0.0, 0.0],
        cross_slope_rad,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn evaluate_cc0_biomech_pose_with_state(
    actor: &SimCastActor,
    loco_opt: Option<&ActorLocomotionState>,
    gesture_opt: Option<&SkuGestureOverlay>,
    t: f32,
    handoff_reach_w: f32,
    foot_dy_l: f32,
    foot_dy_r: f32,
    foot_pitch: [f32; 2],
    cross_slope_rad: f32,
) -> PrecomputedActorBiomech {
    let ph = t + actor.phase_offset_s;
    let posture = actor.desired_posture;
    let fw = actor.dna.footwear_spec();
    let walking = posture.is_locomotion() && actor.move_speed_mps > 0.06;
    let climbing = posture == ActorPosture::ClimbStairs;
    let driving = actor.pose_hint == Cc0PoseHint::DriveVehicle;
    let pushing_cart = actor.pose_hint == Cc0PoseHint::PushCart;
    let restock_shelf = actor.pose_hint == Cc0PoseHint::RestockShelf;
    let dispatch_freight = actor.pose_hint == Cc0PoseHint::DispatchFreight;
    let restock_phase = if restock_shelf {
        (ph * 1.45).sin() * 0.5 + 0.5
    } else {
        0.0
    };
    let seated = driving
        || matches!(
            posture,
            ActorPosture::SitTable | ActorPosture::SitReading | ActorPosture::UseToilet
        );
    let supine = matches!(posture, ActorPosture::SupineBed);
    let reading = matches!(posture, ActorPosture::SitReading);
    let has_prop = actor.desired_held_prop != ActorHeldProp::None
        || gesture_opt.is_some_and(|g| g.active && g.prop.is_some());
    let slouch = (f32::from(actor.dna.age_years.saturating_sub(55)) / 40.0) * 0.06;

    // Build/borrow dt-invariant `ActorLocomotionState` (M1, M2, M3, M4, M6).
    let mut fallback_loco;
    let loco_ref: &ActorLocomotionState = if let Some(l) = loco_opt {
        l
    } else {
        fallback_loco = ActorLocomotionState::new(actor.dna.seed, actor.height_scale);
        let speed = if walking {
            actor.move_speed_mps.max(0.45)
        } else {
            0.0
        };
        let stride_len = ActorLocomotionState::stride_length_for_speed(
            speed,
            actor.height_scale,
            fw.stride_multiplier(),
            climbing,
        );
        fallback_loco.speed_mps = speed;
        fallback_loco.stride_len_m = stride_len;
        fallback_loco.gait_blend = if walking { 1.0 } else { 0.0 };
        fallback_loco.sprint_01 = if posture == ActorPosture::StrutBrisk {
            0.75
        } else {
            ((speed - 1.85) / 1.55).clamp(0.0, 1.0)
        };
        fallback_loco.climbing_stairs = climbing;
        fallback_loco.yaw_vel_rps = actor.yaw_vel_rad_s;
        fallback_loco.stride_phase = if walking {
            (ph * speed.min(3.30) / stride_len.max(0.50)).rem_euclid(1.0)
        } else {
            0.0
        };
        fallback_loco.set_foot_ground([foot_dy_l, foot_dy_r], foot_pitch);
        &fallback_loco
    };

    // M4: Wire `evaluate_sole_ground_guard_v47` (`+2.00 mm` flush sole clearance, zero hover!).
    let sole_guard = evaluate_sole_ground_guard_v47(fw, 1.0);
    let ankle_z = sole_guard.guarded_ankle_z_m;
    let sole_probes = standard_sole_probes(ankle_z);

    let loco_pose =
        evaluate_unified_locomotion(loco_ref, ph, 1.0, ankle_z, walking && !seated && !supine);
    let breath_024 = (std::f32::consts::TAU * 0.24 * ph).sin();

    // 1. Solve M1/M3/M4 stride-locked 3-rocker leg IK (`solve_leg_3rocker_v12`) with dual-foot
    //    longitudinal + lateral terrain/stair elevation deltas!
    let dy_l = foot_dy_l.clamp(-0.24, 0.28);
    let dy_r = foot_dy_r.clamp(-0.24, 0.28);
    let terrain_hip_drop = if seated || supine {
        0.0
    } else {
        dy_l.min(dy_r).min(0.0)
    };

    let fwd_l = loco_pose.foot_fwd[0];
    let fwd_r = loco_pose.foot_fwd[1];
    let lift_l = loco_pose.foot_lift[0] + loco_pose.rocker3_ankle_lift[0];
    let lift_r = loco_pose.foot_lift[1] + loco_pose.rocker3_ankle_lift[1];
    let stance_l = loco_pose.stance_weight[0];
    let stance_r = loco_pose.stance_weight[1];

    // M4 + M6: Reference exact standing rest span + smooth `-cos(2*tau)` vault (drops hip at
    // double-support so legs never compress/hover, extends naturally when idle with 0° crouch!).
    let hip_z = (0.8983 + terrain_hip_drop + loco_pose.pelvis_vault_y + (ankle_z - 0.0713))
        .clamp(0.62, 0.96);
    let hip_l_w = BiomechVec3::new(0.105, 0.0, hip_z);
    let hip_r_w = BiomechVec3::new(-0.105, 0.0, hip_z);
    let leg_l = solve_leg_3rocker_v12(&LegIkInputV12 {
        hip_world: hip_l_w,
        thigh_len: 0.4112,
        shin_len: 0.4179,
        target_ankle: BiomechVec3::new(0.105, -fwd_l, ankle_z + dy_l + lift_l),
        pelvis_fwd: BiomechVec3::new(0.0, -1.0, 0.0),
        pelvis_left: BiomechVec3::X,
        is_left: true,
        is_walk: walking,
        stance_weight: stance_l,
        ankle_to_sole: ankle_z,
        sole_probes_local: sole_probes,
        footwear: fw,
    });
    let leg_r = solve_leg_3rocker_v12(&LegIkInputV12 {
        hip_world: hip_r_w,
        thigh_len: 0.4112,
        shin_len: 0.4179,
        target_ankle: BiomechVec3::new(-0.105, -fwd_r, ankle_z + dy_r + lift_r),
        pelvis_fwd: BiomechVec3::new(0.0, -1.0, 0.0),
        pelvis_left: BiomechVec3::X,
        is_left: false,
        is_walk: walking,
        stance_weight: stance_r,
        ankle_to_sole: ankle_z,
        sole_probes_local: sole_probes,
        footwear: fw,
    });

    // M5 seated floor-contact IK: `Hips.y = seat_surface_y + 0.095 * h_scale` (glutes ON cushion!)
    // and ankle planted flush at `floor_y + ankle_z` (`0 mm` toe floor clip!).
    let seat_drop = if posture == ActorPosture::UseToilet {
        actor.seat_affordance.as_ref().map_or(-0.42, |s| {
            (s.seat_surface_y + 0.080 - 0.9067).clamp(-0.48, -0.40)
        })
    } else if seated {
        actor.seat_affordance.as_ref().map_or(-0.35, |s| {
            (s.seat_surface_y + 0.095 - 0.9067).clamp(-0.46, -0.26)
        })
    } else {
        0.0
    };
    let seated_hips_y = (0.9067 + seat_drop).max(0.42);
    let (seated_hip_p, seated_knee_f, seated_ankle_w) = solve_seated_floor_contact_leg_ik(
        seated_hips_y,
        0.0,
        ankle_z,
        0.4112,
        0.4179,
        if posture == ActorPosture::UseToilet {
            0.29
        } else {
            0.34
        },
    );

    let thigh_pitch_from_ik = |hip_w: BiomechVec3, knee_w: BiomechVec3| -> f32 {
        let v = knee_w - hip_w;
        // pelvis_fwd is -Y in biomech_v12 Z-up space; downward is -Z.
        (-v.y).atan2((-v.z).max(0.04)).clamp(-0.68, 1.48)
    };
    let (hip_pitch_l, hip_pitch_r, knee_flex_l, knee_flex_r, hip_splay_l, hip_splay_r) =
        if posture == ActorPosture::UseToilet {
            (
                seated_hip_p.max(1.24),
                seated_hip_p.max(1.24),
                seated_knee_f.max(1.28),
                seated_knee_f.max(1.28),
                0.10, // M5 outward-positive symmetric thigh splay!
                0.10,
            )
        } else if seated {
            (
                seated_hip_p,
                seated_hip_p,
                seated_knee_f,
                seated_knee_f,
                project_seated_thigh_splay_rad(actor, -1.0),
                project_seated_thigh_splay_rad(actor, 1.0),
            )
        } else if supine {
            (0.14, 0.22, 0.24, 0.36, 0.05, 0.05)
        } else if posture == ActorPosture::RepairUtility {
            (0.58, 0.58, 1.04, 1.04, 0.06, 0.06)
        } else if posture == ActorPosture::CleanSweep {
            (0.16, 0.12, 0.24, 0.20, 0.05, 0.05)
        } else if restock_shelf && posture == ActorPosture::WorkTending {
            let crouch = 1.0 - restock_phase;
            (
                0.08 + crouch * 0.34,
                0.08 + crouch * 0.34,
                0.14 + crouch * 0.58,
                0.14 + crouch * 0.58,
                0.04,
                0.04,
            )
        } else if posture == ActorPosture::OperateMachine {
            (0.12, 0.12, 0.22, 0.22, 0.04, 0.04)
        } else if climbing && walking {
            let base_hl = thigh_pitch_from_ik(hip_l_w, leg_l.knee_world);
            let base_hr = thigh_pitch_from_ik(hip_r_w, leg_r.knee_world);
            let climb_l = (loco_pose.foot_lift[0] / 0.19).clamp(0.0, 1.0) * 0.42;
            let climb_r = (loco_pose.foot_lift[1] / 0.19).clamp(0.0, 1.0) * 0.42;
            (
                (base_hl + climb_l).clamp(-0.45, 0.96),
                (base_hr + climb_r).clamp(-0.45, 0.96),
                (leg_l.knee_flex_deg.to_radians() + climb_l * 1.15).clamp(0.06, 1.28),
                (leg_r.knee_flex_deg.to_radians() + climb_r * 1.15).clamp(0.06, 1.28),
                0.0,
                0.0,
            )
        } else if walking {
            (
                thigh_pitch_from_ik(hip_l_w, leg_l.knee_world),
                thigh_pitch_from_ik(hip_r_w, leg_r.knee_world),
                leg_l.knee_flex_deg.to_radians().clamp(0.04, 1.18),
                leg_r.knee_flex_deg.to_radians().clamp(0.04, 1.18),
                0.0,
                0.0,
            )
        } else {
            // M4 contrapposto idle: narrow stance (`idle_thigh_splay < 0`) + natural unloaded knee
            // softness (`~2.5°` loaded, `~10°` unloaded — ZERO `24–27°` crouch!).
            let kl = leg_l
                .knee_flex_deg
                .to_radians()
                .min(0.14)
                .max(loco_pose.idle_knee_break[0]);
            let kr = leg_r
                .knee_flex_deg
                .to_radians()
                .min(0.14)
                .max(loco_pose.idle_knee_break[1]);
            (
                (kl * 0.48).clamp(0.0, 0.20),
                (kr * 0.48).clamp(0.0, 0.20),
                kl,
                kr,
                loco_pose.idle_thigh_splay[0],
                loco_pose.idle_thigh_splay[1],
            )
        };

    // M5: Store world-space ankle dorsiflexion (exact shin tilt subtracted in `drive_cc0_skeletal_biomech`!).
    let ankle_pitch_l = if seated {
        seated_ankle_w
    } else if supine {
        -0.18
    } else if walking {
        loco_pose.world_ankle_dorsi[0].clamp(-0.42, 0.34)
    } else {
        foot_pitch[0].clamp(-0.28, 0.28)
    };
    let ankle_pitch_r = if seated {
        seated_ankle_w
    } else if supine {
        -0.18
    } else if walking {
        loco_pose.world_ankle_dorsi[1].clamp(-0.42, 0.34)
    } else {
        foot_pitch[1].clamp(-0.28, 0.28)
    };
    let mtp_toe_l = if seated || supine {
        0.02
    } else if walking {
        loco_pose.mtp_toe_dorsi[0].clamp(0.0, 0.52)
    } else {
        0.0
    };
    let mtp_toe_r = if seated || supine {
        0.02
    } else if walking {
        loco_pose.mtp_toe_dorsi[1].clamp(0.0, 0.52)
    } else {
        0.0
    };
    let foot_bank_rad = compute_foot_bank_rad(
        cross_slope_rad,
        actor.yaw_vel_rad_s * actor.move_speed_mps,
        fw,
    );

    // 2. Pelvis, lumbar Spine, thoracic Spine1, Chest & expressive Head offsets across all postures.
    //    M4/M6: smooth `-cos(2*tau)` vault, correct-sign counter-twist, accel lean & cornering bank
    //    strictly on pelvis/spine (NEVER root Transform!).
    let hips_pitch = if supine {
        -std::f32::consts::FRAC_PI_2
    } else {
        0.0
    };
    let hips_roll = if seated || supine {
        0.0
    } else {
        loco_pose.pelvis_roll
    };
    let (
        hips_offset,
        hips_yaw,
        spine_pitch,
        spine_roll,
        spine1_pitch,
        spine1_yaw,
        chest_pitch,
        chest_yaw,
        mut head_yaw_extra,
        mut head_pitch_extra,
        head_roll_extra,
    ) = match posture {
        ActorPosture::UseToilet => (
            Vec3::new(0.0, seat_drop.min(-0.42), 0.02),
            0.0,
            0.12,
            0.0,
            0.06,
            0.0,
            breath_024 * 0.022 + slouch,
            0.0,
            0.0,
            0.18,
            0.0,
        ),
        ActorPosture::TakeShower => {
            let sway = (ph * 1.4).sin();
            (
                Vec3::new(sway * 0.012, terrain_hip_drop, 0.0),
                sway * 0.08,
                -0.04,
                sway * 0.025,
                -0.03,
                sway * 0.05,
                breath_024 * 0.028 + slouch,
                sway * 0.04,
                sway * 0.08,
                -0.14 + (ph * 2.4).sin() * 0.07,
                sway * 0.04,
            )
        }
        ActorPosture::WashHands => {
            let scrub = (ph * 3.6).sin();
            (
                Vec3::new(0.0, terrain_hip_drop, 0.0),
                scrub * 0.02,
                0.10,
                0.0,
                0.08,
                scrub * 0.03,
                breath_024 * 0.022 + slouch + 0.04,
                0.0,
                scrub * 0.05,
                0.24,
                0.0,
            )
        }
        ActorPosture::SupineBed => {
            let sleep_breath = (ph * 1.25).sin();
            (
                Vec3::new(0.0, -0.52 + sleep_breath * 0.006, 0.16),
                0.0,
                0.02,
                0.0,
                0.02,
                0.0,
                sleep_breath * 0.034,
                0.0,
                0.20,
                0.06 + sleep_breath * 0.02,
                0.04,
            )
        }
        ActorPosture::OperateMachine => {
            let work = (ph * 2.4).sin();
            (
                Vec3::new(work * 0.014, terrain_hip_drop - 0.02, 0.0),
                work * 0.04,
                0.08,
                -work * 0.02,
                0.06,
                work * 0.05,
                breath_024 * 0.026 + slouch + 0.03,
                work * 0.05,
                work * 0.08,
                0.16,
                0.0,
            )
        }
        ActorPosture::ShopBrowse => {
            let scan = (ph * 0.75).sin();
            (
                Vec3::new(scan * 0.012, terrain_hip_drop, 0.0),
                scan * 0.035,
                0.02,
                -scan * 0.016,
                0.015,
                scan * 0.09,
                breath_024 * 0.024 + slouch,
                scan * 0.07,
                scan * 0.28,
                (ph * 0.52).cos() * 0.14,
                scan * 0.03,
            )
        }
        ActorPosture::EntertainCheer => {
            let groove = (ph * 4.6).sin();
            (
                Vec3::new(groove * 0.014, terrain_hip_drop + groove.abs() * 0.028, 0.0),
                groove * 0.07,
                -0.02,
                (ph * 2.3).sin() * 0.05,
                -0.02,
                groove * 0.06,
                breath_024 * 0.030 + slouch,
                groove * 0.05,
                (ph * 2.3).sin() * 0.12,
                -0.06 + (ph * 9.2).sin() * 0.04,
                (ph * 2.3).cos() * 0.08,
            )
        }
        ActorPosture::SitTable | ActorPosture::SitReading => (
            Vec3::new(0.0, seat_drop, 0.02),
            0.0,
            0.04,
            0.0,
            0.03 + if reading { 0.06 } else { 0.0 },
            0.0,
            breath_024 * 0.024 + slouch,
            0.0,
            0.0,
            if reading { 0.24 } else { 0.03 },
            0.0,
        ),
        ActorPosture::ClimbStairs => (
            Vec3::new(
                loco_pose.pelvis_sway_x,
                terrain_hip_drop + loco_pose.pelvis_vault_y * 1.35,
                0.0,
            ),
            loco_pose.pelvis_yaw * 1.15,
            0.075 + loco_pose.pelvis_pitch_lean * 0.4,
            loco_pose.spine_roll,
            0.065,
            loco_pose.thorax_yaw * 0.45,
            breath_024 * 0.028 + slouch + 0.03,
            loco_pose.thorax_yaw * 0.55,
            0.0,
            0.06,
            0.0,
        ),
        ActorPosture::StrutBrisk => (
            Vec3::new(
                loco_pose.pelvis_sway_x,
                terrain_hip_drop + loco_pose.pelvis_vault_y * 1.25,
                0.0,
            ),
            loco_pose.pelvis_yaw * 1.20,
            0.035 + loco_pose.pelvis_pitch_lean * 0.5,
            loco_pose.spine_roll,
            0.030 + loco_pose.pelvis_pitch_lean * 0.3,
            loco_pose.thorax_yaw * 0.45,
            breath_024 * 0.026 + slouch,
            loco_pose.thorax_yaw * 0.55,
            0.0,
            -0.02,
            0.0,
        ),
        ActorPosture::CarryBag => (
            Vec3::new(
                loco_pose.pelvis_sway_x,
                terrain_hip_drop + loco_pose.pelvis_vault_y,
                0.0,
            ),
            loco_pose.pelvis_yaw * 0.85,
            0.02 + loco_pose.pelvis_pitch_lean * 0.4,
            -0.035 + loco_pose.spine_roll * 0.5, // Leftward counter-lean balancing right-hand bag
            0.015,
            loco_pose.thorax_yaw * 0.40,
            breath_024 * 0.024 + slouch,
            loco_pose.thorax_yaw * 0.45,
            0.0,
            0.0,
            0.02,
        ),
        ActorPosture::WalkNatural => (
            Vec3::new(
                loco_pose.pelvis_sway_x,
                terrain_hip_drop + loco_pose.pelvis_vault_y,
                0.0,
            ),
            loco_pose.pelvis_yaw,
            loco_pose.pelvis_pitch_lean * 0.55,
            loco_pose.spine_roll,
            loco_pose.pelvis_pitch_lean * 0.45,
            loco_pose.thorax_yaw * 0.45,
            breath_024 * 0.026 + slouch,
            loco_pose.thorax_yaw * 0.55,
            0.0,
            0.0,
            0.0,
        ),
        ActorPosture::ConverseNatural => {
            let talk_phrase = (ph * 1.45).sin();
            let sway = (ph * 0.65).sin();
            (
                Vec3::new(
                    loco_pose.pelvis_sway_x * 0.6 + sway * 0.010,
                    terrain_hip_drop,
                    0.0,
                ),
                sway * 0.03,
                0.015,
                loco_pose.spine_roll * 0.6 - sway * 0.018,
                0.02 + talk_phrase * 0.018,
                talk_phrase * 0.045,
                breath_024 * 0.028 + slouch,
                talk_phrase * 0.04,
                (ph * 0.92).sin() * 0.075,
                (ph * 1.85).sin() * 0.055,
                (ph * 0.72).cos() * 0.048,
            )
        }
        ActorPosture::CleanSweep => {
            let sweep = (ph * 3.4).sin();
            (
                Vec3::new(sweep * 0.022, terrain_hip_drop - 0.02, 0.0),
                sweep * 0.10,
                0.10,
                -sweep * 0.03,
                0.06,
                sweep * 0.24,
                breath_024 * 0.024 + slouch + 0.03,
                sweep * 0.16,
                sweep * 0.12,
                0.24,
                -sweep * 0.03,
            )
        }
        ActorPosture::TreatPatient => {
            let check = (ph * 1.9).sin();
            (
                Vec3::new(check * 0.008, terrain_hip_drop, 0.0),
                check * 0.02,
                0.055,
                0.0,
                0.045,
                check * 0.03,
                breath_024 * 0.022 + slouch + 0.02,
                check * 0.03,
                (ph * 1.1).sin() * 0.08,
                0.22 + check * 0.03,
                0.02,
            )
        }
        ActorPosture::CookStove => {
            let stir_x = (ph * 4.8).cos();
            let stir_z = (ph * 4.8).sin();
            (
                Vec3::new(stir_x * 0.010, terrain_hip_drop, 0.0),
                stir_x * 0.025,
                0.095,
                -stir_x * 0.015,
                0.070,
                stir_x * 0.05,
                breath_024 * 0.022 + slouch + 0.03,
                stir_z * 0.03,
                stir_x * 0.06,
                0.24,
                0.0,
            )
        }
        ActorPosture::RepairUtility => {
            let ratchet = (ph * 6.5).sin();
            (
                Vec3::new(ratchet * 0.006, terrain_hip_drop - 0.22, 0.02),
                ratchet * 0.02,
                0.14,
                0.0,
                0.09,
                ratchet * 0.03,
                breath_024 * 0.024 + slouch + 0.04,
                ratchet * 0.03,
                ratchet * 0.04,
                0.18,
                0.0,
            )
        }
        ActorPosture::WorkTending => {
            if restock_shelf {
                let crouch = 1.0 - restock_phase;
                (
                    Vec3::new(0.0, terrain_hip_drop - 0.14 * crouch, 0.0),
                    0.0,
                    0.12 * crouch - 0.03 * restock_phase,
                    0.0,
                    0.08 * crouch - 0.02 * restock_phase,
                    0.0,
                    breath_024 * 0.024 + slouch,
                    0.0,
                    0.0,
                    0.20 * crouch - 0.14 * restock_phase,
                    0.0,
                )
            } else {
                let work_sw = (ph * 1.75).sin();
                (
                    Vec3::new(work_sw * 0.010, terrain_hip_drop, 0.0),
                    work_sw * 0.025,
                    0.065,
                    0.0,
                    0.055,
                    work_sw * 0.04,
                    breath_024 * 0.024 + slouch + 0.03,
                    work_sw * 0.04,
                    work_sw * 0.06,
                    0.19,
                    0.0,
                )
            }
        }
        ActorPosture::LookAround => {
            let scan = (ph * 0.58).sin();
            let glance_up = (ph * 0.37 + 1.1).sin().max(0.0) * 0.14;
            (
                Vec3::new(scan * 0.012, terrain_hip_drop, 0.0),
                scan * 0.04,
                0.0,
                -scan * 0.018,
                0.0,
                scan * 0.14,
                breath_024 * 0.026 + slouch,
                scan * 0.10,
                scan * 0.34,
                -glance_up,
                scan * 0.045,
            )
        }
        ActorPosture::WarmWave => {
            let greet = (ph * 1.1).sin();
            (
                Vec3::new(-0.012, terrain_hip_drop, 0.0),
                -0.04,
                -0.02,
                -0.025,
                -0.015,
                -0.05,
                breath_024 * 0.028 + slouch,
                -0.04,
                0.05,
                -0.05,
                0.065 + greet * 0.025,
            )
        }
        ActorPosture::RestStretch => {
            let stretch = ((ph * 0.42).sin() * 0.5 + 0.5).powi(2);
            (
                Vec3::new(0.0, terrain_hip_drop + stretch * 0.012, 0.0),
                0.0,
                -0.055 * stretch,
                0.0,
                -0.085 * stretch,
                0.0,
                breath_024 * 0.032 + slouch - 0.06 * stretch,
                0.0,
                0.0,
                -0.12 * stretch,
                (ph * 0.42).cos() * 0.04 * stretch,
            )
        }
        ActorPosture::IdleRelaxed => (
            // M4 contrapposto idle stance: subtle weight shift over loaded leg + counter-tilted spine!
            Vec3::new(loco_pose.pelvis_sway_x, terrain_hip_drop, 0.0),
            loco_pose.pelvis_yaw,
            0.008,
            loco_pose.spine_roll,
            0.008,
            0.0,
            loco_pose.breath_pitch + slouch,
            0.0,
            loco_pose.head_glance_yaw,
            loco_pose.head_glance_pitch,
            0.0,
        ),
    };

    // 3. Solve `solve_unified_cc0_arm` (`solve_arm_3capsule_v12` cleared `(u,f)` + Codman 2:1
    //    clavicle rhythm + `>= 10°` elbow floor -> singularity-free `solve_cc0_arm_deltas`)!
    let solve_arm_side = |is_left: bool,
                          base_adduct: f32,
                          base_pitch: f32,
                          base_elbow: f32,
                          base_yaw: f32|
     -> (f32, f32, f32, f32, f32, Option<(Quat, Quat)>) {
        let out_s = if is_left { 1.0_f32 } else { -1.0_f32 };
        let elev_lat = (std::f32::consts::FRAC_PI_4 - base_adduct).clamp(-0.35, 1.35);
        let dir_h_cc0 = Vec3::new(
            out_s * elev_lat.sin() * base_pitch.cos().max(0.2),
            -elev_lat.cos() * base_pitch.cos(),
            base_pitch.sin(),
        )
        .normalize_or(Vec3::NEG_Y);
        let fore_pitch = base_pitch + base_elbow;
        let dir_f_cc0 = Vec3::new(
            out_s * (elev_lat * 0.65).sin() - base_yaw * 0.25,
            -fore_pitch.cos() * elev_lat.cos().max(0.15),
            fore_pitch.sin(),
        )
        .normalize_or(dir_h_cc0);
        let (clav_lift, clav_pro, du, df, u_clr, _) = solve_unified_cc0_arm(
            !is_left,
            1.0,
            0.168,
            terrain_hip_drop,
            dir_h_cc0,
            dir_f_cc0,
            leg_l.knee_world,
            leg_r.knee_world,
        );
        let solved_lat = (u_clr.x * out_s)
            .atan2((-u_clr.y).max(0.15))
            .clamp(-0.35, 1.35);
        // Allow relaxed hanging idle arms (`0.685` -> ~5.7° from vertical) without flaring outward!
        let cleared_adduct = (std::f32::consts::FRAC_PI_4 - solved_lat)
            .max(base_adduct - 0.06)
            .clamp(-0.95, 0.72);
        let cleared_pitch = base_pitch.clamp(-0.55, 2.05);
        let cleared_elbow = base_elbow.max(0.18);
        // Preserve explicit local arm yaw (e.g., WarmWave / WashHands) via direct local Euler
        // when `|base_yaw| > 0.35`, otherwise apply exact cleared 3-capsule CC0 IK!
        let ik_opt = (base_yaw.abs() <= 0.35 && base_adduct >= 0.0).then_some((du, df));
        (
            clav_lift + loco_pose.clavicle_breath_lift * 0.65,
            clav_pro,
            cleared_adduct,
            cleared_pitch,
            cleared_elbow,
            ik_opt,
        )
    };

    // Baseline desired `(adduct, pitch, elbow, yaw, wrist_flex, wrist_roll, finger_curl, finger_splay)` per side.
    let (
        (
            mut des_add_l,
            mut des_pit_l,
            mut des_elb_l,
            arm_yaw_l,
            wrist_flex_l,
            mut wrist_roll_l,
            mut finger_curl_l,
            finger_splay_l,
        ),
        (
            mut des_add_r,
            mut des_pit_r,
            mut des_elb_r,
            arm_yaw_r,
            wrist_flex_r,
            mut wrist_roll_r,
            mut finger_curl_r,
            finger_splay_r,
        ),
    ) = if driving {
        let steer = (actor.yaw_vel_rad_s * 0.45).clamp(-0.65, 0.65);
        (
            (
                0.44,
                0.88 + steer * 0.12,
                0.62,
                0.14,
                -0.06,
                0.22,
                0.78,
                1.0,
            ),
            (
                0.44,
                0.88 - steer * 0.12,
                0.62,
                -0.14,
                -0.06,
                -0.22,
                0.78,
                1.0,
            ),
        )
    } else if pushing_cart {
        (
            (0.48, 0.68, 0.52, 0.06, -0.10, 0.08, 0.66, 1.0),
            (0.48, 0.68, 0.52, -0.06, -0.10, -0.08, 0.66, 1.0),
        )
    } else if handoff_reach_w > 0.01 {
        (
            (
                loco_pose.idle_arm_adduct[0],
                0.05,
                0.24,
                0.0,
                0.04,
                0.15,
                0.28,
                1.0,
            ),
            (
                0.56 * (1.0 - 0.32 * handoff_reach_w),
                0.86 * handoff_reach_w,
                0.20 + 0.72 * handoff_reach_w,
                0.0,
                -0.12 * handoff_reach_w,
                0.28 * handoff_reach_w,
                0.58,
                1.0,
            ),
        )
    } else {
        match posture {
            ActorPosture::UseToilet => (
                (0.50, 0.42, 0.96, 0.10, 0.04, 0.08, 0.34, 1.0),
                (0.50, 0.42, 0.96, -0.10, 0.04, -0.08, 0.34, 1.0),
            ),
            ActorPosture::TakeShower => {
                let scrub_l = (ph * 4.6 - 1.6).sin();
                let scrub_r = (ph * 4.6 + 1.6).sin();
                (
                    (
                        0.24 - scrub_l * 0.10,
                        1.18 + scrub_l * 0.24,
                        1.42 + scrub_l * 0.16,
                        0.22,
                        -0.08,
                        0.18,
                        0.22,
                        0.85,
                    ),
                    (
                        0.24 - scrub_r * 0.10,
                        1.22 + scrub_r * 0.24,
                        1.44 + scrub_r * 0.16,
                        -0.22,
                        -0.08,
                        -0.18,
                        0.22,
                        0.85,
                    ),
                )
            }
            ActorPosture::WashHands => {
                let lather = (ph * 7.2).sin();
                let rinse = (ph * 7.2).cos();
                (
                    (
                        0.44,
                        0.56 + lather * 0.08,
                        1.18 + rinse * 0.14,
                        0.34,
                        -0.10 + lather * 0.12,
                        0.42 + rinse * 0.20,
                        0.38,
                        0.90,
                    ),
                    (
                        0.44,
                        0.56 - lather * 0.08,
                        1.18 - rinse * 0.14,
                        -0.34,
                        -0.10 - lather * 0.12,
                        -0.42 - rinse * 0.20,
                        0.38,
                        0.90,
                    ),
                )
            }
            ActorPosture::SupineBed => {
                let sb = (ph * 1.25).sin();
                (
                    (0.54, 0.16 + sb * 0.02, 0.68, 0.12, 0.04, 0.10, 0.24, 1.0),
                    (0.54, 0.18 + sb * 0.02, 0.76, -0.12, 0.04, -0.10, 0.24, 1.0),
                )
            }
            ActorPosture::OperateMachine => {
                let pull_r = (ph * 3.1).sin();
                let pull_l = (ph * 3.1 + 1.8).cos();
                (
                    (
                        0.48 - pull_l.abs() * 0.04,
                        0.56 + pull_l * 0.20,
                        0.96 + pull_l * 0.22,
                        0.18,
                        -0.12 + pull_l * 0.12,
                        0.18,
                        0.64,
                        1.0,
                    ),
                    (
                        0.48 - pull_r.abs() * 0.04,
                        0.62 + pull_r * 0.22,
                        1.02 + pull_r * 0.22,
                        -0.18,
                        -0.12 + pull_r * 0.12,
                        -0.18,
                        0.66,
                        1.0,
                    ),
                )
            }
            ActorPosture::ShopBrowse => {
                let reach = (((ph * 0.65).sin() - 0.10).max(0.0) / 0.90).powf(1.2);
                (
                    (
                        0.56 - breath_024 * 0.02,
                        0.06,
                        0.26,
                        0.0,
                        0.04,
                        0.0,
                        0.30,
                        1.0,
                    ),
                    (
                        0.50 - reach * 0.12,
                        0.18 + reach * 0.68,
                        0.36 + reach * 0.66,
                        -0.16 * reach,
                        -0.12 * reach,
                        -0.28 * reach,
                        0.32 + reach * 0.24,
                        0.92,
                    ),
                )
            }
            ActorPosture::EntertainCheer => {
                let cheer_l = (ph * 4.6 - 1.2).sin();
                let cheer_r = (ph * 4.6 + 1.2).sin();
                (
                    (
                        0.22 - cheer_l * 0.12,
                        0.82 + cheer_l * 0.30,
                        1.14 + cheer_l * 0.18,
                        0.28,
                        -0.10,
                        0.20,
                        0.26,
                        0.82,
                    ),
                    (
                        0.22 - cheer_r * 0.12,
                        0.86 + cheer_r * 0.30,
                        1.16 + cheer_r * 0.18,
                        -0.28,
                        -0.10,
                        -0.20,
                        0.26,
                        0.82,
                    ),
                )
            }
            ActorPosture::SitReading => (
                (0.46, 0.44, 1.18, 0.14, -0.08, 0.45, 0.56, 1.0),
                (0.46, 0.44, 1.18, -0.14, -0.08, -0.45, 0.56, 1.0),
            ),
            ActorPosture::SitTable => {
                let table_top_y = actor
                    .nearby_furn_sdfs
                    .iter()
                    .find(|f| matches!(f.kind, FurnKind::CafeTable | FurnKind::Desk))
                    .map_or(0.745, |f| f.seat_surface_y.max(0.745));
                // M5: place SitTable hands at `table_surface_y + 0.035` (`~0.78 m`, zero table clip!).
                let target_wrist_z = (table_top_y + 0.035).clamp(0.76, 0.88);
                let solve_arm_reach = |sgn: f32| -> f32 {
                    let shoulder = ZVec3::new(sgn * 0.18, 0.0, 1.38 + seat_drop);
                    let wrist_t = ZVec3::new(sgn * 0.16, 0.34, target_wrist_z);
                    let torso_obs = [CapsuleSdf {
                        a: ZVec3::new(0.0, 0.0, 0.92 + seat_drop),
                        b: ZVec3::new(0.0, 0.0, 1.40 + seat_drop),
                        radius: 0.145,
                    }];
                    let ik = solve_twostage_zeroclip_arm_ik(
                        shoulder,
                        wrist_t,
                        0.26,
                        0.25,
                        ZVec3::new(sgn * 0.4, -0.5, -0.3),
                        0.0,
                        0.045,
                        0.015,
                        0.08,
                        &torso_obs,
                    );
                    (0.50 + (ik.elbow.y - shoulder.y).abs() * 0.48).clamp(0.42, 0.76)
                };
                let (rl, rr) = (solve_arm_reach(-1.0), solve_arm_reach(1.0));
                let sip = if has_prop {
                    (ph * 0.85).sin().max(0.0) * 0.18
                } else {
                    0.0
                };
                (
                    (
                        0.46,
                        rl,
                        1.06,
                        0.08,
                        0.05,
                        0.15,
                        if has_prop { 0.52 } else { 0.28 },
                        1.0,
                    ),
                    (
                        0.46,
                        rr + sip,
                        1.08 + sip * 0.4,
                        -0.08,
                        -0.06,
                        -0.18,
                        if has_prop { 0.62 } else { 0.28 },
                        1.0,
                    ),
                )
            }
            ActorPosture::ConverseNatural => {
                // Relaxed waist-level alternating conversational phrases (spending ~55% of time
                // resting naturally at the sides so idle crowd NPCs never hold frozen outstretched arms).
                let g_r = (((ph * 0.95).sin() - 0.15).max(0.0) / 0.85).powf(1.2);
                let g_l = (((ph * 0.82 + 2.6).sin() - 0.22).max(0.0) / 0.78).powf(1.2);
                let beat_r = (ph * 2.80).sin() * 0.06 * g_r;
                let beat_l = (ph * 2.30 + 0.8).sin() * 0.05 * g_l;
                (
                    (
                        0.58 - g_l * 0.06,
                        0.04 + g_l * 0.18 + beat_l,
                        0.24 + g_l * 0.62,
                        0.20 * g_l,
                        -0.08 * g_l,
                        0.32 * g_l,
                        0.28 - 0.08 * g_l,
                        0.92,
                    ),
                    (
                        0.58 - g_r * 0.06,
                        0.04 + g_r * 0.20 + beat_r,
                        0.24 + g_r * 0.68,
                        -0.22 * g_r,
                        -0.10 * g_r,
                        -0.36 * g_r,
                        0.26 - 0.08 * g_r,
                        0.92,
                    ),
                )
            }
            ActorPosture::CleanSweep => {
                // Angled two-hand broom/mop grip sweeping laterally across the floor.
                let sweep = (ph * 3.4).sin();
                (
                    (
                        0.44 - sweep * 0.08,
                        0.56 + sweep * 0.14,
                        1.02 - sweep * 0.10,
                        0.26 + sweep * 0.16,
                        -0.08,
                        0.18 + sweep * 0.16,
                        0.74,
                        1.0,
                    ),
                    (
                        0.42 + sweep * 0.08,
                        0.36 - sweep * 0.16,
                        0.86 + sweep * 0.10,
                        -0.22 + sweep * 0.18,
                        -0.10,
                        -0.16 + sweep * 0.22,
                        0.78,
                        1.0,
                    ),
                )
            }
            ActorPosture::TreatPatient => {
                // L_Hand holds medical clipboard at chest; R_Hand calm clinical check/charting reach.
                let inspect = (ph * 1.9).sin() * 0.5 + 0.5;
                (
                    (0.44, 0.42, 1.25, 0.20, -0.06, 0.36, 0.64, 1.0),
                    (
                        0.44 - inspect * 0.06,
                        0.50 + inspect * 0.32,
                        0.90 - inspect * 0.18,
                        -0.16,
                        -0.10 + inspect * 0.08,
                        -0.24,
                        0.54,
                        0.96,
                    ),
                )
            }
            ActorPosture::CookStove => {
                // L_Hand braces/seasons while R_Hand drives circular stirring/saute orbit (`4.8 rad/s`).
                let orb_x = (ph * 4.8).cos();
                let orb_z = (ph * 4.8).sin();
                (
                    (
                        0.46,
                        0.48 + orb_z * 0.04,
                        1.04,
                        0.16,
                        -0.08,
                        0.20,
                        0.72,
                        1.0,
                    ),
                    (
                        0.44 + orb_x * 0.08,
                        0.58 + orb_z * 0.14,
                        1.06 - orb_z * 0.12,
                        -0.18 + orb_x * 0.12,
                        -0.12 + orb_z * 0.08,
                        orb_x * 0.34,
                        0.78,
                        1.0,
                    ),
                )
            }
            ActorPosture::RepairUtility => {
                // Utility crouch: L_Hand braces conduit/panel; R_Hand rapid wrench ratchet (`6.5 rad/s`).
                let ratchet = (ph * 6.5).sin();
                (
                    (0.46, 0.62, 0.92, 0.18, -0.10, 0.20, 0.68, 1.0),
                    (
                        0.44,
                        0.66 + ratchet * 0.08,
                        0.98 + ratchet * 0.10,
                        -0.18,
                        -0.12 + ratchet * 0.10,
                        ratchet * 0.55,
                        0.82,
                        1.0,
                    ),
                )
            }
            ActorPosture::WorkTending => {
                if restock_shelf {
                    // Two-phase waist-crouch crate lift -> overhead shelf place (`arm_pitch = 1.05`).
                    let lift = restock_phase;
                    let pitch = 0.36 + lift * 0.69;
                    let elbow = 1.06 - lift * 0.34;
                    (
                        (
                            0.42 - lift * 0.10,
                            pitch,
                            elbow,
                            0.16,
                            -0.08,
                            0.24,
                            0.76,
                            1.0,
                        ),
                        (
                            0.42 - lift * 0.10,
                            pitch,
                            elbow,
                            -0.16,
                            -0.08,
                            -0.24,
                            0.76,
                            1.0,
                        ),
                    )
                } else if dispatch_freight {
                    // Waist-level two-hand freight crate carry/load stance.
                    let shift = (ph * 1.8).sin() * 0.06;
                    (
                        (0.42, 0.48 + shift, 1.08, 0.22, -0.06, 0.28, 0.78, 1.0),
                        (0.42, 0.48 - shift, 1.08, -0.22, -0.06, -0.28, 0.78, 1.0),
                    )
                } else {
                    // Counter/workbench bimanual tending & sorting motion with elbows tucked naturally.
                    let sweep_r = (ph * 2.1).sin();
                    let sweep_l = (ph * 2.1 + 1.9).cos();
                    (
                        (
                            0.52 - sweep_l.abs() * 0.03,
                            0.30 + sweep_l * 0.10,
                            0.88 + sweep_l * 0.14,
                            0.16 + sweep_l * 0.08,
                            -0.12 + sweep_l * 0.08,
                            0.22,
                            if has_prop { 0.58 } else { 0.36 },
                            1.0,
                        ),
                        (
                            0.52 - sweep_r.abs() * 0.03,
                            0.34 + sweep_r * 0.12,
                            0.92 + sweep_r * 0.14,
                            -0.16 + sweep_r * 0.08,
                            -0.12 + sweep_r * 0.08,
                            -0.22,
                            if has_prop { 0.62 } else { 0.38 },
                            1.0,
                        ),
                    )
                }
            }
            ActorPosture::WarmWave => {
                // Natural brief overhead greeting wave (~2.4 s every 11 s) with external humeral
                // rotation (`arm_yaw_r = +1.25`) so the forearm bends UPWARD to head height
                // (`y ~ 1.56 m`) instead of sticking horizontally outward, relaxing smoothly back
                // to natural resting arms between waves!
                let cycle = ph.rem_euclid(11.0);
                let env_in = ((cycle - 0.35) / 0.45).clamp(0.0, 1.0);
                let env_out = ((2.75 - cycle) / 0.55).clamp(0.0, 1.0);
                let raw_env = env_in.min(env_out);
                let env = raw_env * raw_env * (3.0 - 2.0 * raw_env);
                let wave = (ph * 6.4).sin() * env;
                (
                    (
                        0.58 - breath_024 * 0.02,
                        0.04,
                        0.22,
                        0.0,
                        0.04,
                        0.0,
                        0.28,
                        1.0,
                    ),
                    (
                        0.58 + (-0.25 - 0.58) * env + wave * 0.08,
                        0.03 + 0.47 * env,
                        0.22 + 1.38 * env + wave * 0.12,
                        1.25 * env,
                        0.04 + wave * 0.22,
                        -0.25 * env,
                        0.30 - 0.22 * env,
                        1.0 - 0.50 * env,
                    ),
                )
            }
            ActorPosture::LookAround => {
                // Subtle relaxed shoulder/elbow poise while scanning surroundings (never outstretched).
                let ponder = (((ph * 0.42).sin() - 0.25).max(0.0) / 0.75).powf(1.2);
                (
                    (
                        0.58 - breath_024 * 0.02,
                        0.04,
                        0.22,
                        0.0,
                        0.04,
                        0.0,
                        0.30,
                        1.0,
                    ),
                    (
                        0.56 - ponder * 0.04,
                        0.04 + ponder * 0.14,
                        0.24 + ponder * 0.52,
                        -0.14 * ponder,
                        -0.06 * ponder,
                        -0.18 * ponder,
                        0.32,
                        1.0,
                    ),
                )
            }
            ActorPosture::RestStretch => {
                let stretch = ((ph * 0.42).sin() * 0.5 + 0.5).powi(2);
                (
                    (
                        0.55 - stretch * 0.92,
                        0.08 + stretch * 0.78,
                        0.24 + stretch * 0.68,
                        0.12 * stretch,
                        -0.12 * stretch,
                        0.22 * stretch,
                        0.24 - 0.10 * stretch,
                        0.85,
                    ),
                    (
                        0.55 - stretch * 0.92,
                        0.08 + stretch * 0.78,
                        0.24 + stretch * 0.68,
                        -0.12 * stretch,
                        -0.12 * stretch,
                        -0.22 * stretch,
                        0.24 - 0.10 * stretch,
                        0.85,
                    ),
                )
            }
            ActorPosture::CarryBag => {
                let sw_l = loco_pose.arm_swing[0];
                let elb_l = 0.22 + loco_pose.forearm_lag_flex[0];
                (
                    (
                        loco_pose.idle_arm_adduct[0],
                        sw_l,
                        elb_l,
                        0.0,
                        0.04,
                        0.15,
                        0.30,
                        1.0,
                    ),
                    // Braced carrying arm cleanly adducted along hip (no wing-out!) + firm grip curl!
                    (
                        0.58,
                        0.10 + loco_pose.arm_swing[1] * 0.25,
                        0.34,
                        0.0,
                        0.06,
                        -0.14,
                        0.68,
                        1.0,
                    ),
                )
            }
            ActorPosture::ClimbStairs => (
                (
                    0.60,
                    0.14 + loco_pose.arm_swing[0] * 1.15,
                    0.38 + loco_pose.forearm_lag_flex[0] * 1.1,
                    0.0,
                    0.05,
                    0.12,
                    0.34,
                    1.0,
                ),
                (
                    0.58,
                    if has_prop {
                        0.44 + loco_pose.arm_swing[1] * 0.45
                    } else {
                        0.14 + loco_pose.arm_swing[1] * 1.15
                    },
                    if has_prop {
                        0.68
                    } else {
                        0.38 + loco_pose.forearm_lag_flex[1] * 1.1
                    },
                    0.0,
                    0.05,
                    -0.12,
                    if has_prop { 0.66 } else { 0.34 },
                    1.0,
                ),
            ),
            ActorPosture::StrutBrisk => (
                (
                    0.62,
                    loco_pose.arm_swing[0] * 1.15,
                    0.30 + loco_pose.forearm_lag_flex[0] * 1.15,
                    0.0,
                    0.04,
                    0.14,
                    0.34,
                    1.0,
                ),
                (
                    0.62,
                    loco_pose.arm_swing[1] * 1.15,
                    0.30 + loco_pose.forearm_lag_flex[1] * 1.15,
                    0.0,
                    0.04,
                    -0.14,
                    0.34,
                    1.0,
                ),
            ),
            ActorPosture::WalkNatural => (
                (
                    loco_pose.idle_arm_adduct[0],
                    loco_pose.arm_swing[0],
                    0.22 + loco_pose.forearm_lag_flex[0],
                    0.0,
                    0.04,
                    0.16,
                    0.30,
                    1.0,
                ),
                (
                    loco_pose.idle_arm_adduct[1],
                    loco_pose.arm_swing[1],
                    0.22 + loco_pose.forearm_lag_flex[1],
                    0.0,
                    0.04,
                    -0.16,
                    0.30,
                    1.0,
                ),
            ),
            ActorPosture::IdleRelaxed => (
                // M4 natural relaxed shoulder/elbow hang clearing A-pose flare (~5.7° from vertical)!
                (
                    loco_pose.idle_arm_adduct[0],
                    loco_pose.idle_arm_pitch[0],
                    loco_pose.idle_elbow_flex[0],
                    0.0,
                    0.05,
                    0.16,
                    0.30,
                    1.0,
                ),
                (
                    loco_pose.idle_arm_adduct[1],
                    loco_pose.idle_arm_pitch[1],
                    loco_pose.idle_elbow_flex[1],
                    0.0,
                    0.05,
                    -0.16,
                    0.30,
                    1.0,
                ),
            ),
        }
    };

    // Apply live per-SKU gesture overlay (`SipTilt`, `HoldUmbrella`, `ApplyMedicine`,
    // `InstallBulb`, `HoldBouquet`, `PageFlip`, etc.) symmetrically on NPCs!
    let mut gesture_jaw_add = 0.0_f32;
    let gesture_kind = gesture_opt
        .filter(|g| g.active)
        .map_or(SkuGestureKind::None, |g| g.kind);
    if let Some(g) = gesture_opt.filter(|g| g.active) {
        let gd = evaluate_sku_gesture_overlay(g);
        if gd.weight > 0.005 {
            let w = gd.weight;
            if let Some(v) = gd.arm_adduct_l {
                des_add_l += (v - des_add_l) * w;
            }
            if let Some(v) = gd.arm_pitch_l {
                des_pit_l += (v - des_pit_l) * w;
            }
            if let Some(v) = gd.elbow_flex_l {
                des_elb_l += (v - des_elb_l) * w;
            }
            if let Some(v) = gd.wrist_roll_l {
                wrist_roll_l += (v - wrist_roll_l) * w;
            }
            if let Some(v) = gd.arm_adduct_r {
                des_add_r += (v - des_add_r) * w;
            }
            if let Some(v) = gd.arm_pitch_r {
                des_pit_r += (v - des_pit_r) * w;
            }
            if let Some(v) = gd.elbow_flex_r {
                des_elb_r += (v - des_elb_r) * w;
            }
            if let Some(v) = gd.wrist_roll_r {
                wrist_roll_r += (v - wrist_roll_r) * w;
            }
            if let Some(v) = gd.finger_curl_l {
                finger_curl_l = finger_curl_l.max(v * w);
            }
            if let Some(v) = gd.finger_curl_r {
                finger_curl_r = finger_curl_r.max(v * w);
            }
            head_pitch_extra += gd.head_pitch_add;
            gesture_jaw_add = gd.jaw_add;
        }
    }

    let (mut clav_lift_l, clav_pro_l, arm_adduct_l, arm_pitch_l, elbow_flex_l, mut arm_ik_deltas_l) =
        solve_arm_side(true, des_add_l, des_pit_l, des_elb_l, arm_yaw_l);
    let (
        mut clav_lift_r,
        clav_pro_r,
        mut arm_adduct_r,
        arm_pitch_r,
        elbow_flex_r,
        mut arm_ik_deltas_r,
    ) = solve_arm_side(false, des_add_r, des_pit_r, des_elb_r, arm_yaw_r);

    // Wire real `solve_driver_steering_arms` IK for NPC vehicle drivers too (`#677` Deliverable 2)!
    if driving {
        let steer_rad = (actor.yaw_vel_rad_s * 0.45).clamp(-0.75, 0.75);
        let ([(ul, fl), (ur, fr)], [cl_drv, cr_drv]) =
            solve_npc_driver_steering_cc0_arms(steer_rad, false);
        clav_lift_l = cl_drv;
        clav_lift_r = cr_drv;
        arm_ik_deltas_l = Some(crate::explorer_figure::solve_cc0_arm_deltas(
            false, cl_drv, ul, fl,
        ));
        arm_ik_deltas_r = Some(crate::explorer_figure::solve_cc0_arm_deltas(
            true, cr_drv, ur, fr,
        ));
    }

    // Preserve explicit upward overhead wave abduction & Codman clavicle lift scaled by wave envelope!
    if posture == ActorPosture::WarmWave {
        let cycle = ph.rem_euclid(11.0);
        let raw_env = ((cycle - 0.35) / 0.45)
            .clamp(0.0, 1.0)
            .min(((2.75 - cycle) / 0.55).clamp(0.0, 1.0));
        let env = raw_env * raw_env * (3.0 - 2.0 * raw_env);
        arm_adduct_r = if env > 0.02 {
            des_add_r
        } else {
            loco_pose.idle_arm_adduct[1]
        };
        clav_lift_r = clav_lift_r.max(0.18 * env);
        if env > 0.02 {
            arm_ik_deltas_r = None;
        }
    } else if posture == ActorPosture::CarryBag {
        clav_lift_r = (clav_lift_r + 0.065).clamp(-0.08, 0.22);
    } else if restock_shelf && posture == ActorPosture::WorkTending {
        clav_lift_l = clav_lift_l.max(0.18 * restock_phase);
        clav_lift_r = clav_lift_r.max(0.18 * restock_phase);
    }

    // Keep head yaw clear of glance when a dedicated scanning posture owns head yaw.
    if posture == ActorPosture::IdleRelaxed {
        head_yaw_extra = loco_pose.head_glance_yaw;
    }

    PrecomputedActorBiomech {
        ph,
        posture,
        gesture_kind,
        driving,
        reading,
        breath_024,
        vor_head_yaw_rad: actor.vor_head_yaw_rad,
        eye_pitch_facs: (actor.micro_acting.facs_24[19] - actor.micro_acting.facs_24[18]) * 0.14,
        eye_glance_yaw: loco_pose.eye_glance_yaw,
        eye_glance_pitch: loco_pose.eye_glance_pitch,
        jaw_rad: (actor.micro_acting.facs_24[12] * 0.26 + gesture_jaw_add).clamp(0.0, 0.36),
        hips_offset,
        hips_yaw,
        hips_pitch,
        hips_roll,
        spine_pitch,
        spine_roll,
        spine1_pitch,
        spine1_yaw,
        chest_pitch,
        chest_yaw,
        head_yaw_extra,
        head_pitch_extra,
        head_roll_extra,
        hip_pitch_l,
        hip_pitch_r,
        hip_splay_l,
        hip_splay_r,
        knee_flex_l,
        knee_flex_r,
        ankle_pitch_l,
        ankle_pitch_r,
        foot_bank_rad,
        mtp_toe_l,
        mtp_toe_r,
        clavicle_lift_l: clav_lift_l,
        clavicle_lift_r: clav_lift_r,
        clavicle_protract_l: clav_pro_l,
        clavicle_protract_r: clav_pro_r,
        arm_adduct_l,
        arm_adduct_r,
        arm_pitch_l,
        arm_pitch_r,
        arm_yaw_l,
        arm_yaw_r,
        elbow_flex_l,
        elbow_flex_r,
        arm_ik_deltas_l,
        arm_ik_deltas_r,
        wrist_flex_l,
        wrist_flex_r,
        wrist_roll_l,
        wrist_roll_r,
        finger_curl_l,
        finger_curl_r,
        finger_splay_l,
        finger_splay_r,
    }
}

/// Lightweight analytic biomechanics evaluator for mid-distance `LOD1`/`LOD2` crowd rigs
/// using the EXACT SAME M1–M6 unified locomotion curves (`evaluate_unified_locomotion`) as `LOD0`!
#[allow(dead_code)]
fn evaluate_cc0_biomech_lod1_fast(actor: &SimCastActor, t: f32) -> PrecomputedActorBiomech {
    evaluate_cc0_biomech_lod1_with_state(actor, None, None, t)
}

fn evaluate_cc0_biomech_lod1_with_state(
    actor: &SimCastActor,
    loco_opt: Option<&ActorLocomotionState>,
    gesture_opt: Option<&SkuGestureOverlay>,
    t: f32,
) -> PrecomputedActorBiomech {
    let ph = t + actor.phase_offset_s;
    let posture = actor.desired_posture;
    let fw = actor.dna.footwear_spec();
    let walking = posture.is_locomotion() && actor.move_speed_mps > 0.06;
    let climbing = posture == ActorPosture::ClimbStairs;
    let driving = actor.pose_hint == Cc0PoseHint::DriveVehicle;
    let pushing_cart = actor.pose_hint == Cc0PoseHint::PushCart;
    let restock_shelf = actor.pose_hint == Cc0PoseHint::RestockShelf;
    let dispatch_freight = actor.pose_hint == Cc0PoseHint::DispatchFreight;
    let restock_phase = if restock_shelf {
        (ph * 1.45).sin() * 0.5 + 0.5
    } else {
        0.0
    };
    let seated = driving
        || matches!(
            posture,
            ActorPosture::SitTable | ActorPosture::SitReading | ActorPosture::UseToilet
        );
    let supine = matches!(posture, ActorPosture::SupineBed);
    let reading = matches!(posture, ActorPosture::SitReading);
    let breath_024 = (std::f32::consts::TAU * 0.24 * ph).sin();

    let mut fallback_loco;
    let loco_ref: &ActorLocomotionState = if let Some(l) = loco_opt {
        l
    } else {
        fallback_loco = ActorLocomotionState::new(actor.dna.seed, actor.height_scale);
        let speed = if walking {
            actor.move_speed_mps.max(0.45)
        } else {
            0.0
        };
        let stride_len = ActorLocomotionState::stride_length_for_speed(
            speed,
            actor.height_scale,
            fw.stride_multiplier(),
            climbing,
        );
        fallback_loco.speed_mps = speed;
        fallback_loco.stride_len_m = stride_len;
        fallback_loco.gait_blend = if walking { 1.0 } else { 0.0 };
        fallback_loco.sprint_01 = if posture == ActorPosture::StrutBrisk {
            0.75
        } else {
            ((speed - 1.85) / 1.55).clamp(0.0, 1.0)
        };
        fallback_loco.climbing_stairs = climbing;
        fallback_loco.stride_phase = if walking {
            (ph * speed.min(3.30) / stride_len.max(0.50)).rem_euclid(1.0)
        } else {
            0.0
        };
        &fallback_loco
    };

    let ankle_z = evaluate_sole_ground_guard_v47(fw, 1.0).guarded_ankle_z_m;
    let loco_pose =
        evaluate_unified_locomotion(loco_ref, ph, 1.0, ankle_z, walking && !seated && !supine);

    let (
        hip_pitch_l,
        hip_pitch_r,
        knee_flex_l,
        knee_flex_r,
        hip_splay_l,
        hip_splay_r,
        hips_offset,
        hips_yaw,
        hips_pitch,
        hips_roll,
    ) = if supine {
        (
            0.14,
            0.22,
            0.24,
            0.36,
            0.05,
            0.05,
            Vec3::new(0.0, -0.52, 0.16),
            0.0,
            -std::f32::consts::FRAC_PI_2,
            0.0,
        )
    } else if seated {
        let drop: f32 = if posture == ActorPosture::UseToilet {
            -0.42
        } else {
            -0.35
        };
        let (sh, sk, _) = solve_seated_floor_contact_leg_ik(
            (0.9067_f32 + drop).max(0.42),
            0.0,
            ankle_z,
            0.4112,
            0.4179,
            0.33,
        );
        (
            sh,
            sh,
            sk,
            sk,
            0.06,
            0.06,
            Vec3::new(0.0, drop, 0.02),
            0.0,
            0.0,
            0.0,
        )
    } else if posture == ActorPosture::RepairUtility {
        (
            0.56,
            0.56,
            1.00,
            1.00,
            0.06,
            0.06,
            Vec3::new(0.0, -0.22, 0.02),
            0.0,
            0.0,
            0.0,
        )
    } else if posture == ActorPosture::CleanSweep {
        let sweep = (ph * 3.4).sin();
        (
            0.14,
            0.10,
            0.22,
            0.18,
            0.04,
            0.04,
            Vec3::new(sweep * 0.018, -0.02, 0.0),
            sweep * 0.09,
            0.0,
            0.0,
        )
    } else if restock_shelf && posture == ActorPosture::WorkTending {
        let crouch = 1.0 - restock_phase;
        (
            0.08 + crouch * 0.30,
            0.08 + crouch * 0.30,
            0.14 + crouch * 0.52,
            0.14 + crouch * 0.52,
            0.04,
            0.04,
            Vec3::new(0.0, -0.14 * crouch, 0.0),
            0.0,
            0.0,
            0.0,
        )
    } else if walking {
        // M1 + M3 + M6 unified LOD1 locomotion: planted stance sweeps backward, lifted swing
        // advances forward with peak knee flex, smooth `-cos(2*tau)` pelvis vault, correct twist!
        (
            loco_pose.lod1_hip_pitch[0],
            loco_pose.lod1_hip_pitch[1],
            loco_pose.lod1_knee_flex[0],
            loco_pose.lod1_knee_flex[1],
            0.0,
            0.0,
            Vec3::new(loco_pose.pelvis_sway_x, loco_pose.pelvis_vault_y, 0.0),
            loco_pose.pelvis_yaw,
            0.0,
            loco_pose.pelvis_roll,
        )
    } else {
        // M4 contrapposto idle stance on LOD1!
        (
            loco_pose.lod1_hip_pitch[0],
            loco_pose.lod1_hip_pitch[1],
            loco_pose.lod1_knee_flex[0],
            loco_pose.lod1_knee_flex[1],
            loco_pose.idle_thigh_splay[0],
            loco_pose.idle_thigh_splay[1],
            Vec3::new(loco_pose.pelvis_sway_x, 0.0, 0.0),
            0.0,
            0.0,
            loco_pose.pelvis_roll,
        )
    };

    let (
        mut arm_adduct_l,
        mut arm_pitch_l,
        mut elbow_flex_l,
        mut arm_adduct_r,
        mut arm_pitch_r,
        mut elbow_flex_r,
    ) = if driving {
        (0.44, 0.88, 0.62, 0.44, 0.88, 0.62)
    } else if pushing_cart {
        (0.48, 0.68, 0.52, 0.48, 0.68, 0.52)
    } else if supine {
        (0.54, 0.16, 0.68, 0.54, 0.18, 0.76)
    } else if posture == ActorPosture::TakeShower {
        let s = (ph * 4.6).sin() * 0.20;
        (0.24, 1.18 - s, 1.42, 0.24, 1.20 + s, 1.44)
    } else if posture == ActorPosture::WashHands {
        let s = (ph * 7.2).sin() * 0.08;
        (0.44, 0.56 + s, 1.18, 0.44, 0.56 - s, 1.18)
    } else if posture == ActorPosture::CleanSweep {
        let sweep = (ph * 3.4).sin();
        (
            0.44 - sweep * 0.08,
            0.56 + sweep * 0.14,
            1.00,
            0.42 + sweep * 0.08,
            0.36 - sweep * 0.16,
            0.86,
        )
    } else if posture == ActorPosture::TreatPatient {
        let inspect = (ph * 1.9).sin() * 0.5 + 0.5;
        (
            0.44,
            0.42,
            1.25,
            0.44 - inspect * 0.06,
            0.50 + inspect * 0.30,
            0.88 - inspect * 0.16,
        )
    } else if posture == ActorPosture::CookStove {
        let orb_x = (ph * 4.8).cos();
        let orb_z = (ph * 4.8).sin();
        (
            0.46,
            0.48,
            1.04,
            0.44 + orb_x * 0.08,
            0.58 + orb_z * 0.14,
            1.04 - orb_z * 0.10,
        )
    } else if posture == ActorPosture::RepairUtility {
        let ratchet = (ph * 6.5).sin();
        (
            0.46,
            0.62,
            0.92,
            0.44,
            0.66 + ratchet * 0.08,
            0.98 + ratchet * 0.10,
        )
    } else if restock_shelf && posture == ActorPosture::WorkTending {
        let pitch = 0.36 + restock_phase * 0.69;
        let elbow = 1.06 - restock_phase * 0.34;
        (0.42, pitch, elbow, 0.42, pitch, elbow)
    } else if dispatch_freight && posture == ActorPosture::WorkTending {
        (0.42, 0.48, 1.06, 0.42, 0.48, 1.06)
    } else if posture == ActorPosture::OperateMachine {
        let s = (ph * 3.1).sin() * 0.18;
        (0.48, 0.56 - s, 0.96, 0.48, 0.60 + s, 1.02)
    } else if posture == ActorPosture::ShopBrowse {
        let reach = (((ph * 0.65).sin() - 0.10).max(0.0) / 0.90).powf(1.2);
        (
            loco_pose.idle_arm_adduct[0],
            0.06,
            0.24,
            0.50 - reach * 0.10,
            0.18 + reach * 0.62,
            0.34 + reach * 0.60,
        )
    } else if posture == ActorPosture::EntertainCheer {
        let s = (ph * 4.6).sin() * 0.24;
        (0.24, 0.82 - s, 1.14, 0.24, 0.86 + s, 1.16)
    } else if seated {
        (0.46, 0.54, 1.06, 0.46, 0.54, 1.06)
    } else if posture == ActorPosture::CarryBag {
        (
            loco_pose.idle_arm_adduct[0],
            loco_pose.arm_swing[0],
            0.22 + loco_pose.forearm_lag_flex[0],
            0.58,
            0.10,
            0.34,
        )
    } else if walking {
        (
            loco_pose.idle_arm_adduct[0],
            loco_pose.arm_swing[0],
            0.22 + loco_pose.forearm_lag_flex[0],
            loco_pose.idle_arm_adduct[1],
            loco_pose.arm_swing[1],
            0.22 + loco_pose.forearm_lag_flex[1],
        )
    } else if posture == ActorPosture::ConverseNatural {
        let g_r = (((ph * 0.95).sin() - 0.15).max(0.0) / 0.85).powf(1.2);
        (
            loco_pose.idle_arm_adduct[0],
            0.04,
            0.24,
            loco_pose.idle_arm_adduct[1] - g_r * 0.10,
            0.04 + g_r * 0.18,
            0.24 + g_r * 0.58,
        )
    } else {
        // M4 relaxed arms clearing A-pose flare on LOD1 too!
        (
            loco_pose.idle_arm_adduct[0],
            loco_pose.idle_arm_pitch[0],
            loco_pose.idle_elbow_flex[0],
            loco_pose.idle_arm_adduct[1],
            loco_pose.idle_arm_pitch[1],
            loco_pose.idle_elbow_flex[1],
        )
    };

    let gesture_kind = gesture_opt
        .filter(|g| g.active)
        .map_or(SkuGestureKind::None, |g| g.kind);
    let mut head_pitch_add = 0.0_f32;
    if let Some(g) = gesture_opt.filter(|g| g.active) {
        let gd = evaluate_sku_gesture_overlay(g);
        if gd.weight > 0.005 {
            let w = gd.weight;
            if let Some(v) = gd.arm_adduct_l {
                arm_adduct_l += (v - arm_adduct_l) * w;
            }
            if let Some(v) = gd.arm_pitch_l {
                arm_pitch_l += (v - arm_pitch_l) * w;
            }
            if let Some(v) = gd.elbow_flex_l {
                elbow_flex_l += (v - elbow_flex_l) * w;
            }
            if let Some(v) = gd.arm_adduct_r {
                arm_adduct_r += (v - arm_adduct_r) * w;
            }
            if let Some(v) = gd.arm_pitch_r {
                arm_pitch_r += (v - arm_pitch_r) * w;
            }
            if let Some(v) = gd.elbow_flex_r {
                elbow_flex_r += (v - elbow_flex_r) * w;
            }
            head_pitch_add = gd.head_pitch_add;
        }
    }

    let (arm_ik_deltas_l, arm_ik_deltas_r) = if driving {
        let steer_rad = (actor.yaw_vel_rad_s * 0.45).clamp(-0.75, 0.75);
        let ([(ul, fl), (ur, fr)], [cl_drv, cr_drv]) =
            solve_npc_driver_steering_cc0_arms(steer_rad, false);
        (
            Some(crate::explorer_figure::solve_cc0_arm_deltas(
                false, cl_drv, ul, fl,
            )),
            Some(crate::explorer_figure::solve_cc0_arm_deltas(
                true, cr_drv, ur, fr,
            )),
        )
    } else {
        (None, None)
    };

    PrecomputedActorBiomech {
        ph,
        posture,
        gesture_kind,
        driving,
        reading,
        breath_024,
        vor_head_yaw_rad: actor.vor_head_yaw_rad,
        eye_pitch_facs: 0.0,
        eye_glance_yaw: loco_pose.eye_glance_yaw,
        eye_glance_pitch: loco_pose.eye_glance_pitch,
        jaw_rad: 0.0,
        hips_offset,
        hips_yaw,
        hips_pitch,
        hips_roll,
        spine_pitch: match posture {
            ActorPosture::CleanSweep => 0.10,
            ActorPosture::TreatPatient => 0.055,
            ActorPosture::CookStove => 0.095,
            ActorPosture::RepairUtility => 0.14,
            _ if walking => loco_pose.pelvis_pitch_lean * 0.55,
            _ => 0.01,
        },
        spine_roll: if seated || supine {
            0.0
        } else {
            loco_pose.spine_roll
        },
        spine1_pitch: match posture {
            ActorPosture::CleanSweep => 0.06,
            ActorPosture::CookStove => 0.07,
            ActorPosture::RepairUtility => 0.09,
            _ if walking => loco_pose.pelvis_pitch_lean * 0.45,
            _ => 0.0,
        },
        spine1_yaw: if posture == ActorPosture::CleanSweep {
            (ph * 3.4).sin() * 0.24
        } else if walking {
            loco_pose.thorax_yaw * 0.45
        } else {
            0.0
        },
        chest_pitch: loco_pose.breath_pitch,
        chest_yaw: if posture == ActorPosture::CleanSweep {
            (ph * 3.4).sin() * 0.16
        } else if walking {
            loco_pose.thorax_yaw * 0.55
        } else {
            0.0
        },
        head_yaw_extra: loco_pose.head_glance_yaw,
        head_pitch_extra: match posture {
            ActorPosture::CleanSweep | ActorPosture::CookStove => 0.24,
            ActorPosture::TreatPatient => 0.22,
            ActorPosture::RepairUtility => 0.18,
            _ => loco_pose.head_glance_pitch,
        } + head_pitch_add,
        head_roll_extra: 0.0,
        hip_pitch_l,
        hip_pitch_r,
        hip_splay_l,
        hip_splay_r,
        knee_flex_l,
        knee_flex_r,
        ankle_pitch_l: if seated || supine {
            0.0
        } else {
            loco_pose.world_ankle_dorsi[0]
        },
        ankle_pitch_r: if seated || supine {
            0.0
        } else {
            loco_pose.world_ankle_dorsi[1]
        },
        foot_bank_rad: 0.0,
        mtp_toe_l: if walking {
            loco_pose.mtp_toe_dorsi[0]
        } else {
            0.0
        },
        mtp_toe_r: if walking {
            loco_pose.mtp_toe_dorsi[1]
        } else {
            0.0
        },
        clavicle_lift_l: loco_pose.clavicle_breath_lift,
        clavicle_lift_r: loco_pose.clavicle_breath_lift,
        clavicle_protract_l: 0.0,
        clavicle_protract_r: 0.0,
        arm_adduct_l,
        arm_adduct_r,
        arm_pitch_l,
        arm_pitch_r,
        arm_yaw_l: 0.0,
        arm_yaw_r: 0.0,
        elbow_flex_l,
        elbow_flex_r,
        arm_ik_deltas_l,
        arm_ik_deltas_r,
        wrist_flex_l: 0.04,
        wrist_flex_r: 0.04,
        wrist_roll_l: 0.14,
        wrist_roll_r: -0.14,
        finger_curl_l: 0.30,
        finger_curl_r: 0.30,
        finger_splay_l: 1.0,
        finger_splay_r: 1.0,
    }
}

/// Sample dual-foot `(dy_l, dy_r, [pitch_l, pitch_r], cross_slope_rad)` **longitudinal + lateral**
/// terrain/plaza/road/bridge/stair surface elevation deltas relative to `actor_pos.y` (M5!).
fn sample_dual_foot_ground_deltas(
    expedition: Option<&Expedition>,
    grounding: &mut sandbox_world::site_cast_sim::CrowdGroundingScratch,
    actor_pos: Vec3,
    yaw_rad: f32,
    posture: ActorPosture,
    foot_fwd_l: f32,
    foot_fwd_r: f32,
) -> (f32, f32, [f32; 2], f32) {
    if matches!(
        posture,
        ActorPosture::SitTable
            | ActorPosture::SitReading
            | ActorPosture::UseToilet
            | ActorPosture::SupineBed
    ) {
        return (0.0, 0.0, [0.0, 0.0], 0.0);
    }
    let Some(exp) = expedition else {
        return (0.0, 0.0, [0.0, 0.0], 0.0);
    };
    if exp.world.is_indoors() || exp.world.player_level() != 0 {
        return (0.0, 0.0, [0.0, 0.0], 0.0);
    }
    let ro = ground(exp.render_origin);
    let (sy, cy) = yaw_rad.sin_cos();
    let fwd_x = sy;
    let fwd_z = cy;
    let left_x = cy;
    let left_z = -sy;
    let wx = ro.x + actor_pos.x;
    let wz = ro.z + actor_pos.z;

    let resolve_plaza_foot_y =
        |grounding: &mut sandbox_world::site_cast_sim::CrowdGroundingScratch,
         fx: f32,
         fz: f32|
         -> (f32, bool) {
            let (base_y, walkable) = grounding.resolve_world_surface_y(&exp.world, [fx, fz]);
            let plaza = exp.world.sample_plaza_or_terrace_surface([fx, fz]);
            if plaza.kind == worldgen::PlazaSurfaceKind::FlatTerrain {
                (base_y, walkable)
            } else if !plaza.walkable {
                (base_y, false)
            } else {
                let raw_ty = grounding.sample_cached_terrain_y(&exp.world, fx, fz);
                (
                    resolve_plaza_grounded_y_from_sample(plaza, raw_ty, base_y),
                    true,
                )
            }
        };

    let sample_foot = |grounding: &mut sandbox_world::site_cast_sim::CrowdGroundingScratch,
                       lat_s: f32,
                       fwd_off: f32|
     -> (f32, f32) {
        let fx = wx + left_x * (lat_s * 0.105) + fwd_x * fwd_off;
        let fz = wz + left_z * (lat_s * 0.105) + fwd_z * fwd_off;
        let (y_mid, w_mid) = resolve_plaza_foot_y(grounding, fx, fz);
        if !w_mid {
            return (0.0, 0.0);
        }
        let dy = (y_mid - actor_pos.y).clamp(-0.24, 0.28);
        // Sample toe vs heel longitudinally (`±0.11 m`) to match slope pitch cleanly!
        let (y_toe, wt) = resolve_plaza_foot_y(grounding, fx + fwd_x * 0.11, fz + fwd_z * 0.11);
        let (y_heel, wh) = resolve_plaza_foot_y(grounding, fx - fwd_x * 0.11, fz - fwd_z * 0.11);
        let pitch = if wt && wh {
            ((y_toe - y_heel) / 0.22).atan().clamp(-0.34, 0.34)
        } else {
            0.0
        };
        (dy, pitch)
    };

    let (dy_l, pitch_l) = sample_foot(grounding, 1.0, foot_fwd_l);
    let (dy_r, pitch_r) = sample_foot(grounding, -1.0, foot_fwd_r);
    let cross_slope = ((dy_l - dy_r) / 0.21).atan().clamp(-0.35, 0.35);
    (dy_l, dy_r, [pitch_l, pitch_r], cross_slope)
}

/// Evaluate pure character-space `(delta_pos, rot, use_char_conjugate)` for any bone in an
/// evaluated [`PrecomputedActorBiomech`] frame (`M5` conjugate rest frames + exact shin-tilt
/// ankle subtraction + symmetric outward-positive thigh splay!).
fn eval_biomech_bone_target(
    role: Cc0BoneRole,
    eval: &PrecomputedActorBiomech,
) -> (Vec3, Quat, bool) {
    match role {
        Cc0BoneRole::Hips => (
            eval.hips_offset,
            (Quat::from_rotation_y(eval.hips_yaw)
                * Quat::from_rotation_z(eval.hips_roll)
                * Quat::from_rotation_x(eval.hips_pitch))
            .normalize(),
            true,
        ),
        Cc0BoneRole::Spine => (
            Vec3::ZERO,
            (Quat::from_rotation_x(eval.spine_pitch) * Quat::from_rotation_z(eval.spine_roll))
                .normalize(),
            true,
        ),
        Cc0BoneRole::Spine1 => (
            Vec3::ZERO,
            (Quat::from_rotation_x(eval.spine1_pitch) * Quat::from_rotation_y(eval.spine1_yaw))
                .normalize(),
            true,
        ),
        Cc0BoneRole::ChestOrSpine2 => (
            Vec3::ZERO,
            (Quat::from_rotation_x(eval.chest_pitch) * Quat::from_rotation_y(eval.chest_yaw))
                .normalize(),
            true,
        ),
        Cc0BoneRole::LClavicle => (
            Vec3::ZERO,
            (Quat::from_rotation_z(eval.clavicle_lift_l)
                * Quat::from_rotation_y(-eval.clavicle_protract_l))
            .normalize(),
            true,
        ),
        Cc0BoneRole::RClavicle => (
            Vec3::ZERO,
            (Quat::from_rotation_z(-eval.clavicle_lift_r)
                * Quat::from_rotation_y(eval.clavicle_protract_r))
            .normalize(),
            true,
        ),
        Cc0BoneRole::Neck => {
            let yaw =
                (eval.vor_head_yaw_rad * 0.35 + eval.head_yaw_extra * 0.35).clamp(-0.42, 0.42);
            let pitch = eval.breath_024 * 0.012 + eval.head_pitch_extra * 0.35;
            (
                Vec3::ZERO,
                (Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch)).normalize(),
                true,
            )
        }
        Cc0BoneRole::Head => {
            let ambient = if eval.reading || eval.posture == ActorPosture::LookAround {
                0.0
            } else {
                (std::f32::consts::TAU * 0.11 * eval.ph).sin() * 0.05
            };
            let yaw = (eval.head_yaw_extra * 0.65 + ambient).clamp(-0.46, 0.46);
            let roll =
                (std::f32::consts::TAU * 0.16 * eval.ph + 0.7).sin() * 0.022 + eval.head_roll_extra;
            let pitch = eval.breath_024 * 0.016 + eval.head_pitch_extra * 0.65;
            (
                Vec3::ZERO,
                (Quat::from_rotation_y(yaw)
                    * Quat::from_rotation_z(roll)
                    * Quat::from_rotation_x(pitch))
                .normalize(),
                true,
            )
        }
        Cc0BoneRole::Eye => {
            let saccade =
                (std::f32::consts::TAU * 0.35 * eval.ph).sin() * 0.025 + eval.eye_glance_yaw * 0.65;
            let eye_pitch = eval.eye_pitch_facs * 0.5 + eval.eye_glance_pitch;
            (
                Vec3::ZERO,
                (Quat::from_rotation_z(saccade) * Quat::from_rotation_x(-eye_pitch)).normalize(),
                false,
            )
        }
        Cc0BoneRole::Jaw => (Vec3::ZERO, Quat::from_rotation_x(eval.jaw_rad), true),
        // M5 character-space thighs: `+hip_pitch` swings leg FORWARD (`-X`); `+hip_splay` spreads
        // BOTH legs symmetrically OUTWARD (`L = +Z`, `R = -Z`), `-adduct` narrows idle stance!
        Cc0BoneRole::LThigh => (
            Vec3::ZERO,
            (Quat::from_rotation_x(-eval.hip_pitch_l) * Quat::from_rotation_z(eval.hip_splay_l))
                .normalize(),
            true,
        ),
        Cc0BoneRole::RThigh => (
            Vec3::ZERO,
            (Quat::from_rotation_x(-eval.hip_pitch_r) * Quat::from_rotation_z(-eval.hip_splay_r))
                .normalize(),
            true,
        ),
        Cc0BoneRole::LShin => (Vec3::ZERO, Quat::from_rotation_x(eval.knee_flex_l), true),
        Cc0BoneRole::RShin => (Vec3::ZERO, Quat::from_rotation_x(eval.knee_flex_r), true),
        // M5 exact shin-tilt subtraction so toes NEVER plunge `-12°` idle or `-58°` push-off!
        Cc0BoneRole::LFoot => (
            Vec3::ZERO,
            (Quat::from_rotation_x(compute_foot_char_pitch_delta(
                eval.hip_pitch_l,
                eval.knee_flex_l,
                eval.ankle_pitch_l,
            )) * Quat::from_rotation_z(eval.foot_bank_rad))
            .normalize(),
            true,
        ),
        Cc0BoneRole::RFoot => (
            Vec3::ZERO,
            (Quat::from_rotation_x(compute_foot_char_pitch_delta(
                eval.hip_pitch_r,
                eval.knee_flex_r,
                eval.ankle_pitch_r,
            )) * Quat::from_rotation_z(eval.foot_bank_rad))
            .normalize(),
            true,
        ),
        Cc0BoneRole::LToe => (Vec3::ZERO, Quat::from_rotation_x(-eval.mtp_toe_l), true),
        Cc0BoneRole::RToe => (Vec3::ZERO, Quat::from_rotation_x(-eval.mtp_toe_r), true),
        Cc0BoneRole::LUpperArm => {
            if let Some((du, _)) = eval.arm_ik_deltas_l {
                (Vec3::ZERO, du, false)
            } else {
                (
                    Vec3::ZERO,
                    (Quat::from_rotation_z(-eval.arm_adduct_l)
                        * Quat::from_rotation_x(eval.arm_pitch_l)
                        * Quat::from_rotation_y(eval.arm_yaw_l))
                    .normalize(),
                    false,
                )
            }
        }
        Cc0BoneRole::RUpperArm => {
            if let Some((du, _)) = eval.arm_ik_deltas_r {
                (Vec3::ZERO, du, false)
            } else {
                (
                    Vec3::ZERO,
                    (Quat::from_rotation_z(eval.arm_adduct_r)
                        * Quat::from_rotation_x(eval.arm_pitch_r)
                        * Quat::from_rotation_y(eval.arm_yaw_r))
                    .normalize(),
                    false,
                )
            }
        }
        Cc0BoneRole::LForearm => {
            if let Some((_, df)) = eval.arm_ik_deltas_l {
                (Vec3::ZERO, df, false)
            } else {
                (Vec3::ZERO, Quat::from_rotation_x(eval.elbow_flex_l), false)
            }
        }
        Cc0BoneRole::RForearm => {
            if let Some((_, df)) = eval.arm_ik_deltas_r {
                (Vec3::ZERO, df, false)
            } else {
                (Vec3::ZERO, Quat::from_rotation_x(eval.elbow_flex_r), false)
            }
        }
        Cc0BoneRole::LHand => (
            Vec3::ZERO,
            (Quat::from_rotation_z(-eval.wrist_flex_l) * Quat::from_rotation_y(eval.wrist_roll_l))
                .normalize(),
            false,
        ),
        Cc0BoneRole::RHand => (
            Vec3::ZERO,
            (Quat::from_rotation_z(eval.wrist_flex_r) * Quat::from_rotation_y(eval.wrist_roll_r))
                .normalize(),
            false,
        ),
        Cc0BoneRole::LFinger { digit, phalanx } | Cc0BoneRole::RFinger { digit, phalanx } => {
            let is_right = matches!(role, Cc0BoneRole::RFinger { .. });
            let sgn = if is_right { 1.0_f32 } else { -1.0_f32 };
            let base_curl = if is_right {
                eval.finger_curl_r
            } else {
                eval.finger_curl_l
            };
            let splay_cancel = if is_right {
                eval.finger_splay_r
            } else {
                eval.finger_splay_l
            };
            let digit_mult = match digit {
                0 => 0.45,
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
            let curl = (base_curl * digit_mult * phalanx_mult).clamp(0.03, 1.05);
            let adduct_x = if phalanx == 1 {
                match digit {
                    0 => -0.14 * splay_cancel,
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

/// Captures rest bone poses (`rot` + character-space `rest_world_rot`) on spawn and drives
/// `72`-joint / `38`-joint skeletal gait with M1–M6 unified locomotion, character-space conjugate
/// frames, `C^2` Bollo quintic `PostureInertializer`, and zero 7.5 Hz stutter on moving `LOD1` rigs!
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn drive_cc0_skeletal_biomech(
    mut commands: Commands,
    time: Res<Time>,
    expedition: Option<Res<Expedition>>,
    mut frame_tick: Local<u32>,
    mut eval_cache: Local<
        rustc_hash::FxHashMap<
            Entity,
            Option<(
                PrecomputedActorBiomech,
                Option<(
                    Vec3,
                    [Quat; sandbox_world::biomech_v12::POSTURE_INERTIAL_BONE_COUNT],
                )>,
            )>,
        >,
    >,
    mut grounding_cache: Local<(
        u64,
        u32,
        sandbox_world::site_cast_sim::CrowdGroundingScratch,
    )>,
    handoffs: Option<Res<ActiveTwoActorHandoffs>>,
    cameras: Query<&GlobalTransform, With<Camera3d>>,
    parents: Query<&ChildOf>,
    mut actors: Query<
        (
            Entity,
            &SimCastActor,
            &Transform,
            Option<&LivingResidentActorRoot>,
            Option<&Visibility>,
            Has<CrowdCc0ActorTag>,
            Option<&ActorLocomotionState>,
            Option<&SkuGestureOverlay>,
            Option<&mut ActorPostureInertializer>,
        ),
        Without<Cc0BoneRest>,
    >,
    cc0_rigs: Query<(), (With<Cc0ProceduralRig>, Without<PlayerCastActorRoot>)>,
    mut unbound_bones: Query<
        (Entity, &Name, &mut Transform),
        (
            Without<Cc0BoneRest>,
            Without<SimCastActor>,
            Or<(Added<Name>, Added<ChildOf>)>,
        ),
    >,
    mut bones: Query<(Entity, &mut Cc0BoneRest, &mut Transform), Without<SimCastActor>>,
    living: Option<Res<LivingResidentCastBridge>>,
) {
    *frame_tick = frame_tick.wrapping_add(1);
    let tick_n = *frame_tick;

    // Bind newly spawned bones, computing exact character-space `rest_world_rot` for M5 conjugates!
    if !unbound_bones.is_empty() {
        let mut rest_rot_map: HashMap<Entity, Quat> = HashMap::with_capacity(128);
        for (bent, rest, _) in &bones {
            rest_rot_map.insert(bent, rest.rot);
        }
        let mut candidates: Vec<(Entity, Entity, Cc0BoneRole, Quat, Vec3, bool)> = Vec::new();
        for (ent, name, mut tf) in &mut unbound_bones {
            rest_rot_map.insert(ent, tf.rotation);
            if let Some(role) = Cc0BoneRole::from_name(name.as_str())
                && let Some(actor_ent) = find_actor_ancestor_any(ent, &parents, &cc0_rigs)
            {
                let is_lod0 = actors
                    .get(actor_ent)
                    .is_ok_and(|(_, a, _, _, _, _, _, _, _)| a.is_lod0);
                if !is_lod0 && !role.is_lod1_core() {
                    if let Cc0BoneRole::LFinger { digit, phalanx }
                    | Cc0BoneRole::RFinger { digit, phalanx } = role
                    {
                        let sgn = if matches!(role, Cc0BoneRole::RFinger { .. }) {
                            1.0_f32
                        } else {
                            -1.0_f32
                        };
                        let d_m = match digit {
                            0 => 0.45,
                            1 => 0.78,
                            2 => 0.96,
                            3 => 1.12,
                            _ => 1.28,
                        };
                        let p_m = match phalanx {
                            1 => 0.92,
                            2 => 1.10,
                            _ => 0.72,
                        };
                        let curl: f32 = (0.30_f32 * d_m * p_m).clamp(0.03, 1.05);
                        let adduct_x = if phalanx == 1 {
                            match digit {
                                0 => -0.14,
                                1 => -0.16,
                                2 => 0.0,
                                3 => 0.09,
                                _ => 0.18,
                            }
                        } else {
                            0.0
                        };
                        tf.rotation = (tf.rotation
                            * Quat::from_rotation_x(adduct_x)
                            * Quat::from_rotation_z(sgn * curl))
                        .normalize();
                    }
                    continue;
                }
                candidates.push((ent, actor_ent, role, tf.rotation, tf.translation, is_lod0));
            }
        }
        for (ent, actor_ent, role, local_rot, local_pos, _) in candidates {
            let mut chain = [Quat::IDENTITY; 20];
            let mut len = 0usize;
            let mut cur = ent;
            while cur != actor_ent && len < chain.len() {
                if let Some(&r) = rest_rot_map.get(&cur) {
                    chain[len] = r;
                    len += 1;
                }
                let Ok(co) = parents.get(cur) else {
                    break;
                };
                cur = co.parent();
            }
            let mut rest_world_rot = Quat::IDENTITY;
            for r in chain[..len].iter().rev() {
                rest_world_rot = (rest_world_rot * *r).normalize();
            }
            commands.entity(ent).insert(Cc0BoneRest {
                actor_ent,
                role,
                rot: local_rot,
                rest_world_rot,
                pos: local_pos,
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
    let dt = time.delta_secs().clamp(1.0 / 240.0, 0.1);
    let exp_ref = expedition.as_deref();
    if let Some(exp) = exp_ref {
        let key = (exp.world.seed(), exp.world.generation_version());
        if (grounding_cache.0, grounding_cache.1) != key {
            grounding_cache.0 = key.0;
            grounding_cache.1 = key.1;
            grounding_cache.2.clear();
        }
    }
    let mut fitted = rustc_hash::FxHashMap::default();
    let grounding_scratch = &mut grounding_cache.2;
    eval_cache.clear();

    const CORE_24_ROLES: [Cc0BoneRole; 24] = [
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

    let compute_actor_eval =
        |actor: &SimCastActor,
         actor_tf: &Transform,
         res_opt: Option<&LivingResidentActorRoot>,
         loco_opt: Option<&ActorLocomotionState>,
         gesture_opt: Option<&SkuGestureOverlay>,
         grounding_scratch: &mut sandbox_world::site_cast_sim::CrowdGroundingScratch,
         sample_ground: bool|
         -> PrecomputedActorBiomech {
            if !actor.is_lod0 {
                return evaluate_cc0_biomech_lod1_with_state(actor, loco_opt, gesture_opt, t);
            }
            let actor_stable_id = res_opt.map_or(actor.dna.seed, |r| r.0);
            let handoff_reach_w = handoffs
                .as_deref()
                .and_then(|h| h.actor_state(actor_stable_id))
                .map_or(0.0, |(w, _, _)| w);
            let (dy_l, dy_r, foot_pitch, cross_slope) = if sample_ground {
                let (fl, fr) = loco_opt.map_or((0.0, 0.0), |l| {
                    let p =
                        evaluate_unified_locomotion(l, t + actor.phase_offset_s, 1.0, 0.0713, true);
                    (p.foot_fwd[0], p.foot_fwd[1])
                });
                sample_dual_foot_ground_deltas(
                    exp_ref,
                    grounding_scratch,
                    actor_tf.translation,
                    actor.smoothed_yaw_rad,
                    actor.desired_posture,
                    fl,
                    fr,
                )
            } else {
                (0.0, 0.0, [0.0, 0.0], 0.0)
            };
            evaluate_cc0_biomech_pose_with_state(
                actor,
                loco_opt,
                gesture_opt,
                t,
                handoff_reach_w,
                dy_l,
                dy_r,
                foot_pitch,
                cross_slope,
            )
        };

    for (
        actor_ent,
        actor,
        actor_tf,
        res_opt,
        vis_opt,
        is_crowd,
        loco_opt,
        gesture_opt,
        mut inert_opt,
    ) in &mut actors
    {
        if !cc0_rigs.contains(actor_ent) {
            continue;
        }
        if vis_opt == Some(&Visibility::Hidden) {
            eval_cache.insert(actor_ent, None);
            continue;
        }
        // M6: Remove choppy `cadence = 4/8` (`7.5 Hz`) stutter on visible moving `LOD1` rigs!
        // Every visible moving `LOD1` rig updates every frame (`~0.4 µs/actor`, `< 0.10 ms` total).
        let is_moving = actor.move_speed_mps > 0.05 || actor.desired_posture.is_locomotion();
        if let Some(resident) = res_opt
            && let Some(pose) = living.as_deref().and_then(|b| b.contacts.get(&resident.0))
        {
            let jaw = (actor.micro_acting.facs_24[12] * 0.26).clamp(0., 0.32);
            fitted.insert(actor_ent, (pose, jaw));
            continue;
        }
        let cadence = if !is_crowd || actor.is_lod0 || is_moving {
            1_u32
        } else if let Some((cam_pos, cam_fwd)) = cam_pose {
            let to_actor = (actor_tf.translation + Vec3::Y * 1.0) - cam_pos;
            let d2 = to_actor.length_squared();
            let in_frustum = d2 < 16.0 || (to_actor.normalize_or_zero().dot(cam_fwd) >= -0.25);
            if !in_frustum {
                4
            } else if d2 > 34.0 * 34.0 {
                2
            } else {
                1
            }
        } else {
            2
        };
        let active_this_frame =
            cadence <= 1 || ((tick_n.wrapping_add(actor_ent.index_u32())) & (cadence - 1)) == 0;
        let eval = active_this_frame.then(|| {
            let ev = compute_actor_eval(
                actor,
                actor_tf,
                res_opt,
                loco_opt,
                gesture_opt,
                grounding_scratch,
                actor.is_lod0,
            );
            let blended = inert_opt.as_deref_mut().map(|inert| {
                let target_bones: [Quat; 24] =
                    std::array::from_fn(|i| eval_biomech_bone_target(CORE_24_ROLES[i], &ev).1);
                let pid = posture_state_id(ev.posture, ev.gesture_kind, ev.driving);
                inert.evaluate_and_blend(pid, dt, ev.hips_offset, &target_bones)
            });
            (ev, blended)
        });
        eval_cache.insert(actor_ent, eval);
    }

    for (_, mut rest, mut tf) in &mut bones {
        if let Some(&(pose, jaw)) = fitted.get(&rest.actor_ent) {
            let (offset, delta, character_space) =
                crate::explorer_figure::evaluate_player_cc0_bone_char_rot(rest.role, pose, jaw);
            tf.translation = rest.pos + offset;
            tf.rotation = if character_space {
                apply_char_space_bone_delta(rest.rot, rest.rest_world_rot, delta)
            } else {
                (rest.rot * delta).normalize()
            };
            rest.posed_once = true;
            continue;
        }
        let (eval, blended) = match eval_cache.get(&rest.actor_ent).copied() {
            Some(Some(entry)) => entry,
            Some(None) if rest.posed_once => continue,
            _ => {
                let Ok((_, actor, actor_tf, res_opt, _, _, loco_opt, gesture_opt, _)) =
                    actors.get(rest.actor_ent)
                else {
                    continue;
                };
                let ev = compute_actor_eval(
                    actor,
                    actor_tf,
                    res_opt,
                    loco_opt,
                    gesture_opt,
                    grounding_scratch,
                    actor.is_lod0,
                );
                let entry = (ev, None);
                eval_cache.insert(rest.actor_ent, Some(entry));
                entry
            }
        };
        if !rest.posed_once {
            rest.posed_once = true;
        }

        let (mut delta_pos, mut rot, use_conjugate) = eval_biomech_bone_target(rest.role, &eval);
        if let Some((blended_hips, blended_bones)) = blended {
            if rest.role == Cc0BoneRole::Hips {
                delta_pos = blended_hips;
            }
            if let Some(slot) = posture_inertial_slot(rest.role) {
                rot = blended_bones[slot];
            }
        }

        tf.translation = rest.pos + delta_pos;
        tf.rotation = if use_conjugate {
            apply_char_space_bone_delta(rest.rot, rest.rest_world_rot, rot)
        } else {
            (rest.rot * rot).normalize()
        };
    }
}

/// Keeps `OgcClothSimJob::obstacles` synchronized with live animated `LOD0` joint capsules
/// (`GlobalTransform`s for hips, chest, neck, head, arms, thighs, shins) and nearby
/// `FurnAffordanceSDF` obstacles with zero per-frame heap `String` allocations!
fn sync_ogc_cloth_obstacles(
    mut frame_tick: Local<u32>,
    actors: Query<(&SimCastActor, &GlobalTransform)>,
    children_q: Query<&Children>,
    bone_nodes: Query<(&Name, &GlobalTransform), Without<OgcClothSimJob>>,
    mut jobs: Query<&mut OgcClothSimJob>,
) {
    *frame_tick = frame_tick.wrapping_add(1);
    let tick = *frame_tick;

    let bone_slot = |n: &str| -> Option<usize> {
        match n {
            "Hips" => Some(0),
            "Spine1" => Some(1),
            "Spine2" => Some(2),
            "Chest" => Some(3),
            "Neck" => Some(4),
            "Head" => Some(5),
            "L_Thigh" => Some(6),
            "L_Shin" => Some(7),
            "L_Foot" => Some(8),
            "R_Thigh" => Some(9),
            "R_Shin" => Some(10),
            "R_Foot" => Some(11),
            "L_UpperArm" => Some(12),
            "L_Forearm" => Some(13),
            "L_Hand" => Some(14),
            "R_UpperArm" => Some(15),
            "R_Forearm" => Some(16),
            "R_Hand" => Some(17),
            _ => None,
        }
    };

    let mut actor_obs_cache: HashMap<Entity, Vec<OgcCapsuleObstacle>> = HashMap::new();
    let mut stack: Vec<Entity> = Vec::with_capacity(64);

    for mut job in &mut jobs {
        // Stagger per-actor capsule obstacle updates at 30 Hz (zero visible difference on cloth
        // colliders, cuts bone tree traversal CPU in half).
        if !job.obstacles.is_empty() && ((tick.wrapping_add(job.actor_root.index_u32())) & 1) != 0 {
            continue;
        }
        let obs = if let Some(cached) = actor_obs_cache.get(&job.actor_root) {
            cached.clone()
        } else {
            let Ok((actor, gtf)) = actors.get(job.actor_root) else {
                continue;
            };
            let world_from_local = gtf.to_matrix();
            let local_from_world = world_from_local.inverse();

            let mut bone_pos_arr: [Option<Vec3>; 18] = [None; 18];
            stack.clear();
            stack.push(job.actor_root);
            while let Some(cur) = stack.pop() {
                if let Ok((name, b_gtf)) = bone_nodes.get(cur)
                    && let Some(slot) = bone_slot(name.as_str())
                {
                    bone_pos_arr[slot] =
                        Some(local_from_world.transform_point3(b_gtf.translation()));
                }
                if let Ok(children) = children_q.get(cur) {
                    stack.extend(children.iter());
                }
            }

            let mut built = build_live_body_capsules_from_bones(actor.height_scale, |name| {
                bone_slot(name).and_then(|s| bone_pos_arr[s])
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
                let hand_local =
                    bone_pos_arr[17].unwrap_or(Vec3::new(0.16, 0.98 * actor.height_scale, 0.34));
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
                kind: UnifiedPropKind::Briefcase,
                base_rot: rot,
                pendulum: Some(PropPendulum1Dof::briefcase_default()),
                open_ease: 1.0,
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
                kind: UnifiedPropKind::TrekkingPole,
                base_rot: rot,
                pendulum: None,
                open_ease: 1.0,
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
                kind: UnifiedPropKind::EspressoCup,
                base_rot: rot,
                pendulum: None,
                open_ease: 1.0,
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
                kind: UnifiedPropKind::OpenBook,
                base_rot: rot,
                pendulum: None,
                open_ease: 1.0,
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
                kind: UnifiedPropKind::CastIronSkillet,
                base_rot: rot,
                pendulum: None,
                open_ease: 1.0,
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
                kind: UnifiedPropKind::WoodenTastingSpoon,
                base_rot: rot,
                pendulum: None,
                open_ease: 1.0,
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
                kind: UnifiedPropKind::WovenMarketTote,
                base_rot: rot,
                pendulum: Some(PropPendulum1Dof::briefcase_default()),
                open_ease: 1.0,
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
                kind: UnifiedPropKind::BrassLantern,
                base_rot: rot,
                pendulum: Some(PropPendulum1Dof::lantern_default()),
                open_ease: 1.0,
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
                kind: UnifiedPropKind::GlacierCleaver,
                base_rot: rot,
                pendulum: None,
                open_ease: 1.0,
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
                kind: UnifiedPropKind::LuthierViolin,
                base_rot: rot,
                pendulum: None,
                open_ease: 1.0,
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

fn spawn_broom_mop_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    p: &HeldPropAssets,
    labor: &LaborPropMeshes,
) {
    let base_rot = hand_socket_rotation(
        Vec3::new(0.253, -0.447, 0.858),
        Vec3::new(-0.028, 0.883, 0.468),
    );
    let rot = base_rot * Quat::from_rotation_x(0.22);
    let root = commands
        .spawn((
            Name::new("HeldProp_BroomMop"),
            ActorHandPropSocket {
                actor_ent,
                kind: UnifiedPropKind::BroomMop,
                base_rot: rot,
                pendulum: None,
                open_ease: 1.0,
            },
            Transform::from_translation(Vec3::new(0.0, 0.055, 0.0)).with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    for (mesh, mat, offset) in [
        (
            labor.broom_handle.clone(),
            p.mat_olivewood.clone(),
            Vec3::new(0.0, -0.34, 0.0),
        ),
        (
            labor.broom_cap.clone(),
            p.mat_brass.clone(),
            Vec3::new(0.0, -0.95, 0.0),
        ),
        (
            labor.broom_bristles.clone(),
            p.mat_wicker_tote.clone(),
            Vec3::new(0.0, -1.025, 0.0),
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

fn spawn_medical_clipboard_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    p: &HeldPropAssets,
    labor: &LaborPropMeshes,
) {
    let base_rot = hand_socket_rotation(
        Vec3::new(0.191, 0.322, 0.927),
        Vec3::new(0.076, 0.937, -0.341),
    );
    let rot = base_rot * Quat::from_rotation_x(-0.46);
    let root = commands
        .spawn((
            Name::new("HeldProp_MedicalClipboard"),
            ActorHandPropSocket {
                actor_ent,
                kind: UnifiedPropKind::MedicalClipboard,
                base_rot: rot,
                pendulum: None,
                open_ease: 1.0,
            },
            Transform::from_translation(
                Vec3::new(0.0, 0.052, 0.0) + rot * Vec3::new(-0.06, 0.025, 0.05),
            )
            .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    for (mesh, mat, offset) in [
        (
            labor.clipboard_board.clone(),
            p.mat_aluminum.clone(),
            Vec3::ZERO,
        ),
        (
            labor.clipboard_paper.clone(),
            p.mat_pages.clone(),
            Vec3::new(0.0, 0.008, -0.01),
        ),
        (
            labor.clipboard_clip.clone(),
            p.mat_brass.clone(),
            Vec3::new(0.0, 0.014, 0.12),
        ),
        (
            labor.cross_h.clone(),
            p.mat_produce_red.clone(),
            Vec3::new(0.0, 0.013, 0.02),
        ),
        (
            labor.cross_v.clone(),
            p.mat_produce_red.clone(),
            Vec3::new(0.0, 0.013, 0.02),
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

fn spawn_utility_wrench_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    p: &HeldPropAssets,
    labor: &LaborPropMeshes,
) {
    let rot = hand_socket_rotation(
        Vec3::new(0.152, -0.766, 0.624),
        Vec3::new(0.320, 0.636, 0.702),
    );
    let root = commands
        .spawn((
            Name::new("HeldProp_UtilityWrench"),
            ActorHandPropSocket {
                actor_ent,
                kind: UnifiedPropKind::UtilityWrench,
                base_rot: rot,
                pendulum: None,
                open_ease: 1.0,
            },
            Transform::from_translation(
                Vec3::new(0.0, 0.052, 0.0) + rot * Vec3::new(-0.01, 0.012, 0.04),
            )
            .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    for (mesh, mat, offset) in [
        (
            labor.wrench_shaft.clone(),
            p.mat_aluminum.clone(),
            Vec3::new(0.0, 0.0, 0.08),
        ),
        (
            labor.wrench_jaw.clone(),
            p.mat_cast_iron.clone(),
            Vec3::new(0.0, 0.0, 0.22),
        ),
        (
            p.case_clasp.clone(),
            p.mat_brass.clone(),
            Vec3::new(0.0, 0.0, 0.17),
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

fn spawn_supply_crate_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    p: &HeldPropAssets,
    labor: &LaborPropMeshes,
) {
    let rot = hand_socket_rotation(
        Vec3::new(0.221, -0.827, 0.517),
        Vec3::new(0.340, 0.562, 0.754),
    );
    let root = commands
        .spawn((
            Name::new("HeldProp_SupplyCrate"),
            ActorHandPropSocket {
                actor_ent,
                kind: UnifiedPropKind::SupplyCrate,
                base_rot: rot,
                pendulum: None,
                open_ease: 1.0,
            },
            Transform::from_translation(
                Vec3::new(0.0, 0.055, 0.0) + rot * Vec3::new(-0.04, 0.03, 0.12),
            )
            .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    for (mesh, mat, offset) in [
        (
            labor.crate_body.clone(),
            p.mat_olivewood.clone(),
            Vec3::ZERO,
        ),
        (
            labor.crate_band.clone(),
            p.mat_cast_iron.clone(),
            Vec3::new(0.0, 0.06, 0.0),
        ),
        (
            labor.crate_band.clone(),
            p.mat_cast_iron.clone(),
            Vec3::new(0.0, -0.06, 0.0),
        ),
        (
            labor.crate_label.clone(),
            p.mat_pages.clone(),
            Vec3::new(0.0, 0.104, 0.0),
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

fn spawn_umbrella_canopy_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    dna: ResidentDNA,
    p: &HeldPropAssets,
    labor: &LaborPropMeshes,
) {
    let base_rot = hand_socket_rotation(
        Vec3::new(0.253, -0.447, 0.858),
        Vec3::new(-0.028, 0.883, 0.468),
    );
    let rot = base_rot * Quat::from_rotation_x(-0.08);
    let root = commands
        .spawn((
            Name::new("HeldProp_UmbrellaCanopy"),
            ActorHandPropSocket {
                actor_ent,
                kind: UnifiedPropKind::UmbrellaCanopy,
                base_rot: rot,
                pendulum: None,
                open_ease: 0.0,
            },
            Transform::from_translation(Vec3::new(0.045, 0.065, 0.045))
                .with_rotation(rot)
                .with_scale(Vec3::splat(0.001)),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    let canopy_mat = labor.umbrella_canopy_mats.as_ref().map_or_else(
        || p.mat_book_cover.clone(),
        |mats| mats[umbrella_canopy_swatch_idx(dna)].clone(),
    );
    for (mesh, mat, offset) in [
        (
            labor.umbrella_handle.clone(),
            p.mat_olivewood.clone(),
            Vec3::new(0.0, 0.0, 0.0),
        ),
        (
            labor.umbrella_shaft.clone(),
            p.mat_aluminum.clone(),
            Vec3::new(0.0, UMBRELLA_SHAFT_CENTER_OFFSET_Y_M, 0.0),
        ),
        (
            labor.umbrella_canopy.clone(),
            canopy_mat,
            Vec3::new(0.0, UMBRELLA_CANOPY_RIM_OFFSET_Y_M, 0.0),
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

fn spawn_beverage_bottle_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    p: &HeldPropAssets,
    labor: &LaborPropMeshes,
) {
    let rot = hand_socket_rotation(
        Vec3::new(-0.057, 0.187, 0.981),
        Vec3::new(-0.550, 0.814, -0.187),
    );
    let root = commands
        .spawn((
            Name::new("HeldProp_BeverageBottle"),
            ActorHandPropSocket {
                actor_ent,
                kind: UnifiedPropKind::BeverageBottle,
                base_rot: rot,
                pendulum: None,
                open_ease: 1.0,
            },
            Transform::from_translation(
                Vec3::new(0.0, 0.050, 0.0) + rot * Vec3::new(0.012, 0.020, 0.018),
            )
            .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    for (mesh, mat, offset) in [
        (
            labor.bottle_body.clone(),
            p.mat_produce_herb.clone(),
            Vec3::new(0.0, 0.020, 0.0),
        ),
        (
            labor.bottle_neck.clone(),
            p.mat_pages.clone(),
            Vec3::new(0.0, 0.135, 0.0),
        ),
        (
            labor.bottle_cap.clone(),
            p.mat_aluminum.clone(),
            Vec3::new(0.0, 0.180, 0.0),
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

fn spawn_flower_bouquet_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    p: &HeldPropAssets,
    labor: &LaborPropMeshes,
) {
    let base_rot = hand_socket_rotation(
        Vec3::new(0.191, 0.322, 0.927),
        Vec3::new(0.076, 0.937, -0.341),
    );
    let rot = base_rot * Quat::from_rotation_x(-0.24);
    let root = commands
        .spawn((
            Name::new("HeldProp_FlowerBouquet"),
            ActorHandPropSocket {
                actor_ent,
                kind: UnifiedPropKind::FlowerBouquet,
                base_rot: rot,
                pendulum: None,
                open_ease: 1.0,
            },
            Transform::from_translation(
                Vec3::new(0.0, 0.052, 0.0) + rot * Vec3::new(-0.02, 0.025, 0.03),
            )
            .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    let parts = [
        (
            labor.bouquet_wrap.clone(),
            p.mat_wicker_tote.clone(),
            Vec3::new(0.0, 0.02, 0.0),
            Quat::IDENTITY,
        ),
        (
            labor.bouquet_stem.clone(),
            p.mat_produce_herb.clone(),
            Vec3::new(-0.014, 0.07, 0.010),
            Quat::from_rotation_z(0.14),
        ),
        (
            labor.bouquet_stem.clone(),
            p.mat_produce_herb.clone(),
            Vec3::new(0.015, 0.07, -0.008),
            Quat::from_rotation_z(-0.14),
        ),
        (
            labor.bouquet_stem.clone(),
            p.mat_produce_herb.clone(),
            Vec3::new(0.0, 0.08, -0.014),
            Quat::from_rotation_x(-0.12),
        ),
        (
            labor.bouquet_bud.clone(),
            p.mat_produce_red.clone(),
            Vec3::new(-0.032, 0.185, 0.020),
            Quat::IDENTITY,
        ),
        (
            labor.bouquet_bud.clone(),
            p.mat_baguette.clone(),
            Vec3::new(0.030, 0.182, -0.012),
            Quat::IDENTITY,
        ),
        (
            labor.bouquet_bud.clone(),
            p.mat_pages.clone(),
            Vec3::new(0.002, 0.205, 0.004),
            Quat::IDENTITY,
        ),
        (
            labor.bouquet_bud.clone(),
            p.mat_produce_red.clone(),
            Vec3::new(0.020, 0.172, 0.028),
            Quat::IDENTITY,
        ),
        (
            labor.bouquet_bud.clone(),
            p.mat_pages.clone(),
            Vec3::new(-0.022, 0.174, -0.024),
            Quat::IDENTITY,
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

fn spawn_medicine_pack_bottle_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    p: &HeldPropAssets,
    labor: &LaborPropMeshes,
) {
    let rot = hand_socket_rotation(
        Vec3::new(-0.057, 0.187, 0.981),
        Vec3::new(-0.550, 0.814, -0.187),
    );
    let root = commands
        .spawn((
            Name::new("HeldProp_MedicinePackBottle"),
            ActorHandPropSocket {
                actor_ent,
                kind: UnifiedPropKind::MedicinePackBottle,
                base_rot: rot,
                pendulum: None,
                open_ease: 1.0,
            },
            Transform::from_translation(
                Vec3::new(0.0, 0.050, 0.0) + rot * Vec3::new(0.010, 0.020, 0.015),
            )
            .with_rotation(rot),
            Visibility::Hidden,
            ChildOf(hand_ent),
        ))
        .id();
    for (mesh, mat, offset) in [
        (
            labor.med_box.clone(),
            p.mat_pages.clone(),
            Vec3::new(-0.020, 0.015, 0.0),
        ),
        (
            labor.cross_h.clone(),
            p.mat_produce_red.clone(),
            Vec3::new(-0.020, 0.015, 0.022),
        ),
        (
            labor.cross_v.clone(),
            p.mat_produce_red.clone(),
            Vec3::new(-0.020, 0.015, 0.022),
        ),
        (
            labor.med_vial.clone(),
            p.mat_lantern_glow.clone(),
            Vec3::new(0.042, 0.020, 0.0),
        ),
        (
            labor.med_cap.clone(),
            p.mat_aluminum.clone(),
            Vec3::new(0.042, 0.060, 0.0),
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
    actors: Query<(
        &SimCastActor,
        Has<CrowdCc0ActorTag>,
        Option<&ActorLaborContext>,
        Option<&SkuGestureOverlay>,
        Has<PlayerCastActorRoot>,
    )>,
    unattached_hands: Query<
        (Entity, &Name),
        (
            Without<ActorHandPropsAttached>,
            Without<Cc0HandSocketCandidate>,
            Or<(Added<Name>, Added<ChildOf>)>,
        ),
    >,
    mut lazy_hands: Query<(Entity, &mut Cc0HandSocketCandidate)>,
    bone_transforms: Query<&Transform, Without<ActorHandPropSocket>>,
    mut sockets: Query<(
        &mut ActorHandPropSocket,
        &mut Transform,
        &mut Visibility,
        &ChildOf,
    )>,
) {
    let Some(assets) = assets.as_deref() else {
        return;
    };
    let labor_meshes = assets.labor_props.as_ref();
    for (hand_ent, name) in &unattached_hands {
        let bone_name = name.as_str();
        if bone_name != "R_Hand" && bone_name != "L_Hand" {
            continue;
        }
        let mut cur = hand_ent;
        let mut found_actor = None;
        for _ in 0..20 {
            if let Ok((a, is_crowd, labor_ctx, gesture_opt, is_player)) = actors.get(cur) {
                found_actor = Some((
                    cur,
                    a.dna,
                    a.is_lod0,
                    is_crowd,
                    is_player,
                    resolve_actor_unified_prop_kind(a, labor_ctx, gesture_opt, is_player),
                ));
                break;
            }
            let Ok(co) = parents.get(cur) else { break };
            cur = co.parent();
        }
        let Some((actor_ent, actor_dna, is_lod0, is_crowd, is_player, desired_kind)) = found_actor
        else {
            continue;
        };
        let is_right = bone_name == "R_Hand";

        // Wave 7 Track 6 (`#558`/`#660`): Protagonist and NPCs share ONE unified lazy
        // `Cc0HandSocketCandidate` (`spawned_mask: u64`) pipeline — no `if player.contains` skip!
        if is_player || !is_lod0 {
            let mut mask = 0u64;
            if let Some(kind) = desired_kind
                && spawn_single_lazy_hand_prop(
                    &mut commands,
                    hand_ent,
                    actor_ent,
                    actor_dna,
                    is_right,
                    kind,
                    &assets.props,
                    labor_meshes,
                )
            {
                mask |= kind.bit();
            }
            let mut entity = commands.entity(hand_ent);
            entity.insert(Cc0HandSocketCandidate {
                actor_ent,
                is_right,
                spawned_mask: mask,
            });
            if is_player {
                entity.insert(ActorHandPropsAttached);
                if !is_right {
                    entity.insert(shop_performance::bag::Wrist(actor_ent));
                }
            }
            continue;
        }

        let _ = is_crowd;
        let mut mask = 0u64;
        if is_right {
            spawn_briefcase_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            spawn_trekking_pole_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            spawn_espresso_cup_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            spawn_cast_iron_skillet_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            spawn_woven_market_tote_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            spawn_brass_lantern_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            spawn_glacier_cleaver_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            mask |= UnifiedPropKind::Briefcase.bit()
                | UnifiedPropKind::TrekkingPole.bit()
                | UnifiedPropKind::EspressoCup.bit()
                | UnifiedPropKind::CastIronSkillet.bit()
                | UnifiedPropKind::WovenMarketTote.bit()
                | UnifiedPropKind::BrassLantern.bit()
                | UnifiedPropKind::GlacierCleaver.bit();
        } else {
            spawn_open_book_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            spawn_wooden_tasting_spoon_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            spawn_luthier_violin_prop(&mut commands, hand_ent, actor_ent, &assets.props);
            mask |= UnifiedPropKind::OpenBook.bit()
                | UnifiedPropKind::WoodenTastingSpoon.bit()
                | UnifiedPropKind::LuthierViolin.bit();
        }
        // Keep `ActorHandPropsAttached` for `shop_performance.rs`, while also attaching
        // `Cc0HandSocketCandidate` so Wave 6 labor props + Wave 7 `#660` zero-VRAM SKU props
        // (`UmbrellaCanopy`, `BeverageBottle`, `FlowerBouquet`, `MedicinePackBottle`) spawn
        // LAZILY on `LOD0` as well (`0` idle overhead)!
        if let Some(kind) = desired_kind
            && (mask & kind.bit()) == 0
            && spawn_single_lazy_hand_prop(
                &mut commands,
                hand_ent,
                actor_ent,
                actor_dna,
                is_right,
                kind,
                &assets.props,
                labor_meshes,
            )
        {
            mask |= kind.bit();
        }
        commands.entity(hand_ent).insert((
            ActorHandPropsAttached,
            Cc0HandSocketCandidate {
                actor_ent,
                is_right,
                spawned_mask: mask,
            },
        ));
    }

    // Lazily materialize each requested hand prop on Protagonist / `LOD0` / `LOD1` / `LOD2`
    // hand candidates the first frame its actor actually requests it!
    for (hand_ent, mut cand) in &mut lazy_hands {
        let Ok((actor, _, labor_ctx, gesture_opt, is_player)) = actors.get(cand.actor_ent) else {
            continue;
        };
        let Some(kind) = resolve_actor_unified_prop_kind(actor, labor_ctx, gesture_opt, is_player)
        else {
            continue;
        };
        let bit = kind.bit();
        if (cand.spawned_mask & bit) != 0 {
            continue;
        }
        if spawn_single_lazy_hand_prop(
            &mut commands,
            hand_ent,
            cand.actor_ent,
            actor.dna,
            cand.is_right,
            kind,
            &assets.props,
            labor_meshes,
        ) {
            cand.spawned_mask |= bit;
        }
    }

    let dt = time.delta_secs().clamp(1.0 / 240.0, 0.05);
    let t = time.elapsed_secs();
    for (mut socket, mut tf, mut vis, socket_parent) in &mut sockets {
        let actor_entry = actors.get(socket.actor_ent).ok();
        let actor_opt = actor_entry.map(|(a, _, _, _, _)| a);
        let desired = actor_entry.and_then(|(a, _, ctx, gesture_opt, is_player)| {
            resolve_actor_unified_prop_kind(a, ctx, gesture_opt, is_player)
        });
        let target_vis = if desired == Some(socket.kind) {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        vis.set_if_neq(target_vis);

        if socket.kind == UnifiedPropKind::UmbrellaCanopy {
            if target_vis == Visibility::Visible {
                socket.open_ease = (socket.open_ease + dt / 0.28).clamp(0.0, 1.0);
                let u = socket.open_ease;
                let smooth = u * u * (3.0 - 2.0 * u);
                tf.scale = Vec3::splat(0.001 + 0.999 * smooth);

                // Keep held umbrella cleanly upright (`<= 12°` natural forward tilt) in actor space
                // by compensating the live `R_Hand` bone chain rotation each frame so the handle
                // stays locked in the palm while the canopy floats clear above the hair crown.
                let mut chain = [Quat::IDENTITY; 16];
                let mut len = 0usize;
                let mut cur = socket_parent.parent();
                let mut reached_actor = false;
                while len < chain.len() {
                    if cur == socket.actor_ent {
                        reached_actor = true;
                        break;
                    }
                    if let Ok(btf) = bone_transforms.get(cur) {
                        chain[len] = btf.rotation;
                        len += 1;
                    }
                    let Ok(co) = parents.get(cur) else { break };
                    cur = co.parent();
                }
                if reached_actor {
                    let mut hand_actor_rot = Quat::IDENTITY;
                    for r in chain[..len].iter().rev() {
                        hand_actor_rot = (hand_actor_rot * *r).normalize();
                    }
                    tf.rotation = compute_upright_umbrella_hand_local_rot(hand_actor_rot);
                }
            } else {
                socket.open_ease = 0.0;
                tf.scale = Vec3::splat(0.001);
            }
        }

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

#[allow(clippy::too_many_arguments)]
fn spawn_single_lazy_hand_prop(
    commands: &mut Commands,
    hand_ent: Entity,
    actor_ent: Entity,
    dna: ResidentDNA,
    is_right: bool,
    kind: UnifiedPropKind,
    p: &HeldPropAssets,
    labor: Option<&LaborPropMeshes>,
) -> bool {
    let kind = canonical_unified_hand_prop(kind);
    if is_right {
        match kind {
            UnifiedPropKind::Briefcase => {
                spawn_briefcase_prop(commands, hand_ent, actor_ent, p);
                true
            }
            UnifiedPropKind::TrekkingPole => {
                spawn_trekking_pole_prop(commands, hand_ent, actor_ent, p);
                true
            }
            UnifiedPropKind::EspressoCup => {
                spawn_espresso_cup_prop(commands, hand_ent, actor_ent, p);
                true
            }
            UnifiedPropKind::CastIronSkillet => {
                spawn_cast_iron_skillet_prop(commands, hand_ent, actor_ent, p);
                true
            }
            UnifiedPropKind::WovenMarketTote => {
                spawn_woven_market_tote_prop(commands, hand_ent, actor_ent, p);
                true
            }
            UnifiedPropKind::BrassLantern => {
                spawn_brass_lantern_prop(commands, hand_ent, actor_ent, p);
                true
            }
            UnifiedPropKind::GlacierCleaver => {
                spawn_glacier_cleaver_prop(commands, hand_ent, actor_ent, p);
                true
            }
            UnifiedPropKind::BroomMop => {
                if let Some(lm) = labor {
                    spawn_broom_mop_prop(commands, hand_ent, actor_ent, p, lm);
                    true
                } else {
                    false
                }
            }
            UnifiedPropKind::UtilityWrench => {
                if let Some(lm) = labor {
                    spawn_utility_wrench_prop(commands, hand_ent, actor_ent, p, lm);
                    true
                } else {
                    false
                }
            }
            UnifiedPropKind::SupplyCrate => {
                if let Some(lm) = labor {
                    spawn_supply_crate_prop(commands, hand_ent, actor_ent, p, lm);
                    true
                } else {
                    false
                }
            }
            UnifiedPropKind::UmbrellaCanopy => {
                if let Some(lm) = labor {
                    spawn_umbrella_canopy_prop(commands, hand_ent, actor_ent, dna, p, lm);
                    true
                } else {
                    false
                }
            }
            UnifiedPropKind::BeverageBottle => {
                if let Some(lm) = labor {
                    spawn_beverage_bottle_prop(commands, hand_ent, actor_ent, p, lm);
                    true
                } else {
                    false
                }
            }
            UnifiedPropKind::MedicinePackBottle => {
                if let Some(lm) = labor {
                    spawn_medicine_pack_bottle_prop(commands, hand_ent, actor_ent, p, lm);
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    } else {
        match kind {
            UnifiedPropKind::OpenBook => {
                spawn_open_book_prop(commands, hand_ent, actor_ent, p);
                true
            }
            UnifiedPropKind::WoodenTastingSpoon => {
                spawn_wooden_tasting_spoon_prop(commands, hand_ent, actor_ent, p);
                true
            }
            UnifiedPropKind::LuthierViolin => {
                spawn_luthier_violin_prop(commands, hand_ent, actor_ent, p);
                true
            }
            UnifiedPropKind::MedicalClipboard => {
                if let Some(lm) = labor {
                    spawn_medical_clipboard_prop(commands, hand_ent, actor_ent, p, lm);
                    true
                } else {
                    false
                }
            }
            UnifiedPropKind::FlowerBouquet => {
                if let Some(lm) = labor {
                    spawn_flower_bouquet_prop(commands, hand_ent, actor_ent, p, lm);
                    true
                } else {
                    false
                }
            }
            _ => false,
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

/// Attach lightweight [`ActorFootwearAttached`] contact anchors onto canonical CC0 `L_Foot` /
/// `R_Foot` bones so `shop_contact::ground` renders grounded contact penumbras without spawning
/// legacy bolt-on rigid `FootwearV12_*` shoe parts (CC0 footwear is skinned via modular wardrobe!).
#[allow(clippy::type_complexity)]
fn sync_actor_footwear_v12(
    mut commands: Commands,
    parents: Query<&ChildOf>,
    actors: Query<&SimCastActor>,
    unattached_feet: Query<
        (Entity, &Name),
        (
            Without<ActorFootwearAttached>,
            Or<(Added<Name>, Added<ChildOf>)>,
        ),
    >,
) {
    for (foot_ent, name) in &unattached_feet {
        let bone_name = name.as_str();
        if bone_name != "L_Foot" && bone_name != "R_Foot" {
            continue;
        }
        let Some(actor_ent) = find_actor_ancestor(foot_ent, &parents, &actors) else {
            continue;
        };
        commands.entity(foot_ent).insert(ActorFootwearAttached {
            owner: actor_ent,
            contact: None,
        });
    }
}

/// Bound to canonical CC0 v3 gaze chains (`Neck`/`Neck1` -> `Head` -> `L_Eye` / `R_Eye`).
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
        let Ok(parent_name) = names.get(parent.parent()) else {
            continue;
        };
        let Some(kind) =
            crate::character_gaze::classify_gaze_joint(name.as_str(), parent_name.as_str())
        else {
            continue;
        };
        let Some(actor_ent) = find_actor_ancestor(ent, &parents, &actors) else {
            continue;
        };
        let is_eye = kind == crate::character_gaze::GazeJointKind::Eye;
        commands.entity(ent).insert(ActorHeadGazeBound {
            actor_ent,
            is_eye,
            base_translation: tf.translation,
            last_written_translation: tf.translation,
            center_in_joint: if is_eye {
                crate::character_gaze::eye_center_local(tf.translation)
            } else {
                Vec3::ZERO
            },
            base_rot: tf.rotation,
            last_written_rot: tf.rotation,
            angles: Vec2::ZERO,
        });
    }
    // `drive_cc0_skeletal_biomech` (or `explorer_figure`) has already sampled this frame. Carry
    // the last unmodified rotation when joints hold steady so overlays never accumulate drift.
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
        app.allow_ambiguous_component::<SimCastActor>()
            .allow_ambiguous_component::<ActorSimLink>()
            .allow_ambiguous_component::<Cc0UnifiedActorRig>()
            .allow_ambiguous_component::<ActorLocomotionState>()
            .allow_ambiguous_component::<SkuGestureOverlay>()
            .allow_ambiguous_component::<ActorPostureInertializer>()
            .allow_ambiguous_resource::<SkuGestureOverlayQueue>()
            .add_message::<crate::home_activity::PlayerFixtureAnimEvent>()
            .init_resource::<SkuGestureOverlayQueue>()
            .init_resource::<LivingResidentCastBridge>()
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
                    init_character_cast_assets.after(CharacterRegistryStartupSet),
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
                    step_unified_actor_locomotion_and_gestures,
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
                    drive_cc0_skeletal_biomech,
                    sync_living_character_head_gaze,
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
    use bevy::mesh::PrimitiveTopology;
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
                pose_hint: Cc0PoseHint::None,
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
                wardrobe_override: None,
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
    fn wave5b_canonical_registry_delegation_wardrobe_lods_patients_beds_and_cc0_gaze() {
        use bevy::asset::AssetPlugin;
        use bevy::ecs::system::RunSystemOnce;
        use bevy::time::TimeUpdateStrategy;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .insert_resource(TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f32(1.0 / 30.0),
            ))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Image>()
            .init_asset::<AnimationGraph>()
            .init_asset::<AnimationClip>()
            .init_asset::<WorldAsset>()
            .init_resource::<LivingResidentCastBridge>()
            .init_resource::<SocialActingBridge>()
            .add_plugins(CharacterRegistryPlugin)
            .add_systems(
                Startup,
                init_character_cast_assets.after(CharacterRegistryStartupSet),
            )
            .add_systems(
                Update,
                (sync_living_resident_actors, sync_living_character_head_gaze).chain(),
            );
        app.update();

        // 1. CharacterCastAssets delegates 1:1 to CharacterAssetRegistry with distinct LOD0/LOD1 wardrobes.
        let (reg_lod0, reg_lod1, cast_lod0, cast_lod1) = {
            let reg = app
                .world()
                .get_resource::<CharacterAssetRegistry>()
                .expect("CharacterAssetRegistry loaded");
            let cast = app
                .world()
                .get_resource::<CharacterCastAssets>()
                .expect("CharacterCastAssets delegated");
            (
                resolve_wardrobe_lod_handles(reg, Cc0BodyLod::Lod0)[0].id(),
                resolve_wardrobe_lod_handles(reg, Cc0BodyLod::Lod1)[0].id(),
                cast.wardrobe_handles_for_lod(Cc0RigLod::Lod0)[0].id(),
                cast.wardrobe_handles_for_lod(Cc0RigLod::Lod1)[0].id(),
            )
        };
        assert_eq!(reg_lod0, cast_lod0);
        assert_eq!(reg_lod1, cast_lod1);
        assert_ne!(
            cast_lod0, cast_lod1,
            "LOD0 (72j) and LOD1/LOD2 (38j) wardrobe handles must be distinct"
        );

        // 2. Living resident bridge spawns hospital patients (with PatientFigure + clinical gown)
        //    and bed-resting residents (SupineBed with exact mattress world_pos & yaw verbatim).
        let patient_dna = ResidentDNA::from_stable_id(9_001, 44, Temperament::Steady);
        let sleeper_dna = ResidentDNA::from_stable_id(9_002, 29, Temperament::Easygoing);
        let bed_pos = Vec3::new(4.25, 0.44, -2.15);
        let bed_yaw = std::f32::consts::FRAC_PI_2;
        {
            let mut bridge = app.world_mut().resource_mut::<LivingResidentCastBridge>();
            bridge.active = true;
            bridge.residents = vec![
                ObservedLivingResident {
                    resident_id: 9_001,
                    dna: patient_dna,
                    posture: ActorPosture::IdleRelaxed,
                    held_prop: ActorHeldProp::None,
                    carrying_item: None,
                    sleeping: false,
                    is_patient: true,
                    current_atomic: 0,
                    work_role_code: 0,
                    world_pos: Vec3::new(1.0, 0.0, 1.0),
                    yaw_rad: 0.0,
                    phase_offset_s: 0.1,
                    visible: true,
                    working: false,
                    seat_affordance: None,
                    nearby_furn_sdfs: Vec::new(),
                    wardrobe_override: None,
                },
                ObservedLivingResident {
                    resident_id: 9_002,
                    dna: sleeper_dna,
                    posture: ActorPosture::SupineBed,
                    held_prop: ActorHeldProp::None,
                    carrying_item: None,
                    sleeping: true,
                    is_patient: false,
                    current_atomic: 0,
                    work_role_code: 0,
                    world_pos: bed_pos,
                    yaw_rad: bed_yaw,
                    phase_offset_s: 0.2,
                    visible: true,
                    working: false,
                    seat_affordance: None,
                    nearby_furn_sdfs: Vec::new(),
                    wardrobe_override: None,
                },
            ];
        }
        app.update();

        let mut patient_ent = None;
        let mut sleeper_ent = None;
        let mut q = app.world_mut().query::<(
            Entity,
            &LivingResidentActorRoot,
            &SimCastActor,
            &Transform,
            Has<Cc0ProceduralRig>,
            Has<crate::assembly_view::inhabited::PatientFigure>,
        )>();
        for (ent, root, actor, tf, has_cc0, has_patient) in q.iter(app.world()) {
            assert!(
                has_cc0,
                "living resident must spawn with canonical Cc0ProceduralRig"
            );
            if root.0 == 9_001 {
                patient_ent = Some(ent);
                assert!(has_patient, "hospital patient must carry PatientFigure");
                let gown = actor
                    .wardrobe_override
                    .as_ref()
                    .expect("patient clinical gown override");
                assert_eq!(gown.outer_layer_mesh_idx, Some(32));
            } else if root.0 == 9_002 {
                sleeper_ent = Some(ent);
                assert!(!has_patient);
                assert_eq!(actor.desired_posture, ActorPosture::SupineBed);
                assert!(
                    tf.translation.distance(bed_pos) < 1e-5,
                    "SupineBed must preserve exact mattress world_pos verbatim"
                );
                assert!((actor.smoothed_yaw_rad - bed_yaw).abs() < 1e-5);
            }
        }
        assert!(patient_ent.is_some() && sleeper_ent.is_some());

        // 3. Canonical CC0 gaze binds directly onto `Cc0ProceduralRig` Neck1 -> Head -> L_Eye/R_Eye.
        let gaze_actor = patient_ent.expect("patient actor entity");
        let neck1 = app
            .world_mut()
            .spawn((
                Name::new("Neck1"),
                Transform::default(),
                ChildOf(gaze_actor),
            ))
            .id();
        let head = app
            .world_mut()
            .spawn((Name::new("Head"), Transform::default(), ChildOf(neck1)))
            .id();
        let eye_rest = Quat::from_xyzw(0.0, 0.6995554, 0.7145784, 0.0).normalize();
        let l_eye = app
            .world_mut()
            .spawn((
                Name::new("L_Eye"),
                Transform::from_xyz(0.030445, 0.033045, 0.087581).with_rotation(eye_rest),
                ChildOf(head),
            ))
            .id();
        app.world_mut()
            .resource_mut::<SocialActingBridge>()
            .attention
            .insert(
                gaze_actor,
                crate::character_gaze::Attention {
                    head: Vec2::new(0.22, 0.06),
                    eyes: Vec2::new(0.18, 0.04),
                },
            );
        app.update();
        app.update();

        let head_bound = app
            .world()
            .get::<ActorHeadGazeBound>(head)
            .expect("CC0 Head must bind ActorHeadGazeBound");
        assert_eq!(head_bound.actor_ent, gaze_actor);
        assert!(!head_bound.is_eye);
        let eye_bound = app
            .world()
            .get::<ActorHeadGazeBound>(l_eye)
            .expect("CC0 L_Eye must bind ActorHeadGazeBound");
        assert_eq!(eye_bound.actor_ent, gaze_actor);
        assert!(eye_bound.is_eye);
        let eye_tf = app.world().get::<Transform>(l_eye).expect("eye transform");
        assert_ne!(
            eye_tf.rotation, eye_rest,
            "CC0 L_Eye must rotate toward social attention target"
        );

        // Pull the camera back. Nearby fitted residents still need the
        // finger joints for their contacts, including on a new spawn.
        app.world_mut()
            .spawn((Camera3d::default(), Transform::from_xyz(0., 32., 0.)));
        let on_floor = |app: &mut App| {
            let w = app.world_mut();
            let mut q = w.query::<(&LivingResidentActorRoot, Has<Cc0Lod0Rig>)>();
            let mut rows = q.iter(w).map(|(r, high)| (r.0, high)).collect::<Vec<_>>();
            rows.sort_unstable();
            rows
        };
        app.update();
        assert_eq!(on_floor(&mut app), [(9001, false), (9002, false)]);
        app.world_mut()
            .resource_mut::<LivingResidentCastBridge>()
            .contacts
            .insert(9001, crate::explorer_figure::PlayerCc0Pose::default());
        for _ in 0..3 {
            app.update();
            assert_eq!(on_floor(&mut app), [(9001, true), (9002, false)]);
        }
        app.world_mut()
            .resource_mut::<LivingResidentCastBridge>()
            .contacts
            .clear();
        app.update();
        assert_eq!(on_floor(&mut app), [(9001, false), (9002, false)]);

        // 4. `spawn_canonical_cc0_actor`, `rebind_canonical_cc0_wardrobe` & `Cc0PoseHint` biomech.
        let driver_dna = ResidentDNA::from_stable_id(9_003, 38, Temperament::Industrious);
        let driver_ent = {
            let spec = Cc0ActorSpawnSpec::new(
                "bus_driver_0",
                driver_dna,
                Cc0BodyLod::Lod1,
                Vec3::new(10.0, 0.0, 5.0),
                0.5,
            )
            .with_pickable_id(9_003)
            .with_posture(ActorPosture::SitTable)
            .with_pose_hint(Cc0PoseHint::DriveVehicle);
            let reg = app
                .world_mut()
                .remove_resource::<CharacterAssetRegistry>()
                .expect("registry");
            let id = {
                let mut cmd = app.world_mut().commands();
                spawn_canonical_cc0_actor(&mut cmd, &reg, spec)
            };
            app.world_mut().insert_resource(reg);
            app.world_mut().flush();
            id
        };
        let old_garment = app
            .world_mut()
            .spawn((
                Name::new("WardrobeBottom"),
                WardrobeAttachedGarment,
                ChildOf(driver_ent),
            ))
            .id();
        let body_child = app
            .world_mut()
            .spawn((
                Name::new("CC0HumanLOD1Body"),
                ModularWardrobeAttached,
                CastMaterialPolished,
                ChildOf(driver_ent),
            ))
            .id();
        let new_dna = ResidentDNA::from_stable_id(9_004, 41, Temperament::Steady);
        let custom_spec = clinical_patient_wardrobe_spec(new_dna);
        app.world_mut()
            .run_system_once(
                move |mut commands: Commands,
                      mut actors: Query<&mut SimCastActor>,
                      children_q: Query<&Children>,
                      wardrobe_nodes: Query<(Option<&Name>, Has<WardrobeAttachedGarment>)>| {
                    if let Ok(mut actor) = actors.get_mut(driver_ent) {
                        rebind_canonical_cc0_wardrobe(
                            &mut commands,
                            driver_ent,
                            &mut actor,
                            new_dna,
                            Some(custom_spec.clone()),
                            &children_q,
                            &wardrobe_nodes,
                        );
                    }
                },
            )
            .expect("rebind system ran");
        app.world_mut().flush();
        assert!(
            app.world().get_entity(old_garment).is_err(),
            "rebind_canonical_cc0_wardrobe must despawn stale WardrobeAttachedGarment children"
        );
        assert!(
            app.world()
                .get::<PendingActorWardrobeRebuild>(body_child)
                .is_some(),
            "rebind_canonical_cc0_wardrobe must flag CC0 body for wardrobe rebuild"
        );
        assert!(
            app.world()
                .get::<ModularWardrobeAttached>(body_child)
                .is_none(),
            "rebind_canonical_cc0_wardrobe must clear ModularWardrobeAttached on CC0 body"
        );
        let driver_actor = app
            .world()
            .get::<SimCastActor>(driver_ent)
            .expect("driver SimCastActor");
        assert_eq!(driver_actor.pose_hint, Cc0PoseHint::DriveVehicle);
        assert!(driver_actor.wardrobe_override.is_some());
        assert!(app.world().get::<Cc0ProceduralRig>(driver_ent).is_some());
        let drive_pose = evaluate_cc0_biomech_pose(driver_actor, 1.0, 0.0, 0.0, 0.0, 0.0);
        assert!(drive_pose.arm_pitch_l > 0.75 && drive_pose.arm_pitch_r > 0.75);
        assert!(drive_pose.finger_curl_l > 0.60 && drive_pose.finger_curl_r > 0.60);

        let mut porter_actor = driver_actor.clone();
        porter_actor.desired_posture = ActorPosture::WalkNatural;
        porter_actor.pose_hint = Cc0PoseHint::PushCart;
        let cart_pose = evaluate_cc0_biomech_pose(&porter_actor, 1.0, 0.0, 0.0, 0.0, 0.0);
        assert!(cart_pose.arm_pitch_l > 0.60 && cart_pose.arm_pitch_r > 0.60);
        assert!(cart_pose.finger_curl_l > 0.60 && cart_pose.finger_curl_r > 0.60);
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

        let clean_lod1 = prepare_clean_wardrobe_mesh(&raw, 0.0, (0.0, 2.0), None, true);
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

    #[test]
    fn cc0_bone_roles_bind_clavicles_spine1_wrists_toes_and_relaxed_fingers() {
        assert_eq!(
            Cc0BoneRole::from_name("L_Shoulder"),
            Some(Cc0BoneRole::LClavicle)
        );
        assert_eq!(
            Cc0BoneRole::from_name("R_Shoulder"),
            Some(Cc0BoneRole::RClavicle)
        );
        assert_eq!(Cc0BoneRole::from_name("Spine1"), Some(Cc0BoneRole::Spine1));
        assert_eq!(Cc0BoneRole::from_name("L_Hand"), Some(Cc0BoneRole::LHand));
        assert_eq!(Cc0BoneRole::from_name("R_Hand"), Some(Cc0BoneRole::RHand));
        assert_eq!(Cc0BoneRole::from_name("L_ToeBase"), Some(Cc0BoneRole::LToe));
        assert_eq!(Cc0BoneRole::from_name("R_ToeBase"), Some(Cc0BoneRole::RToe));
        assert_eq!(Cc0BoneRole::from_name("L_Toe"), Some(Cc0BoneRole::LToe));
        assert_eq!(
            Cc0BoneRole::from_name("L_Index1"),
            Some(Cc0BoneRole::LFinger {
                digit: 1,
                phalanx: 1
            })
        );
        assert_eq!(
            Cc0BoneRole::from_name("R_Pinky3"),
            Some(Cc0BoneRole::RFinger {
                digit: 4,
                phalanx: 3
            })
        );
    }

    #[test]
    fn cc0_biomech_produces_distinct_expressive_poses_across_all_12_postures_and_focus_lod() {
        let dna = ResidentDNA::from_stable_id(0xABCD_1234, 34, Temperament::Steady);
        let mk_actor = |posture: ActorPosture, speed: f32| SimCastActor {
            actor_key: "test".into(),
            archetype: archetype_for_dna(dna),
            dna,
            is_lod0: true,
            desired_posture: posture,
            active_posture: Some(posture),
            pose_hint: Cc0PoseHint::None,
            desired_held_prop: ActorHeldProp::from_posture(posture),
            working: posture == ActorPosture::WorkTending,
            phase_offset_s: 0.25,
            move_speed_mps: speed,
            prev_speed_mps: speed,
            smoothed_yaw_rad: 0.0,
            yaw_vel_rad_s: 0.3,
            idle_speed_detune: 1.0,
            prev_pos: Vec3::ZERO,
            wardrobe_tint: [1.0; 3],
            height_scale: 1.0,
            yaw_inertial: InertialSpring1D::default(),
            vor_head_yaw_rad: 0.18,
            micro_acting: MicroActingDirective::default(),
            seat_affordance: None,
            nearby_furn_sdfs: Vec::new(),
            sit_elapsed_s: 1.0,
            wardrobe_override: None,
        };

        let idle = evaluate_cc0_biomech_pose(
            &mk_actor(ActorPosture::IdleRelaxed, 0.0),
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
        );
        let wave = evaluate_cc0_biomech_pose(
            &mk_actor(ActorPosture::WarmWave, 0.0),
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
        );
        let work = evaluate_cc0_biomech_pose(
            &mk_actor(ActorPosture::WorkTending, 0.0),
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
        );
        let look = evaluate_cc0_biomech_pose(
            &mk_actor(ActorPosture::LookAround, 0.0),
            1.2,
            0.0,
            0.0,
            0.0,
            0.0,
        );
        let stretch = evaluate_cc0_biomech_pose(
            &mk_actor(ActorPosture::RestStretch, 0.0),
            3.7,
            0.0,
            0.0,
            0.0,
            0.0,
        );
        let climb = evaluate_cc0_biomech_pose(
            &mk_actor(ActorPosture::ClimbStairs, 0.55),
            0.7,
            0.0,
            0.14,
            0.0,
            0.0,
        );
        let conv = evaluate_cc0_biomech_pose(
            &mk_actor(ActorPosture::ConverseNatural, 0.0),
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
        );
        let carry = evaluate_cc0_biomech_pose(
            &mk_actor(ActorPosture::CarryBag, 1.15),
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
        );

        // WarmWave raises right arm overhead & triggers Codman clavicle lift during its brief
        // greeting burst (`ph = 1.25`), then smoothly relaxes back to side rest (`ph = 6.25`) so
        // idle crowd actors NEVER freeze with a stiff horizontal arm!
        assert!(wave.arm_adduct_r < 0.0 && wave.clavicle_lift_r >= 0.15 && wave.arm_yaw_r > 0.8);
        let wave_rest = evaluate_cc0_biomech_pose(
            &mk_actor(ActorPosture::WarmWave, 0.0),
            6.0,
            0.0,
            0.0,
            0.0,
            0.0,
        );
        assert!(
            wave_rest.arm_adduct_r > 0.45 && wave_rest.elbow_flex_r < 0.35,
            "WarmWave must relax back to natural resting side between bursts"
        );
        // WorkTending leans forward at waist/counter and raises both forearms.
        assert!(work.spine_pitch > 0.05 && work.elbow_flex_r > 0.80);
        // LookAround scans head & Spine1 far wider than Idle.
        assert!(look.head_yaw_extra.abs() > 0.15 && look.spine1_yaw.abs() > 0.06);
        // RestStretch extends Spine1 backward while lifting both arms.
        assert!(stretch.spine1_pitch < -0.02);
        // ClimbStairs lifts swing knee substantially higher than Idle.
        assert!(climb.knee_flex_l.max(climb.knee_flex_r) > 0.55);
        // ConverseNatural modulates arm pitch/elbow distinctly from IdleRelaxed.
        assert!((conv.elbow_flex_r - idle.elbow_flex_r).abs() > 0.15);
        // CarryBag applies firm grip curl on right fingers & opposite spine counter-lean.
        assert!(carry.finger_curl_r > 0.60 && carry.spine_roll < -0.02);
        // Relaxed hands curl naturally (> 0.20) on idle (no starfish hands!).
        assert!(idle.finger_curl_l >= 0.25 && idle.finger_curl_r >= 0.25);

        // Focus-relative LOD selection: an actor 100 m from render_origin but only 22 m from focus
        // MUST select LOD1 (NOT LOD2!).
        let focus = Vec3::new(100.0, 0.0, 0.0);
        let near_focus = Vec3::new(122.0, 0.0, 0.0);
        let far_focus = Vec3::new(145.0, 0.0, 0.0);
        assert_eq!(
            crowd_cc0_rig_lod_for_focus(near_focus, focus, false, false),
            Cc0RigLod::Lod1
        );
        assert_eq!(
            crowd_cc0_rig_lod_for_focus(far_focus, focus, false, false),
            Cc0RigLod::Lod2
        );
    }

    #[test]
    fn wardrobe_occlusion_culling_removes_covered_trouser_and_chest_tris_preserving_vertices() {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                // Lower trouser leg below coat hem (must be KEPT!)
                [0.08, 0.25, 0.05],
                [0.14, 0.25, 0.05],
                [0.11, 0.45, 0.05],
                // Upper trouser thigh inside long coat y > 0.575 (must be CULLED!)
                [0.08, 0.70, 0.05],
                [0.14, 0.70, 0.05],
                [0.11, 0.92, 0.05],
            ],
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 6]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; 6]);
        mesh.insert_indices(Indices::U32(vec![0, 1, 2, 3, 4, 5]));

        let removed = cull_mesh_triangles_in_y_band(&mut mesh, 0.575, 1.05, None);
        assert_eq!(removed, 1);
        // Vertex count unchanged (morph target indices stay 100% valid!), only 1 triangle left!
        assert_eq!(mesh.count_vertices(), 6);
        let Some(Indices::U32(idx)) = mesh.indices() else {
            panic!("expected U32 indices");
        };
        assert_eq!(idx.as_slice(), &[0, 1, 2]);
    }

    #[test]
    fn wave5_cc0_biomech_covers_all_7_new_routine_postures_and_market_tote_props() {
        use sandbox_world::stock::ItemKind;

        let dna = ResidentDNA::from_stable_id(0x55AA_1024, 31, Temperament::Steady);
        let mk_actor = |posture: ActorPosture| SimCastActor {
            actor_key: "wave5_test".into(),
            archetype: archetype_for_dna(dna),
            dna,
            is_lod0: true,
            desired_posture: posture,
            active_posture: Some(posture),
            pose_hint: Cc0PoseHint::None,
            desired_held_prop: held_prop_for_carried_item(None, posture),
            working: matches!(
                posture,
                ActorPosture::WorkTending | ActorPosture::OperateMachine
            ),
            phase_offset_s: 0.15,
            move_speed_mps: 0.0,
            prev_speed_mps: 0.0,
            smoothed_yaw_rad: 0.0,
            yaw_vel_rad_s: 0.0,
            idle_speed_detune: 1.0,
            prev_pos: Vec3::ZERO,
            wardrobe_tint: [1.0; 3],
            height_scale: 1.0,
            yaw_inertial: InertialSpring1D::default(),
            vor_head_yaw_rad: 0.0,
            micro_acting: MicroActingDirective::default(),
            seat_affordance: None,
            nearby_furn_sdfs: Vec::new(),
            sit_elapsed_s: 1.0,
            wardrobe_override: None,
        };

        let toilet =
            evaluate_cc0_biomech_pose(&mk_actor(ActorPosture::UseToilet), 1.0, 0.0, 0.0, 0.0, 0.0);
        assert!(
            toilet.hips_offset.y <= -0.40 && toilet.knee_flex_l > 1.2 && toilet.spine_pitch > 0.08
        );

        let shower =
            evaluate_cc0_biomech_pose(&mk_actor(ActorPosture::TakeShower), 1.0, 0.0, 0.0, 0.0, 0.0);
        assert!(
            shower.arm_pitch_r > 0.85
                && shower.elbow_flex_r > 1.15
                && shower.head_pitch_extra < 0.0
        );

        let wash =
            evaluate_cc0_biomech_pose(&mk_actor(ActorPosture::WashHands), 1.0, 0.0, 0.0, 0.0, 0.0);
        assert!(
            wash.spine_pitch > 0.08
                && wash.elbow_flex_l > 0.95
                && wash.arm_yaw_l > 0.25
                && wash.arm_yaw_r < -0.25
        );

        let bed =
            evaluate_cc0_biomech_pose(&mk_actor(ActorPosture::SupineBed), 1.0, 0.0, 0.0, 0.0, 0.0);
        assert!(bed.hips_pitch < -1.4 && bed.hips_offset.y < -0.45);

        let machine = evaluate_cc0_biomech_pose(
            &mk_actor(ActorPosture::OperateMachine),
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
        );
        assert!(
            machine.finger_curl_r > 0.60
                && machine.knee_flex_l > 0.18
                && machine.elbow_flex_r > 0.75
        );

        let browse =
            evaluate_cc0_biomech_pose(&mk_actor(ActorPosture::ShopBrowse), 2.1, 0.0, 0.0, 0.0, 0.0);
        assert!(browse.head_yaw_extra.abs() > 0.12 && browse.arm_pitch_r > browse.arm_pitch_l);

        let cheer = evaluate_cc0_biomech_pose(
            &mk_actor(ActorPosture::EntertainCheer),
            1.0,
            0.0,
            0.0,
            0.0,
            0.0,
        );
        assert!(cheer.arm_pitch_l > 0.50 && cheer.arm_pitch_r > 0.50 && cheer.elbow_flex_r > 0.90);

        // Food, groceries, and toiletries map directly to WovenMarketTote; books -> OpenBook; tools -> Briefcase.
        assert_eq!(
            held_prop_for_carried_item(Some(ItemKind::Bread), ActorPosture::CarryBag),
            ActorHeldProp::WovenMarketTote
        );
        assert_eq!(
            held_prop_for_carried_item(Some(ItemKind::Soap), ActorPosture::CarryBag),
            ActorHeldProp::WovenMarketTote
        );
        assert_eq!(
            held_prop_for_carried_item(Some(ItemKind::Milk), ActorPosture::CarryBag),
            ActorHeldProp::WovenMarketTote
        );
        assert_eq!(
            held_prop_for_carried_item(Some(ItemKind::Toothbrush), ActorPosture::CarryBag),
            ActorHeldProp::WovenMarketTote
        );
        assert_eq!(
            held_prop_for_carried_item(Some(ItemKind::Paperback), ActorPosture::SitReading),
            ActorHeldProp::OpenBook
        );
        assert_eq!(
            held_prop_for_carried_item(Some(ItemKind::DepositSlip), ActorPosture::CarryBag),
            ActorHeldProp::Briefcase
        );
        // Personal care / sleep postures keep hands empty even if warm state lingers.
        assert_eq!(
            held_prop_for_carried_item(Some(ItemKind::Soap), ActorPosture::TakeShower),
            ActorHeldProp::None
        );

        // Showcase pickable IDs always set bit 63 so they never collide with live AgentStore IDs.
        let s_id = showcase_pickable_id("konbini_claire");
        assert_ne!(s_id & 0x8000_0000_0000_0000, 0);
        assert_eq!(s_id, showcase_pickable_id("konbini_claire"));
    }

    #[test]
    fn wave6_role_workwear_maps_all_8_labor_sectors_and_facility_roles_with_albedo_floor() {
        use sandbox_world::economy::{FacilityRole, LaborSector};

        let mut dna_even = ResidentDNA::from_stable_id(0x1002, 34, Temperament::Steady);
        dna_even.seed &= !1;
        let mut dna_odd = ResidentDNA::from_stable_id(0x1003, 34, Temperament::Industrious);
        dna_odd.seed |= 1;
        let mut distinct_silhouettes = HashSet::new();

        for sector in LaborSector::ALL {
            let profile = LaborWorkwearProfile::from_labor_sector(sector);
            assert_ne!(profile, LaborWorkwearProfile::None);
            let spec = role_workwear_spec(
                dna_even,
                profile,
                11.0,
                PrecipitationState::None,
                19.0,
                true,
            );
            assert!(spec.inner_top_mesh_idx < 12);
            assert!((12..24).contains(&spec.bottom_mesh_idx));
            if let Some(outer) = spec.outer_layer_mesh_idx {
                assert!((24..36).contains(&outer));
            }
            assert!((84..100).contains(&spec.footwear_mesh_idx));
            for c in [
                spec.inner_color,
                spec.bottom_color,
                spec.outer_color,
                spec.footwear_color,
            ] {
                let lin = c.to_linear();
                assert!(
                    lin.red >= 0.045 && lin.green >= 0.045 && lin.blue >= 0.045,
                    "sector {sector:?} crushed dark albedo: {lin:?}"
                );
            }
            distinct_silhouettes.insert((
                spec.inner_top_mesh_idx,
                spec.bottom_mesh_idx,
                spec.outer_layer_mesh_idx,
                spec.footwear_mesh_idx,
            ));
        }
        assert!(
            distinct_silhouettes.len() >= 6,
            "8 labor sectors must yield unmistakable distinct uniforms, got {}",
            distinct_silhouettes.len()
        );

        // Verify signature role combinations (doctor coat + nurse scrubs, chef apron, hi-vis vest,
        // farm overalls, civic blazer).
        let doc = role_workwear_spec(
            dna_even,
            LaborWorkwearProfile::from_facility_role(FacilityRole::Clinic),
            10.0,
            PrecipitationState::None,
            20.0,
            true,
        );
        assert_eq!(doc.outer_layer_mesh_idx, Some(32));
        let nurse = role_workwear_spec(
            dna_odd,
            LaborWorkwearProfile::from_facility_role(FacilityRole::Clinic),
            10.0,
            PrecipitationState::None,
            20.0,
            true,
        );
        assert_eq!(nurse.inner_top_mesh_idx, 8);
        assert_eq!(nurse.outer_layer_mesh_idx, None);

        let chef = role_workwear_spec(
            dna_even,
            LaborWorkwearProfile::from_facility_role(FacilityRole::Bakery),
            10.0,
            PrecipitationState::None,
            20.0,
            true,
        );
        assert_eq!(chef.outer_layer_mesh_idx, Some(34));

        let sanitation = role_workwear_spec(
            ResidentDNA::from_stable_id(0x2000, 32, Temperament::Steady),
            LaborWorkwearProfile::from_facility_role(FacilityRole::SanitationDepot),
            10.0,
            PrecipitationState::None,
            20.0,
            true,
        );
        assert!(matches!(sanitation.outer_layer_mesh_idx, Some(33 | 35)));

        let farmer = role_workwear_spec(
            dna_even,
            LaborWorkwearProfile::from_facility_role(FacilityRole::Farm),
            10.0,
            PrecipitationState::None,
            20.0,
            true,
        );
        assert_eq!(farmer.bottom_mesh_idx, 23);

        // Round-trip every work_role_code `1..=9`, while `0`/`10`/`11` stay civilian.
        for code in 1u8..=9 {
            let p = LaborWorkwearProfile::from_work_role_code(code);
            assert_eq!(p.to_work_role_code(), code);
        }
        assert_eq!(
            LaborWorkwearProfile::from_work_role_code(10),
            LaborWorkwearProfile::None
        );
        assert_eq!(
            LaborWorkwearProfile::from_work_role_code(11),
            LaborWorkwearProfile::None
        );
    }

    #[test]
    fn wave6_labor_postures_and_lazy_props_drive_lod0_and_lod1_distinctly() {
        use sandbox_world::agents::atomic_code as ac;

        let dna = ResidentDNA::from_stable_id(0x7777_8888, 36, Temperament::Industrious);
        let mk = |posture: ActorPosture, hint: Cc0PoseHint| SimCastActor {
            actor_key: "w6_labor".into(),
            archetype: archetype_for_dna(dna),
            dna,
            is_lod0: true,
            desired_posture: posture,
            active_posture: Some(posture),
            pose_hint: hint,
            desired_held_prop: ActorHeldProp::None,
            working: true,
            phase_offset_s: 0.0,
            move_speed_mps: 0.0,
            prev_speed_mps: 0.0,
            smoothed_yaw_rad: 0.0,
            yaw_vel_rad_s: 0.0,
            idle_speed_detune: 1.0,
            prev_pos: Vec3::ZERO,
            wardrobe_tint: [1.0; 3],
            height_scale: 1.0,
            yaw_inertial: InertialSpring1D::default(),
            vor_head_yaw_rad: 0.0,
            micro_acting: MicroActingDirective::default(),
            seat_affordance: None,
            nearby_furn_sdfs: Vec::new(),
            sit_elapsed_s: 0.0,
            wardrobe_override: None,
        };

        let sweep_actor = mk(ActorPosture::CleanSweep, Cc0PoseHint::None);
        let sweep_lod0 = evaluate_cc0_biomech_pose(&sweep_actor, 0.45, 0.0, 0.0, 0.0, 0.0);
        let sweep_lod1 = evaluate_cc0_biomech_lod1_fast(&sweep_actor, 0.45);
        assert!(sweep_lod0.spine1_yaw.abs() > 0.15 && sweep_lod1.spine1_yaw.abs() > 0.15);
        assert_eq!(
            resolve_actor_held_prop_kind(&sweep_actor, None),
            Some(HeldPropKind::BroomMop)
        );

        let treat_actor = mk(ActorPosture::TreatPatient, Cc0PoseHint::None);
        let treat_lod0 = evaluate_cc0_biomech_pose(&treat_actor, 0.8, 0.0, 0.0, 0.0, 0.0);
        let treat_lod1 = evaluate_cc0_biomech_lod1_fast(&treat_actor, 0.8);
        assert!(treat_lod0.elbow_flex_l >= 1.20 && treat_lod1.elbow_flex_l >= 1.20);
        assert!(treat_lod0.head_pitch_extra >= 0.18 && treat_lod1.head_pitch_extra >= 0.18);
        assert_eq!(
            resolve_actor_held_prop_kind(&treat_actor, None),
            Some(HeldPropKind::MedicalClipboard)
        );

        let cook_actor = mk(ActorPosture::CookStove, Cc0PoseHint::None);
        let cook_lod0 = evaluate_cc0_biomech_pose(&cook_actor, 0.35, 0.0, 0.0, 0.0, 0.0);
        let cook_lod1 = evaluate_cc0_biomech_lod1_fast(&cook_actor, 0.35);
        assert!(cook_lod0.arm_pitch_r > 0.45 && cook_lod1.arm_pitch_r > 0.45);
        assert_eq!(
            resolve_actor_held_prop_kind(&cook_actor, None),
            Some(HeldPropKind::CastIronSkillet)
        );

        let repair_actor = mk(ActorPosture::RepairUtility, Cc0PoseHint::None);
        let repair_lod0 = evaluate_cc0_biomech_pose(&repair_actor, 0.25, 0.0, 0.0, 0.0, 0.0);
        let repair_lod1 = evaluate_cc0_biomech_lod1_fast(&repair_actor, 0.25);
        assert!(repair_lod0.hips_offset.y <= -0.20 && repair_lod1.hips_offset.y <= -0.20);
        assert!(repair_lod0.wrist_roll_r.abs() > 0.30);
        assert_eq!(
            resolve_actor_held_prop_kind(&repair_actor, None),
            Some(HeldPropKind::UtilityWrench)
        );

        let restock_actor = mk(ActorPosture::WorkTending, Cc0PoseHint::RestockShelf);
        assert_eq!(
            resolve_actor_held_prop_kind(&restock_actor, None),
            Some(HeldPropKind::SupplyCrate)
        );
        let ctx_freight = ActorLaborContext {
            work_role_code: 3,
            current_atomic: ac::DISPATCH_FREIGHT,
        };
        let idle_freight = mk(ActorPosture::WorkTending, Cc0PoseHint::None);
        assert_eq!(
            resolve_actor_held_prop_kind(&idle_freight, Some(&ctx_freight)),
            Some(HeldPropKind::SupplyCrate)
        );
    }

    #[test]
    fn wave6_fixes_1_and_2_lod1_shoulder_waistband_ankle_and_hair_collar_clearance() {
        // Fix #1a: sleeveless waistcoat (`35`) is NOT a closed full-sleeve outer torso layer.
        assert!(!is_closed_outer_torso_mesh_idx(35));
        assert!(is_closed_outer_torso_mesh_idx(32));

        // Fix #1b: `prepare_clean_wardrobe_mesh` inflates top-of-shoulder normal `[0, 1, 0]` for
        // `y >= 1.34` up to `y_top = 1.52` along full 3D normal (retaining +6..8 mm clearance!).
        let mut shoulder_mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        shoulder_mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![[0.14, 1.40, 0.0], [0.16, 1.40, 0.04], [0.12, 1.40, 0.04]],
        );
        shoulder_mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 3]);
        shoulder_mesh.insert_attribute(
            Mesh::ATTRIBUTE_UV_0,
            vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
        );
        shoulder_mesh.insert_indices(Indices::U32(vec![0, 1, 2]));
        let inflated =
            prepare_clean_wardrobe_mesh(&shoulder_mesh, 0.0070, (0.96, 1.52), None, false);
        let Some(VertexAttributeValues::Float32x3(pos)) =
            inflated.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("expected Float32x3 positions");
        };
        assert!(
            pos[0][1] >= 1.4065,
            "top-of-shoulder vertex at y=1.40 must inflate vertically along 3D normal >= +6.5 mm, got {}",
            pos[0][1]
        );

        // Fix #1c: LOD1 upper-shoulder body occlusion uses vertex-inclusive culling (culling coarse
        // straddling shoulder tris while preserving neck tris above 1.468 m and vertex count!).
        let mut body_mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        body_mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                // Straddling coarse LOD1 shoulder tri (1 vert at 1.42 in band, 2 verts outside at 1.45)
                [0.16, 1.42, 0.0],
                [0.24, 1.45, 0.0],
                [0.23, 1.45, 0.04],
                // Visible neck tri above 1.468 m (MUST be kept!)
                [0.05, 1.48, 0.0],
                [-0.05, 1.48, 0.0],
                [0.0, 1.52, 0.02],
            ],
        );
        body_mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 6]);
        body_mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; 6]);
        body_mesh.insert_indices(Indices::U32(vec![0, 1, 2, 3, 4, 5]));
        let culled_lod1 = build_occluded_cc0_body_mesh_for_lod(&body_mesh, 0x41, true);
        assert_eq!(culled_lod1.count_vertices(), 6);
        let Some(Indices::U32(kept_lod1)) = culled_lod1.indices() else {
            panic!("expected U32 indices");
        };
        assert_eq!(
            kept_lod1.as_slice(),
            &[3, 4, 5],
            "LOD1 vertex-inclusive shoulder culling must cull straddling shoulder tri and keep neck tri"
        );

        // Fix #2a: Waistband tuck culling (`y <= 1.012`) & ankle shoe collar clearance (`y <= 0.085`).
        let mut shirt_mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        shirt_mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                // Overlap hem below 1.012 (must be culled when tucked!)
                [0.0, 0.99, 0.10],
                [0.08, 0.99, 0.10],
                [0.04, 1.015, 0.10],
                // Crisp torso above waistband (must be kept!)
                [0.0, 1.02, 0.10],
                [0.08, 1.02, 0.10],
                [0.04, 1.12, 0.10],
            ],
        );
        shirt_mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 6]);
        shirt_mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; 6]);
        shirt_mesh.insert_indices(Indices::U32(vec![0, 1, 2, 3, 4, 5]));
        let tucked = prepare_clean_wardrobe_mesh_ext(
            &shirt_mesh,
            0.0045,
            (0.96, 1.52),
            Some((0.0, WAISTBAND_TUCK_CULL_Y_M)),
            true,
            None,
            0.0,
            false,
        );
        let Some(Indices::U32(kept_tuck)) = tucked.indices() else {
            panic!("expected U32 indices");
        };
        assert_eq!(kept_tuck.as_slice(), &[3, 4, 5]);

        // Fix #2b: Hair alpha cutoff `0.52` and smooth outward collar clearance below `y = 1.49 m`.
        assert!((HAIR_ALPHA_MASK_CUTOFF - 0.52).abs() < 1e-6);
        let mut hair_mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        hair_mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [0.0, 1.32, -0.10], // Hanging over collar/coat back (< 1.49)
                [0.0, 1.62, -0.10], // Upper scalp (>= 1.49, must NOT move!)
                [0.05, 1.32, -0.10],
            ],
        );
        hair_mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, -1.0]; 3]);
        hair_mesh.insert_attribute(
            Mesh::ATTRIBUTE_UV_0,
            vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
        );
        hair_mesh.insert_indices(Indices::U32(vec![0, 1, 2]));
        let hair_shirt = prepare_clean_wardrobe_mesh_ext(
            &hair_mesh,
            0.0,
            (1.10, 1.80),
            None,
            false,
            None,
            0.008,
            false,
        );
        let hair_coat = prepare_clean_wardrobe_mesh_ext(
            &hair_mesh,
            0.0,
            (1.10, 1.80),
            None,
            false,
            None,
            0.016,
            false,
        );
        let Some(VertexAttributeValues::Float32x3(p_shirt)) =
            hair_shirt.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("expected positions");
        };
        let Some(VertexAttributeValues::Float32x3(p_coat)) =
            hair_coat.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("expected positions");
        };
        assert!(
            p_shirt[0][2] < -0.106,
            "lower hair must clear shirt collar outward (-Z), got {}",
            p_shirt[0][2]
        );
        assert!(
            p_coat[0][2] < p_shirt[0][2] - 0.006,
            "coat hair clearance (+16 mm) must push farther than shirt (+8 mm): coat={} shirt={}",
            p_coat[0][2],
            p_shirt[0][2]
        );
        assert!(
            (p_coat[1][2] - (-0.10)).abs() < 1e-6,
            "crown hair above 1.49 m must remain untouched"
        );
    }

    #[test]
    fn wave7_m1_m6_lod0_and_lod1_kinematics_eliminate_moonwalk_spin_crouch_plunge_and_rocking() {
        let dna = ResidentDNA::from_stable_id(0x7001_0042, 29, Temperament::Steady);
        let mk_actor = |posture: ActorPosture, speed: f32| SimCastActor {
            actor_key: "w7_m1_m6".into(),
            archetype: archetype_for_dna(dna),
            dna,
            is_lod0: true,
            desired_posture: posture,
            active_posture: Some(posture),
            pose_hint: Cc0PoseHint::None,
            desired_held_prop: ActorHeldProp::None,
            working: false,
            phase_offset_s: 0.0,
            move_speed_mps: speed,
            prev_speed_mps: speed,
            smoothed_yaw_rad: 0.0,
            yaw_vel_rad_s: 0.0,
            idle_speed_detune: 1.0,
            prev_pos: Vec3::ZERO,
            wardrobe_tint: [1.0; 3],
            height_scale: 1.0,
            yaw_inertial: InertialSpring1D::default(),
            vor_head_yaw_rad: 0.0,
            micro_acting: MicroActingDirective::default(),
            seat_affordance: None,
            nearby_furn_sdfs: Vec::new(),
            sit_elapsed_s: 0.0,
            wardrobe_override: None,
        };

        // M1: In BOTH LOD0 & LOD1, planted stance foot (phase 0.05 -> 0.45) sweeps strictly BACKWARD
        // (hip_pitch_l decreases from forward `+` toward trailing `-`), while lifted swing foot
        // (phase 0.55 -> 0.95) advances strictly FORWARD with knee lift!
        let walk_actor = mk_actor(ActorPosture::WalkNatural, 1.35);
        let mut s_early = ActorLocomotionState::new(dna.seed, 1.0);
        s_early.speed_mps = 1.35;
        s_early.gait_blend = 1.0;
        s_early.stride_len_m = 1.30;
        s_early.stride_phase = 0.05;

        let mut s_late = s_early;
        s_late.stride_phase = 0.45;

        let mut s_swing_early = s_early;
        s_swing_early.stride_phase = 0.55;
        let mut s_swing_late = s_early;
        s_swing_late.stride_phase = 0.95;

        let lod0_st_a = evaluate_cc0_biomech_pose_with_state(
            &walk_actor,
            Some(&s_early),
            None,
            1.0,
            0.0,
            0.0,
            0.0,
            [0.0; 2],
            0.0,
        );
        let lod0_st_b = evaluate_cc0_biomech_pose_with_state(
            &walk_actor,
            Some(&s_late),
            None,
            1.0,
            0.0,
            0.0,
            0.0,
            [0.0; 2],
            0.0,
        );
        let lod0_sw_a = evaluate_cc0_biomech_pose_with_state(
            &walk_actor,
            Some(&s_swing_early),
            None,
            1.0,
            0.0,
            0.0,
            0.0,
            [0.0; 2],
            0.0,
        );
        let lod0_sw_b = evaluate_cc0_biomech_pose_with_state(
            &walk_actor,
            Some(&s_swing_late),
            None,
            1.0,
            0.0,
            0.0,
            0.0,
            [0.0; 2],
            0.0,
        );
        assert!(
            lod0_st_a.hip_pitch_l > lod0_st_b.hip_pitch_l,
            "LOD0 M1: planted left stance leg must sweep backward ({} -> {})",
            lod0_st_a.hip_pitch_l,
            lod0_st_b.hip_pitch_l
        );
        assert!(
            lod0_sw_b.hip_pitch_l > lod0_sw_a.hip_pitch_l,
            "LOD0 M1: lifted left swing leg must advance forward ({} -> {})",
            lod0_sw_a.hip_pitch_l,
            lod0_sw_b.hip_pitch_l
        );

        let lod1_st_a =
            evaluate_cc0_biomech_lod1_with_state(&walk_actor, Some(&s_early), None, 1.0);
        let lod1_st_b = evaluate_cc0_biomech_lod1_with_state(&walk_actor, Some(&s_late), None, 1.0);
        let lod1_sw_a =
            evaluate_cc0_biomech_lod1_with_state(&walk_actor, Some(&s_swing_early), None, 1.0);
        let lod1_sw_b =
            evaluate_cc0_biomech_lod1_with_state(&walk_actor, Some(&s_swing_late), None, 1.0);
        assert!(
            lod1_st_a.hip_pitch_l > lod1_st_b.hip_pitch_l,
            "LOD1 M1: planted left stance leg must sweep backward ({} -> {})",
            lod1_st_a.hip_pitch_l,
            lod1_st_b.hip_pitch_l
        );
        assert!(
            lod1_sw_b.hip_pitch_l > lod1_sw_a.hip_pitch_l,
            "LOD1 M1: lifted left swing leg must advance forward ({} -> {})",
            lod1_sw_a.hip_pitch_l,
            lod1_sw_b.hip_pitch_l
        );

        // M4: Contrapposto idle has relaxed shoulders (arm_adduct >= 0.65, clearing A-pose flare!),
        // zero `24-27 deg` standing knee crouch, and zero root-Transform ankle tilt!
        let mut idle_actor = mk_actor(ActorPosture::IdleRelaxed, 0.0);
        let idle_state = ActorLocomotionState::new(dna.seed, 1.0);
        let idle_pose = evaluate_cc0_biomech_pose_with_state(
            &idle_actor,
            Some(&idle_state),
            None,
            1.0,
            0.0,
            0.0,
            0.0,
            [0.0; 2],
            0.0,
        );
        assert!(
            idle_pose.arm_adduct_l >= 0.65 && idle_pose.arm_adduct_r >= 0.65,
            "M4 idle arms must adduct naturally clearing A-pose: L={} R={}",
            idle_pose.arm_adduct_l,
            idle_pose.arm_adduct_r
        );
        assert!(
            idle_pose.knee_flex_l.min(idle_pose.knee_flex_r) < 0.22,
            "M4 idle loaded knee must stay soft (<12.6 deg, no 24-27 deg crouch): L={} R={}",
            idle_pose.knee_flex_l,
            idle_pose.knee_flex_r
        );

        let mut tf = Transform::from_translation(Vec3::ZERO);
        update_crowd_cc0_actor_timed(
            &mut idle_actor,
            &mut tf,
            Vec3::new(0.2, 0.0, 0.3),
            0.75,
            ActorPosture::WalkNatural,
            1.4,
            ActorHeldProp::None,
            1.0 / 60.0,
            1.0,
        );
        let root_up = tf.rotation * Vec3::Y;
        assert!(
            (root_up - Vec3::Y).length() < 1e-5,
            "M4 root Transform must remain pure upright yaw (zero ankle rock!), got up={root_up:?}"
        );

        // M5: Character-space conjugate Hips yaw produces ZERO roll on `-25.8 deg` bind-pitched Hips,
        // and shin-tilt subtraction keeps push-off foot flat/dorsiflexed instead of `-58 deg` plunge.
        let hips_rest_world = Quat::from_rotation_x(-25.8_f32.to_radians());
        let mut yaw_eval = idle_pose;
        yaw_eval.hips_yaw = 0.35;
        yaw_eval.hips_pitch = 0.0;
        yaw_eval.hips_roll = 0.0;
        let (_, q_char_hips, is_char) = eval_biomech_bone_target(Cc0BoneRole::Hips, &yaw_eval);
        assert!(is_char);
        let world_hips_after =
            apply_char_space_bone_delta(hips_rest_world, hips_rest_world, q_char_hips);
        let right_axis = world_hips_after * Vec3::X;
        assert!(
            right_axis.y.abs() < 1e-5,
            "M5 conjugate Hips yaw must produce 0.0 spurious roll, got right.y={}",
            right_axis.y
        );

        let push_pitch = compute_foot_char_pitch_delta(-0.22, 0.56, 0.0);
        // Combined world foot tilt = shin_tilt (0.56 - (-0.22) = 0.78) + foot_char_x (-0.78) == 0.0!
        assert!(
            ((0.56 - (-0.22)) + push_pitch).abs() < 1e-5,
            "M5 ankle compensation must cancel parent shin tilt exactly, got {push_pitch}"
        );

        // M6: Smooth `-cos(2*tau)` vault peaks at mid-stance (0.25) and troughs at double-support (0.0),
        // and `ActorPostureInertializer` C^2-blends Walk -> Sit transitions smoothly over 0.34 s.
        let mut s_ds = s_early;
        s_ds.stride_phase = 0.0;
        let mut s_ms = s_early;
        s_ms.stride_phase = 0.25;
        let p_ds = evaluate_unified_locomotion(&s_ds, 1.0, 1.0, 0.016, true);
        let p_ms = evaluate_unified_locomotion(&s_ms, 1.0, 1.0, 0.016, true);
        assert!(
            p_ms.pelvis_vault_y > p_ds.pelvis_vault_y + 0.025,
            "M6 pelvis vault must peak at mid-stance ({}) above double-support ({})",
            p_ms.pelvis_vault_y,
            p_ds.pelvis_vault_y
        );

        let mut inert = ActorPostureInertializer::new(posture_state_id(
            ActorPosture::WalkNatural,
            SkuGestureKind::None,
            false,
        ));
        let walk_bones = [Quat::IDENTITY; sandbox_world::biomech_v12::POSTURE_INERTIAL_BONE_COUNT];
        let mut sit_bones = walk_bones;
        sit_bones[8] = Quat::from_rotation_x(-1.35);
        let _ = inert.evaluate_and_blend(
            posture_state_id(ActorPosture::WalkNatural, SkuGestureKind::None, false),
            1.0 / 60.0,
            Vec3::ZERO,
            &walk_bones,
        );
        let sit_id = posture_state_id(ActorPosture::SitTable, SkuGestureKind::None, false);
        let mut mid_hips = Vec3::ZERO;
        for _ in 0..9 {
            mid_hips = inert
                .evaluate_and_blend(sit_id, 1.0 / 60.0, Vec3::new(0.0, -0.36, 0.0), &sit_bones)
                .0;
        }
        assert!(
            (-0.32..-0.05).contains(&mid_hips.y),
            "M6 PostureInertializer must smoothly interpolate Sit hips drop at 0.15 s without 1-frame snap, got {}",
            mid_hips.y
        );
        let mut settled_hips = mid_hips;
        for _ in 0..18 {
            settled_hips = inert
                .evaluate_and_blend(sit_id, 1.0 / 60.0, Vec3::new(0.0, -0.36, 0.0), &sit_bones)
                .0;
        }
        assert!(
            (settled_hips.y - (-0.36)).abs() < 1e-4,
            "M6 PostureInertializer must settle cleanly to Sit hips target by 0.45 s, got {}",
            settled_hips.y
        );
    }

    #[test]
    fn wave7_unified_protagonist_and_npc_lazy_sku_props_and_zero_vram_meshes() {
        let dna = ResidentDNA::from_stable_id(0x7777_0007, 33, Temperament::Steady);
        let actor = SimCastActor {
            actor_key: "w7_prop_actor".into(),
            archetype: archetype_for_dna(dna),
            dna,
            is_lod0: true,
            desired_posture: ActorPosture::IdleRelaxed,
            active_posture: Some(ActorPosture::IdleRelaxed),
            pose_hint: Cc0PoseHint::None,
            desired_held_prop: ActorHeldProp::None,
            working: false,
            phase_offset_s: 0.0,
            move_speed_mps: 0.0,
            prev_speed_mps: 0.0,
            smoothed_yaw_rad: 0.0,
            yaw_vel_rad_s: 0.0,
            idle_speed_detune: 1.0,
            prev_pos: Vec3::ZERO,
            wardrobe_tint: [1.0; 3],
            height_scale: 1.0,
            yaw_inertial: InertialSpring1D::default(),
            vor_head_yaw_rad: 0.0,
            micro_acting: MicroActingDirective::default(),
            seat_affordance: None,
            nearby_furn_sdfs: Vec::new(),
            sit_elapsed_s: 0.0,
            wardrobe_override: None,
        };

        for (gesture_kind, prop_kind) in [
            (
                SkuGestureKind::HoldUmbrella,
                UnifiedPropKind::UmbrellaCanopy,
            ),
            (SkuGestureKind::SipTilt, UnifiedPropKind::BeverageBottle),
            (SkuGestureKind::HoldBouquet, UnifiedPropKind::FlowerBouquet),
            (
                SkuGestureKind::ApplyMedicine,
                UnifiedPropKind::MedicinePackBottle,
            ),
        ] {
            let mut overlay = SkuGestureOverlay::default();
            overlay.trigger(gesture_kind, Some(prop_kind), 1.6, [1.0, 1.0, 1.0]);
            // Protagonist (`is_player = true`) and NPC (`is_player = false`) resolve IDENTICALLY!
            assert_eq!(
                resolve_actor_unified_prop_kind(&actor, None, Some(&overlay), true),
                Some(prop_kind)
            );
            assert_eq!(
                resolve_actor_unified_prop_kind(&actor, None, Some(&overlay), false),
                Some(prop_kind)
            );
        }

        // Verify all 4 new zero-VRAM procedural CGI meshes build with valid geometry (`0 B` texture VRAM).
        let mut meshes = Assets::<Mesh>::default();
        let labor = LaborPropMeshes::build(&mut meshes);
        for handle in [
            &labor.umbrella_canopy,
            &labor.umbrella_shaft,
            &labor.umbrella_handle,
            &labor.bottle_body,
            &labor.bottle_neck,
            &labor.bottle_cap,
            &labor.bouquet_wrap,
            &labor.bouquet_stem,
            &labor.bouquet_bud,
            &labor.med_box,
            &labor.med_vial,
            &labor.med_cap,
        ] {
            let mesh = meshes.get(handle).expect("procedural SKU mesh must exist");
            assert!(mesh.count_vertices() >= 8);
        }

        // Verify real NPC driver steering IK yields valid distinct arm vectors for car & bicycle.
        let (car_dirs, _) = solve_npc_driver_steering_cc0_arms(0.45, false);
        let (bike_dirs, _) = solve_npc_driver_steering_cc0_arms(-0.35, true);
        assert!(car_dirs[0].0.is_normalized() && car_dirs[1].0.is_normalized());
        assert!(bike_dirs[0].1.is_normalized() && bike_dirs[1].1.is_normalized());
        assert!((car_dirs[0].0 - car_dirs[1].0).length() > 0.05);
    }

    #[test]
    fn wave9_per_actor_rain_umbrella_and_raincoat_independent_of_player_indoors() {
        // 1. Verify ~60% umbrella vs ~40% raincoat slot `30` split in liquid rain (excluding Snow).
        let mut umbrella_carriers = 0usize;
        let mut raincoat_wearers = 0usize;
        let mut canopy_tints = std::collections::BTreeSet::new();
        for seed in 0..100u64 {
            let dna = ResidentDNA::from_stable_id(10_000 + seed, 32, Temperament::Steady);
            let rain_spec = ResidentMeshAssembler::resolve_wardrobe_spec(
                dna,
                14.0,
                PrecipitationState::Rain,
                19.0,
                false,
            );
            let snow_spec = ResidentMeshAssembler::resolve_wardrobe_spec(
                dna,
                14.0,
                PrecipitationState::Snow,
                -2.0,
                false,
            );
            if synthetic_actor_carries_umbrella(dna) {
                umbrella_carriers += 1;
                let tint = umbrella_canopy_tint_for_dna(dna);
                assert!(tint.iter().all(|c| (0.24..=0.95).contains(c)));
                canopy_tints.insert((
                    (tint[0] * 100.0) as u32,
                    (tint[1] * 100.0) as u32,
                    (tint[2] * 100.0) as u32,
                ));
            } else {
                raincoat_wearers += 1;
                assert_eq!(
                    rain_spec.outer_layer_mesh_idx,
                    Some(30),
                    "non-umbrella outdoor rainwalker must wear raincoat slot 30"
                );
            }
            // Snow must NOT trigger liquid-rain umbrella carry.
            assert!(!is_liquid_rain(PrecipitationState::Snow));
            assert!(snow_spec.outer_layer_mesh_idx.is_some());
        }
        assert!(
            (45..=75).contains(&umbrella_carriers),
            "expected ~60% umbrella carriers, got {umbrella_carriers}"
        );
        assert_eq!(umbrella_carriers + raincoat_wearers, 100);
        assert!(
            canopy_tints.len() >= 4,
            "per-DNA umbrella canopy tints should show clear visual variety"
        );

        // 2. Verify outdoor NPC raises umbrella even when the PROTAGONIST is indoors!
        let mut world =
            Sandbox::new_site_visit(42, worldgen::regional::SiteKind::Home).expect("home visit");
        assert!(world.is_indoors(), "protagonist should start indoors");
        world.set_season_day(180); // Warm summer so WeatherKind::Rain yields liquid rain (not Snow)
        world.set_weather_override(Some(sandbox_world::WeatherKind::Rain));
        assert!(
            is_liquid_rain(world.weather().precipitation_state),
            "summer rain override must yield liquid rain precipitation"
        );
        let player_pt = world.player();
        let origin = player_pt.chunk().origin();
        // Find a nearby outdoor tile (not Floor / not inside any building).
        let outdoor_pt = (-32..=32_i32)
            .flat_map(|dz| {
                (-32..=32_i32).map(move |dx| Point::new(player_pt.x + dx, player_pt.y + dz))
            })
            .find(|&pt| {
                world.tile(pt).terrain != worldgen::Terrain::Floor
                    && world.effective_building_id_at(pt).is_none()
            })
            .expect("nearby outdoor tile outside home");
        let outdoor_render_pos = Vec3::new(
            (outdoor_pt.x - origin.x) as f32,
            0.0,
            (outdoor_pt.y - origin.y) as f32,
        );
        let indoor_render_pos = Vec3::new(
            (world.player().x - origin.x) as f32,
            0.0,
            (world.player().y - origin.y) as f32,
        );
        assert!(is_actor_outdoors_at_pos(
            &world,
            origin,
            outdoor_render_pos,
            false
        ));
        assert!(!is_actor_outdoors_at_pos(
            &world,
            origin,
            indoor_render_pos,
            true
        ));

        // Pick a DNA with `(seed % 10) < 6` for a synthetic outdoor crowd walker.
        let umbrella_dna = (1..200u64)
            .map(|k| {
                ResidentDNA::from_stable_id(0xC000_0000_0000_0000 | k, 30, Temperament::Steady)
            })
            .find(|&d| synthetic_actor_carries_umbrella(d))
            .expect("umbrella-carrying DNA");
        let synth_id = 0xC000_0000_0000_0042_u64;
        assert!(
            actor_should_raise_umbrella_in_rain(
                &world,
                origin,
                outdoor_render_pos,
                umbrella_dna,
                ActorPosture::WalkNatural,
                false,
                true,
                None,
                Some(synth_id),
                Some(sandbox_world::agents::AgentId(synth_id as u32)),
            ),
            "outdoor synthetic NPC must raise umbrella in rain even while protagonist is indoors"
        );
        // Same NPC indoors must NOT raise an umbrella!
        assert!(
            !actor_should_raise_umbrella_in_rain(
                &world,
                origin,
                indoor_render_pos,
                umbrella_dna,
                ActorPosture::WalkNatural,
                false,
                true,
                None,
                Some(synth_id),
                Some(sandbox_world::agents::AgentId(synth_id as u32)),
            ),
            "indoor NPC must never raise an umbrella"
        );

        // Zero-VRAM canopy materials: all 8 shared materials have `base_color_texture: None`.
        let mut meshes = Assets::<Mesh>::default();
        let mut mats = Assets::<StandardMaterial>::default();
        let labor = LaborPropMeshes::build_with_materials(&mut meshes, &mut mats);
        let canopy_mats = labor
            .umbrella_canopy_mats
            .expect("umbrella canopy materials initialized");
        for h in &canopy_mats {
            let m = mats.get(h).expect("material exists");
            assert!(
                m.base_color_texture.is_none(),
                "umbrella canopy tints must use 0 B extra texture VRAM"
            );
        }
    }

    #[test]
    fn held_umbrella_upright_tilt_and_canopy_rim_clears_standing_avatar_head_top() {
        // 1. Desired actor-space umbrella shaft stays cleanly upright (`<= 12°` natural forward tilt).
        let desired_rot = desired_umbrella_actor_rotation();
        let shaft_axis = desired_rot * Vec3::Y;
        let tilt_deg = shaft_axis.y.clamp(-1.0, 1.0).acos().to_degrees();
        assert!(
            (2.0..=UMBRELLA_MAX_UPRIGHT_TILT_DEG).contains(&tilt_deg),
            "held umbrella must sit cleanly upright with natural gentle tilt (<= {UMBRELLA_MAX_UPRIGHT_TILT_DEG}°), got {tilt_deg:.2}°"
        );
        assert!(
            shaft_axis.z > 0.0 && shaft_axis.x > 0.0,
            "shaft should tilt gently forward (+Z) into rain and subtly inward (+X) over crown, got {shaft_axis:?}"
        );

        // 2. Dynamic `R_Hand` compensation produces the exact upright shaft across arbitrary hand
        //    poses (eliminating 45° sideways face/shoulder slashing on both Protagonist and NPCs).
        for sample_hand_rot in [
            Quat::IDENTITY,
            Quat::from_euler(EulerRot::YXZ, 0.55, -0.78, 0.42),
            Quat::from_euler(EulerRot::YXZ, -1.10, 0.65, -0.88),
            hand_socket_rotation(
                Vec3::new(0.253, -0.447, 0.858),
                Vec3::new(-0.028, 0.883, 0.468),
            ),
        ] {
            let local_rot = compute_upright_umbrella_hand_local_rot(sample_hand_rot);
            let actual_axis = (sample_hand_rot * local_rot) * Vec3::Y;
            assert!(
                actual_axis.distance(shaft_axis) < 1e-4,
                "compensated hand-local umbrella rotation must keep shaft strictly upright: expected {shaft_axis:?}, got {actual_axis:?}"
            );
        }

        // 3. Lowest point of the tilted canopy rim sits strictly >= 0.10 m above standing avatar
        //    head/hair crown top (both at typical grip 1.24 m and conservative low grip 1.12 m).
        let rim_y_typical = held_umbrella_min_canopy_rim_y_m(UMBRELLA_HELD_HAND_GRIP_Y_M);
        let clearance_typical = rim_y_typical - STANDING_AVATAR_HEAD_TOP_Y_M;
        assert!(
            clearance_typical >= 0.10,
            "held umbrella canopy rim ({rim_y_typical:.3} m) must clear standing avatar head top ({STANDING_AVATAR_HEAD_TOP_Y_M:.3} m) by >= 0.10 m, got {clearance_typical:.3} m"
        );
        let rim_y_low_grip = held_umbrella_min_canopy_rim_y_m(1.12);
        let clearance_low_grip = rim_y_low_grip - STANDING_AVATAR_HEAD_TOP_Y_M;
        assert!(
            clearance_low_grip >= 0.10,
            "even at low walking hand grip (1.12 m), canopy rim ({rim_y_low_grip:.3} m) must clear head top by >= 0.10 m, got {clearance_low_grip:.3} m"
        );

        // 4. Lifted shaft (`1.00 m`) + canopy rim (`0.87 m`) verify `+0.18..0.24 m` lift over legacy `0.66 m`.
        let lift_m = UMBRELLA_CANOPY_RIM_OFFSET_Y_M - 0.66;
        assert!(
            (0.18..=0.24).contains(&lift_m),
            "umbrella canopy lift must stay within +0.18..+0.24 m, got +{lift_m:.3} m"
        );
    }

    #[test]
    fn wave12_g_w12_2_nonzero_dem_plaza_base_y_and_slab_raise_ground_shoes_flush() {
        use sandbox_world::site_cast_sim::CIVIC_PLAZA_MASONRY_SLAB_Y;
        use worldgen::{PlazaSurfaceKind, PlazaSurfaceSample};

        // 1. Non-zero DEM `plaza.base_y` + `slab_raise_m` MUST NEVER be skipped!
        let dem_slab = PlazaSurfaceSample {
            kind: PlazaSurfaceKind::PlazaMasonrySlab,
            surface_y: 18.40 + CIVIC_PLAZA_MASONRY_SLAB_Y,
            slab_raise_m: CIVIC_PLAZA_MASONRY_SLAB_Y,
            base_y: 18.40,
            walkable: true,
        };
        let grounded_dem = resolve_plaza_grounded_y_from_sample(dem_slab, 18.40, 18.40);
        assert!(
            (grounded_dem - (18.40 + CIVIC_PLAZA_MASONRY_SLAB_Y + 0.002)).abs() < 1e-4,
            "non-zero DEM plaza.base_y + slab_raise_m must sit flush on slab top, got {grounded_dem}"
        );

        // 2. Non-zero DEM `PlazaOctagonApron` gets the +12 mm bevel clearance over `base_y + slab_raise_m`.
        let dem_apron = PlazaSurfaceSample {
            kind: PlazaSurfaceKind::PlazaOctagonApron,
            surface_y: 14.25 + 0.255,
            slab_raise_m: 0.255,
            base_y: 14.25,
            walkable: true,
        };
        let grounded_apron = resolve_plaza_grounded_y_from_sample(dem_apron, 14.20, 14.20);
        assert!(
            (grounded_apron - (14.25 + 0.255 + 0.012)).abs() < 1e-4,
            "non-zero DEM octagon apron must clear 0.255 m + 12 mm, got {grounded_apron}"
        );

        // 3. Relative-to-DEM `CivicPlaza` (`base_y == 0.0`) on elevated DEM `raw_ty = 12.8 m`
        //    lifts flush onto `raw_ty + slab_raise_m + 0.002` (never sinking -24.7 cm!).
        let rel_plaza = PlazaSurfaceSample {
            kind: PlazaSurfaceKind::PlazaMasonrySlab,
            surface_y: CIVIC_PLAZA_MASONRY_SLAB_Y,
            slab_raise_m: CIVIC_PLAZA_MASONRY_SLAB_Y,
            base_y: 0.0,
            walkable: true,
        };
        let grounded_rel = resolve_plaza_grounded_y_from_sample(rel_plaza, 12.80, 12.80);
        assert!(
            (grounded_rel - (12.80 + CIVIC_PLAZA_MASONRY_SLAB_Y + 0.002)).abs() < 1e-4,
            "relative CivicPlaza on elevated DEM must add raw_ty + slab_raise_m, got {grounded_rel}"
        );

        // 4. Non-walkable plaza obstacle falls back to `slab_base + CIVIC_PLAZA_MASONRY_SLAB_Y`
        //    (never sinking below slab AND never catapulting actors onto 3 m clock steles!).
        let stele = PlazaSurfaceSample {
            kind: PlazaSurfaceKind::FountainOrParapetObstacle,
            surface_y: 12.80 + 2.96,
            slab_raise_m: 2.96,
            base_y: 12.80,
            walkable: false,
        };
        let grounded_obs = resolve_plaza_grounded_y_from_sample(stele, 12.80, 12.80);
        assert!(
            (grounded_obs - (12.80 + CIVIC_PLAZA_MASONRY_SLAB_Y)).abs() < 1e-4,
            "non-walkable plaza obstacle must ground at slab level without sinking or catapulting, got {grounded_obs}"
        );

        // 5. Flat terrain preserves exact street slope / walkable surface Y untouched.
        let flat = PlazaSurfaceSample::flat_terrain(9.35);
        assert!((resolve_plaza_grounded_y_from_sample(flat, 9.35, 9.45) - 9.45).abs() < 1e-5);

        // 6. Live v400 Civic Commons Plaza (`seed 42`): root grounding & dual-foot ground delta
        //    sampling agree to < 1.5 cm (`0` -24 cm shin/knee drop!).
        let mut features = worldgen::regional::WorldFeatures::for_version(
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
        );
        features.urban_planning_v1 = true;
        let world = Sandbox::new_region_with_features(
            42,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            features,
        )
        .expect("v400 regional world");
        if let WorldSource::Region(region) = world.worldgen()
            && let Some(plaza_site) =
                region.first_third_place(worldgen::regional::ThirdPlaceKind::CivicPlaza)
        {
            let wx = plaza_site.spawn_point.x as f32 + 3.25;
            let wz = plaza_site.spawn_point.y as f32 - 3.15;
            let ro_pt = plaza_site.spawn_point.chunk().origin();
            let ro = ground(ro_pt);
            let raw_ty = crate::assembly_view::terrain_y(
                &world,
                ro_pt,
                wx - ro_pt.x as f32,
                wz - ro_pt.y as f32,
            );
            let grounded_y = resolve_outdoor_actor_grounded_y(&world, ro_pt, wx, wz, 0.0);
            assert!(
                grounded_y >= raw_ty + CIVIC_PLAZA_MASONRY_SLAB_Y - 1e-3,
                "live v400 CivicPlaza actor must ground >= raw_ty ({raw_ty}) + slab ({CIVIC_PLAZA_MASONRY_SLAB_Y}), got {grounded_y}"
            );
            let mut exp = Expedition::test_instance(world);
            exp.render_origin = ro_pt;
            let actor_local = Vec3::new(wx - ro.x, grounded_y, wz - ro.z);
            let mut scratch = sandbox_world::site_cast_sim::CrowdGroundingScratch::default();
            let (dy_l, dy_r, _, _) = sample_dual_foot_ground_deltas(
                Some(&exp),
                &mut scratch,
                actor_local,
                0.0,
                ActorPosture::IdleRelaxed,
                0.0,
                0.0,
            );
            assert!(
                dy_l > -0.04 && dy_r > -0.04,
                "dual-foot ground deltas on v400 CivicPlaza must not sink knees/ankles: dy_l={dy_l:.3}, dy_r={dy_r:.3}"
            );
        }
    }

    #[test]
    fn wave12_g_w12_3_seated_sweater_and_rain_slicker_cull_straddling_inner_triangles() {
        // 1. Closed hip-length outer layers (26..=29, 31, 33) and long coats/rain slickers
        //    (24, 25, 30, 32) BOTH enforce vertex-inclusive (`any_vertex = true`) bottom culling
        //    covering up to `1.35 m` (including carpenter overalls bibs).
        for coat in [24usize, 25, 30, 32] {
            let (bucket, range, any_v) = bottom_cull_spec_for_outer(Some(coat));
            assert_eq!(bucket, 1);
            assert_eq!(
                range,
                Some((LONG_COAT_BOTTOM_CULL_Y_M, BOTTOM_UPPER_CULL_MAX_Y_M))
            );
            assert!(
                any_v,
                "long coat/rain slicker {coat} must use vertex-inclusive bottom cull"
            );
        }
        for jacket in [26usize, 27, 28, 29, 31, 33] {
            let (bucket, range, any_v) = bottom_cull_spec_for_outer(Some(jacket));
            assert_eq!(bucket, 2);
            assert_eq!(
                range,
                Some((CLOSED_OUTER_BOTTOM_CULL_Y_M, BOTTOM_UPPER_CULL_MAX_Y_M))
            );
            assert!(
                any_v,
                "closed outer sweater/parka {jacket} must use vertex-inclusive bottom cull"
            );
        }
        assert_eq!(bottom_cull_spec_for_outer(None), (0, None, false));
        assert_eq!(bottom_cull_spec_for_outer(Some(35)), (0, None, false));

        // 2. Seated sweater/parka & rain-slicker regression: straddling glute/lumbar triangle
        //    (`y = 0.69..0.88`) MUST be culled under closed sweaters (`0.68 m` floor), straddling
        //    mid-thigh/knee triangle (`y = 0.42..0.60`) MUST be culled under rain slickers
        //    (`0.38 m` floor), while lower calf/ankle trouser triangles below `0.38 m` stay intact!
        assert!((CLOSED_OUTER_BOTTOM_CULL_Y_M - 0.68).abs() < 1e-4);
        assert!((LONG_COAT_BOTTOM_CULL_Y_M - 0.38).abs() < 1e-4);
        let mut trouser_mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        trouser_mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                // Tri 0: straddling seated glute/lumbar triangle (0.69..0.88) -> CULLED under jacket & slicker!
                [0.00, 0.69, -0.116],
                [0.08, 0.78, -0.121],
                [-0.08, 0.88, -0.118],
                // Tri 1: straddling rain-slicker knee/thigh triangle (0.42..0.60) -> CULLED under slicker, KEPT under jacket!
                [0.10, 0.42, -0.050],
                [0.14, 0.52, -0.048],
                [0.08, 0.60, -0.045],
                // Tri 2: visible lower calf/ankle trouser below 0.38 m -> KEPT under both!
                [0.10, 0.16, -0.040],
                [0.14, 0.26, -0.040],
                [0.08, 0.35, -0.040],
            ],
        );
        trouser_mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, -1.0]; 9]);
        trouser_mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; 9]);
        trouser_mesh.insert_indices(Indices::U32(vec![0, 1, 2, 3, 4, 5, 6, 7, 8]));

        let (_, jacket_range, jacket_any) = bottom_cull_spec_for_outer(Some(31));
        let under_jacket = prepare_clean_wardrobe_mesh_ext(
            &trouser_mesh,
            0.0035,
            (0.06, 1.03),
            jacket_range,
            jacket_any,
            None,
            0.0,
            false,
        );
        let Some(Indices::U32(kept_jacket)) = under_jacket.indices() else {
            panic!("expected U32 indices");
        };
        assert_eq!(
            kept_jacket.as_slice(),
            &[3, 4, 5, 6, 7, 8],
            "seated sweater/parka (`0.68 m` floor) must cull straddling lumbar/glute triangle [0,1,2]"
        );

        let (_, slicker_range, slicker_any) = bottom_cull_spec_for_outer(Some(30));
        let under_slicker = prepare_clean_wardrobe_mesh_ext(
            &trouser_mesh,
            0.0020,
            (0.06, 1.03),
            slicker_range,
            slicker_any,
            None,
            0.0,
            false,
        );
        let Some(Indices::U32(kept_slicker)) = under_slicker.indices() else {
            panic!("expected U32 indices");
        };
        assert_eq!(
            kept_slicker.as_slice(),
            &[6, 7, 8],
            "rain slicker (`0.38 m` floor) must cull both glute [0,1,2] and knee/thigh [3,4,5] triangles while keeping lower calf [6,7,8]"
        );

        // 2b. Seated outer-sweater lumbar/glute shell expansion pushes lumbar/glute vertices by
        //     +24 mm (`>= +22 mm`) while tapering smoothly back to +16 mm on the upper torso.
        let mut sweater_mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        sweater_mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [0.0, 0.85, -0.140], // Seated lumbar/glute zone -> +24 mm!
                [0.0, 0.80, -0.145], // Downward-curving glute hem (n.y = -0.90) -> still pushed +24 mm!
                [0.0, 1.24, -0.130], // Upper back above lumbar fade -> standard +16 mm!
            ],
        );
        sweater_mesh.insert_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            vec![[0.0, 0.0, -1.0], [0.0, -0.90, -0.435], [0.0, 0.0, -1.0]],
        );
        sweater_mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; 3]);
        sweater_mesh.insert_indices(Indices::U32(vec![0, 1, 2]));
        inflate_wardrobe_mesh_positions_ext(
            &mut sweater_mesh,
            0.0160,
            (0.44, 1.54),
            0.0,
            SEATED_OUTER_LUMBAR_INFLATE_M,
        );
        let Some(VertexAttributeValues::Float32x3(sw_pos)) =
            sweater_mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("expected positions");
        };
        assert!(
            (-0.140 - sw_pos[0][2]) >= 0.022 && (-0.140 - sw_pos[0][2]) <= 0.025,
            "seated lumbar shell offset must be +22..24 mm, got {:.1} mm",
            (-0.140 - sw_pos[0][2]) * 1000.0
        );
        assert!(
            (-0.145 - sw_pos[1][2]) >= 0.022,
            "downward-facing glute hem must also expand >= +22 mm when seated, got {:.1} mm",
            (-0.145 - sw_pos[1][2]) * 1000.0
        );
        assert!(
            ((-0.130 - sw_pos[2][2]) - 0.016).abs() < 1e-3,
            "upper torso above lumbar fade must stay at tailored +16 mm, got {:.1} mm",
            (-0.130 - sw_pos[2][2]) * 1000.0
        );

        // 2c. Exact hem plane-clipping + seated rear-lumbar cull preserves full front-thigh &
        //     below-hem leg continuity (`0` gaps) while leaving `0` vertices above clip plane
        //     and `0` rear lumbar/glute triangles touching `>= 0.68 m` when seated!
        let mut tall_trouser = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        tall_trouser.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                // Rear glute/thigh triangle spanning 0.50..0.84 (z = -0.11) -> CULLED when seated!
                [0.08, 0.50, -0.11],
                [0.14, 0.50, -0.11],
                [0.10, 0.84, -0.11],
                // Front thigh triangle spanning 0.48..0.84 (z = +0.11) -> CLIPPED cleanly at y = 0.788 (0 gap!)
                [0.08, 0.48, 0.11],
                [0.14, 0.48, 0.11],
                [0.10, 0.84, 0.11],
            ],
        );
        tall_trouser.insert_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            vec![
                [0.0, 0.0, -1.0],
                [0.0, 0.0, -1.0],
                [0.0, 0.0, -1.0],
                [0.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
        );
        tall_trouser.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; 6]);
        tall_trouser.insert_indices(Indices::U32(vec![0, 1, 2, 3, 4, 5]));
        clip_and_tuck_wardrobe_bottom_mesh(
            &mut tall_trouser,
            0.788,
            CLOSED_OUTER_BOTTOM_CULL_Y_M,
            0.010,
            Some(CLOSED_OUTER_BOTTOM_CULL_Y_M),
            true,
        );
        let Some(VertexAttributeValues::Float32x3(ct_pos)) =
            tall_trouser.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("expected positions");
        };
        let Some(Indices::U32(ct_idx)) = tall_trouser.indices() else {
            panic!("expected U32 indices");
        };
        assert!(
            !ct_idx.is_empty(),
            "front thigh below hem must stay visible with 0 gap"
        );
        let mut max_front_y = 0.0_f32;
        for tri in ct_idx.chunks_exact(3) {
            let cz = (ct_pos[tri[0] as usize][2]
                + ct_pos[tri[1] as usize][2]
                + ct_pos[tri[2] as usize][2])
                / 3.0;
            assert!(
                cz > 0.05,
                "seated back-lumbar/side-hip triangle (z={cz:.3}) touching >= 0.68 m must be fully culled"
            );
            for &vi in tri {
                let y = ct_pos[vi as usize][1];
                assert!(
                    y <= 0.788 + 1e-4,
                    "clipped trouser vertex must stay <= 0.788 m, got {y:.4}"
                );
                max_front_y = max_front_y.max(y);
            }
        }
        assert!(
            (max_front_y - 0.788).abs() < 1e-3,
            "clipped front thigh must meet sweater hem at 0.788 m with 0 gap, got {max_front_y:.3}"
        );

        // 3. Body skin occlusion continuously culls waist-straddling (0.97..1.01) & thigh-straddling
        //    (0.57..0.63) body triangles while keeping vertex count bit-exact for LOD0 morph targets!
        let mut body_mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        body_mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                // Waist-straddling skin tri (0.96..1.02)
                [0.0, 0.96, -0.10],
                [0.06, 0.99, -0.10],
                [-0.06, 1.02, -0.10],
                // Thigh-straddling skin tri (0.56..0.63)
                [0.10, 0.56, -0.05],
                [0.14, 0.60, -0.05],
                [0.08, 0.63, -0.05],
                // Exposed head/neck skin above 1.48 m (MUST be kept!)
                [0.0, 1.50, 0.05],
                [0.04, 1.54, 0.05],
                [-0.04, 1.54, 0.05],
            ],
        );
        body_mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, -1.0]; 9]);
        body_mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; 9]);
        body_mesh.insert_indices(Indices::U32(vec![0, 1, 2, 3, 4, 5, 6, 7, 8]));

        let culled_body = build_occluded_cc0_body_mesh_for_lod(&body_mesh, 0x07 | 0x80, false);
        assert_eq!(culled_body.count_vertices(), 9);
        let Some(Indices::U32(kept_body)) = culled_body.indices() else {
            panic!("expected U32 indices");
        };
        assert_eq!(
            kept_body.as_slice(),
            &[6, 7, 8],
            "continuous torso+pelvis+leg body occlusion must remove waist & thigh straddling skin tris"
        );

        // 4. OGC rain-slicker pin sanitizer + inflation preserves valid upper pins while repairing
        //    stray `pin = 1.0` hem-corner vertices (`y < 0.65`) and keeping +16 mm clearance!
        let mut slicker_mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        slicker_mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [-0.25, 0.539, 0.02], // Stray pin=1.0 hem corner -> sanitized to 0.28!
                [-0.20, 0.65, -0.12],
                [-0.18, 1.00, -0.14], // Valid upper waist pin=1.0 -> preserved!
            ],
        );
        slicker_mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[-0.8, 0.0, -0.6]; 3]);
        slicker_mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; 3]);
        slicker_mesh.insert_attribute(
            Mesh::ATTRIBUTE_COLOR,
            vec![
                [1.0_f32, 0.66, 0.50, 0.20],
                [0.35_f32, 0.66, 0.50, 0.20],
                [1.0_f32, 0.66, 0.50, 0.20],
            ],
        );
        slicker_mesh.insert_indices(Indices::U32(vec![0, 1, 2]));
        sanitize_ogc_long_coat_hem_pins(&mut slicker_mesh);
        inflate_wardrobe_mesh_positions(&mut slicker_mesh, 0.0160, (0.44, 1.54), 0.0);
        let ogc_data = build_ogc_cloth_data_from_mesh(&slicker_mesh, 7)
            .expect("inflated slicker mesh must retain COLOR_0 for OGC extraction");
        assert!(ogc_data.has_free_cloth);
        assert!(
            ogc_data.vertices[0].pos[3] > 0.65,
            "sanitized hem vertex must be free cloth (inv_mass ~0.72), got {}",
            ogc_data.vertices[0].pos[3]
        );
        assert!(
            ogc_data.vertices[2].pos[3] <= 1e-5,
            "upper waist pin=1.0 must remain rigidly pinned, got {}",
            ogc_data.vertices[2].pos[3]
        );
        assert!(
            ogc_data.vertices[1].rest_pos[0] <= -0.212,
            "OGC rest_pos must preserve +16 mm outward shell clearance, got x={}",
            ogc_data.vertices[1].rest_pos[0]
        );
    }

    #[test]
    fn wave12_iter2_sg1_civic_plaza_flagstones_drape_terrain_omit_basin_and_align_grounding() {
        use crate::assembly_view::FLOOR;
        use sandbox_world::site_cast_sim::CIVIC_PLAZA_MASONRY_SLAB_Y;
        use worldgen::{PlazaSurfaceKind, PlazaSurfaceSample};

        // 1. Synthetic negative coastal DEM (`terrain_y ≈ -0.35 m` with subtle slope) AND positive
        //    hillside DEM (`+12.80 m`): `CivicPlazaFlagstones2K` tracks per-vertex `terrain_y + FLOOR + 0.202`,
        //    omits EVERY triangle inside the `r = 2.74 m` central basin octagon, and aligns within
        //    `< 1 cm` of `resolve_plaza_grounded_y_from_sample`!
        let w = 16.0_f32;
        let d = 16.0_f32;
        let cx = w * 0.5;
        let cz = d * 0.5;
        for base_dem in [-0.35_f32, 0.0_f32, 12.80_f32] {
            let slope_fn = |lx: f32, lz: f32| base_dem + (lx - cx) * 0.012 - (lz - cz) * 0.008;
            let anchor_y = slope_fn(cx, cz);
            let mesh =
                build_draped_civic_plaza_flagstone_mesh(w, d, 0.202, 2.05, anchor_y, slope_fn);
            let Some(VertexAttributeValues::Float32x3(pos)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("expected flagstone positions");
            };
            let Some(Indices::U32(indices)) = mesh.indices() else {
                panic!("expected U32 indices");
            };
            assert!(
                !indices.is_empty(),
                "draped flagstone mesh must emit perimeter/quadrant triangles"
            );

            // Verify zero triangles enter the central r = 2.74 m reflecting water basin octagon,
            // AND every emitted vertex sits at exact `terrain_y(lx, lz) + FLOOR + 0.202`.
            for tri in indices.chunks_exact(3) {
                let p0 = pos[tri[0] as usize];
                let p1 = pos[tri[1] as usize];
                let p2 = pos[tri[2] as usize];
                for p in [p0, p1, p2] {
                    assert!(
                        !civic_plaza_point_in_basin_cutout(p[0] - cx, p[2] - cz, 2.74),
                        "flagstone vertex ({:.3}, {:.3}) intrudes inside r=2.74 m reflecting basin!",
                        p[0] - cx,
                        p[2] - cz
                    );
                    let world_y = FLOOR + anchor_y + p[1];
                    let expected_y = slope_fn(p[0], p[2]) + FLOOR + 0.202;
                    assert!(
                        (world_y - expected_y).abs() < 1e-4,
                        "flagstone vertex world_y ({world_y:.4}) must match terrain_y+FLOOR+0.202 ({expected_y:.4})"
                    );
                }
                let mx = (p0[0] + p1[0] + p2[0]) / 3.0 - cx;
                let mz = (p0[2] + p1[2] + p2[2]) / 3.0 - cz;
                assert!(
                    !civic_plaza_point_in_basin_cutout(mx, mz, 2.74),
                    "flagstone triangle centroid ({mx:.3}, {mz:.3}) intrudes inside r=2.74 m basin!"
                );
            }

            // Grounded actor Y on this terrain-relative CivicPlaza aligns within < 1 cm of draped flagstone top!
            let test_lx = 11.75_f32;
            let test_lz = 9.35_f32;
            let raw_ty = slope_fn(test_lx, test_lz);
            let flagstone_top_y = raw_ty + FLOOR + 0.202;
            let rel_sample = PlazaSurfaceSample {
                kind: PlazaSurfaceKind::PlazaMasonrySlab,
                surface_y: CIVIC_PLAZA_MASONRY_SLAB_Y,
                slab_raise_m: CIVIC_PLAZA_MASONRY_SLAB_Y,
                base_y: 0.0,
                walkable: true,
            };
            let grounded_y = resolve_plaza_grounded_y_from_sample(rel_sample, raw_ty, raw_ty);
            let delta_cm = (grounded_y - flagstone_top_y).abs() * 100.0;
            assert!(
                delta_cm < 1.0 && grounded_y >= flagstone_top_y,
                "grounded actor Y ({grounded_y:.4}) must align within <1 cm above draped flagstones ({flagstone_top_y:.4}) at DEM {base_dem:.2}, delta={delta_cm:.2} cm"
            );
        }

        // 2. Live Seed 42 v400 Civic Commons Plaza: verify draped `CivicPlazaFlagstones2K` tracks
        //    live Seed 42 `terrain_y`, omits central r = 2.74 m basin triangles, and aligns within
        //    `< 1 cm` of `resolve_outdoor_actor_grounded_y` & `sample_dual_foot_ground_deltas`!
        let mut features = worldgen::regional::WorldFeatures::for_version(
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
        );
        features.urban_planning_v1 = true;
        let world = Sandbox::new_region_with_features(
            42,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            features,
        )
        .expect("v400 Seed 42 regional world");
        let (plaza_min, plaza_spawn, pw, pd, anchor_y) = {
            let WorldSource::Region(region) = world.worldgen() else {
                panic!("expected regional world");
            };
            let plaza_site = region
                .first_third_place(worldgen::regional::ThirdPlaceKind::CivicPlaza)
                .expect("Seed 42 CivicPlaza");
            let (wi, di) = plaza_site.kind.footprint_m();
            let ay = third_place_2k_anchor_base_y(&world, plaza_site);
            (
                plaza_site.min,
                plaza_site.spawn_point,
                wi as f32,
                di as f32,
                ay,
            )
        };
        let live_mesh =
            build_draped_civic_plaza_flagstone_mesh(pw, pd, 0.202, 2.05, anchor_y, |lx, lz| {
                crate::assembly_view::terrain_y(&world, plaza_min, lx - 0.5, lz - 0.5)
            });
        let Some(VertexAttributeValues::Float32x3(lpos)) =
            live_mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("expected live positions");
        };
        let Some(Indices::U32(lidx)) = live_mesh.indices() else {
            panic!("expected live U32 indices");
        };
        assert!(!lidx.is_empty());
        for tri in lidx.chunks_exact(3) {
            for &vi in tri {
                let p = lpos[vi as usize];
                assert!(
                    !civic_plaza_point_in_basin_cutout(p[0] - pw * 0.5, p[2] - pd * 0.5, 2.74),
                    "Seed 42 flagstone vertex intrudes inside r=2.74 m central basin"
                );
            }
        }

        let ro_pt = plaza_spawn.chunk().origin();
        let ro = ground(ro_pt);
        let mut exp = Expedition::test_instance(world);
        exp.render_origin = ro_pt;
        let mut scratch = sandbox_world::site_cast_sim::CrowdGroundingScratch::default();

        // Check multiple walkable flagstone coordinates across Seed 42 CivicPlaza (including
        // the Plate B PlazaCouncilHuddle center).
        let sample_points = [
            (plaza_spawn.x as f32 + 3.25, plaza_spawn.y as f32 - 3.15),
            (
                plaza_min.x as f32 - 0.5 + 12.2,
                plaza_min.y as f32 - 0.5 + 5.2,
            ),
            (
                plaza_min.x as f32 - 0.5 + 4.0,
                plaza_min.y as f32 - 0.5 + 12.0,
            ),
        ];
        for (wx, wz) in sample_points {
            let lx = wx - (plaza_min.x as f32 - 0.5);
            let lz = wz - (plaza_min.y as f32 - 0.5);
            let ty = crate::assembly_view::terrain_y(&exp.world, plaza_min, lx - 0.5, lz - 0.5);
            let draped_top_y = ty + FLOOR + 0.202;
            let grounded_y = resolve_outdoor_actor_grounded_y(
                &exp.world,
                ro_pt,
                wx,
                wz,
                CIVIC_PLAZA_MASONRY_SLAB_Y,
            );
            let diff = (grounded_y - draped_top_y).abs();
            assert!(
                diff < 0.01 && grounded_y >= draped_top_y - 1e-4,
                "Seed 42 CivicPlaza actor ({wx:.2}, {wz:.2}) grounded_y={grounded_y:.4} must align within <1 cm of draped flagstones ({draped_top_y:.4}, ty={ty:.4}), diff={diff:.4}"
            );
            let actor_local = Vec3::new(wx - ro.x, grounded_y, wz - ro.z);
            let (dy_l, dy_r, _, _) = sample_dual_foot_ground_deltas(
                Some(&exp),
                &mut scratch,
                actor_local,
                0.0,
                ActorPosture::IdleRelaxed,
                0.0,
                0.0,
            );
            assert!(
                dy_l.abs() < 0.025 && dy_r.abs() < 0.025,
                "Seed 42 dual-foot ground deltas must stay within 2.5 cm of draped flagstones: dy_l={dy_l:.4}, dy_r={dy_r:.4}"
            );
        }
    }

    #[test]
    fn openpbr_wardrobe_hair_and_skin_materials_preserve_floors_anisotropy_and_tailoring_ao() {
        use bevy::asset::RenderAssetUsages;
        use bevy::mesh::PrimitiveTopology;

        let dummy = CharacterPbrTextures {
            diffuse: Handle::default(),
            normal: Handle::default(),
            arm: Handle::default(),
        };

        // 1. Dark garments honor GARMENT_DARK_ALBEDO_LINEAR_FLOOR >= 0.048 & bind all PBR textures.
        let wool_mat = build_openpbr_garment_material(
            Color::srgb(0.02, 0.02, 0.03),
            FabricWeaveKind::WoolFelt,
            &dummy,
        );
        let wool_lin = wool_mat.base_color.to_linear();
        assert!(
            wool_lin.red >= GARMENT_DARK_ALBEDO_LINEAR_FLOOR - 1e-5
                && wool_lin.green >= GARMENT_DARK_ALBEDO_LINEAR_FLOOR - 1e-5
                && wool_lin.blue >= GARMENT_DARK_ALBEDO_LINEAR_FLOOR - 1e-5,
            "dark wool garment must stay >= GARMENT_DARK_ALBEDO_LINEAR_FLOOR"
        );
        assert!(wool_mat.base_color_texture.is_some());
        assert!(wool_mat.normal_map_texture.is_some());
        assert!(wool_mat.metallic_roughness_texture.is_some());
        assert!(wool_mat.occlusion_texture.is_some());
        assert_eq!(wool_mat.metallic, 0.0);

        // Leather footwear retains crisper semi-gloss clearcoat & lower roughness multiplier than matte wool.
        let leather_mat = build_openpbr_footwear_material(Color::srgb(0.10, 0.07, 0.06), &dummy);
        assert!(
            leather_mat.clearcoat > wool_mat.clearcoat + 0.08
                && leather_mat.clearcoat_perceptual_roughness
                    < wool_mat.clearcoat_perceptual_roughness - 0.40
                && leather_mat.perceptual_roughness < wool_mat.perceptual_roughness,
            "leather footwear must retain semi-gloss specular contrast against matte woven fabrics"
        );

        // Hair preserves HAIR_ALPHA_MASK_CUTOFF = 0.52 and enables strong strand anisotropy.
        let aniso_h = Handle::default();
        let hair_mat =
            build_openpbr_hair_material(Color::srgb(0.05, 0.04, 0.04), &dummy, Some(&aniso_h));
        assert_eq!(hair_mat.alpha_mode, AlphaMode::Mask(HAIR_ALPHA_MASK_CUTOFF));
        assert!(
            hair_mat.anisotropy_strength >= 0.60 && hair_mat.anisotropy_texture.is_some(),
            "hair material must bind KHR strand anisotropy"
        );
        assert!(
            hair_mat.reflectance >= 0.35 && hair_mat.clearcoat >= 0.10,
            "hair material must retain layered cuticle highlight breakup instead of flat matte clay"
        );

        // 2. Tailoring seam & fold AO produces non-flat vertex-color contrast between collar/waist/hem
        //    and chest center while preserving exact vertex count.
        let mut shirt = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        shirt.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [0.012, 1.44, 0.09], // Collar + placket seam
                [0.10, 1.32, 0.10],  // Mid chest
                [0.185, 1.26, 0.02], // Under-armpit / armhole seam
                [0.05, 1.01, 0.09],  // Bottom hem stitch
            ],
        );
        shirt.insert_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            vec![
                [0.0, 0.2, 0.98],
                [0.0, 0.3, 0.95],
                [0.4, -0.8, 0.4],
                [0.0, -0.1, 0.99],
            ],
        );
        bake_garment_tailoring_ao_colors(&mut shirt, 2); // garment_02_oxford_shirt
        let Some(VertexAttributeValues::Float32x4(garment_cols)) =
            shirt.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("bake_garment_tailoring_ao_colors must populate COLOR_0");
        };
        assert_eq!(garment_cols.len(), 4);
        assert!(
            garment_cols[2][0] < garment_cols[1][0] - 0.08,
            "armpit/armhole seam must shade darker than mid-chest (armpit={:.3}, chest={:.3})",
            garment_cols[2][0],
            garment_cols[1][0]
        );
        assert!(
            garment_cols[3][0] < garment_cols[1][0] - 0.06,
            "hem stitch must shade darker than mid-chest (hem={:.3}, chest={:.3})",
            garment_cols[3][0],
            garment_cols[1][0]
        );

        // 3. Skin anatomical micro-shading modulates eye-socket, cheek warmth, and neck shadow
        //    without mutating vertex count or indices.
        let mut body = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        body.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            vec![
                [0.034, 1.595, 0.085], // Orbital eye socket
                [0.048, 1.564, 0.082], // Upper cheek
                [0.0, 1.468, 0.052],   // Submental neck shadow
            ],
        );
        body.insert_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            vec![[0.0, 0.0, 1.0], [0.2, 0.2, 0.96], [0.0, -0.55, 0.83]],
        );
        body.insert_indices(Indices::U32(vec![0, 1, 2]));
        apply_skin_anatomical_micro_shading(&mut body);
        assert_eq!(body.count_vertices(), 3);
        let Some(VertexAttributeValues::Float32x4(skin_cols)) =
            body.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("apply_skin_anatomical_micro_shading must populate COLOR_0");
        };
        assert!(
            skin_cols[0][0] < skin_cols[1][0] - 0.08,
            "orbital eye socket must shade deeper than upper cheek (socket={:.3}, cheek={:.3})",
            skin_cols[0][0],
            skin_cols[1][0]
        );
        assert!(
            skin_cols[2][0] < skin_cols[1][0] - 0.10,
            "under-chin neck hollow must shade deeper than cheek (neck={:.3}, cheek={:.3})",
            skin_cols[2][0],
            skin_cols[1][0]
        );
        assert!(
            skin_cols[1][0] > skin_cols[1][2] + 0.02,
            "upper cheek must carry subtle warm hemoglobin tint (r={:.3}, b={:.3})",
            skin_cols[1][0],
            skin_cols[1][2]
        );
    }
}
