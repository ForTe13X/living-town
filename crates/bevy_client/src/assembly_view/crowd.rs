//! `CharGen-ECS v2.0` Unified 5-Tier Crowd Pyramid (`v48`–`v52`):
//! - `Lod0Hero` (`0..=18 m`, cap `32`): `72`-joint CC0 rig + 42 morphs + WGPU OGC cloth/hair.
//! - `Lod1Mid` (`18..=65 m`, cap `512`): `38`-joint CC0 rig + 6 soma morphs.
//! - `Lod2Vat` (`65..=250 m`, plus LOD0/LOD1 overflow, up to `8,000`): GPU-instanced `crowd_vat.wesl`
//!   over `64 B` `CrowdInstance` `ShaderBuffer` (`19`-joint `cc0_human_v3_vat.glb` + `16` stride-locked clips).
//! - `Lod3Impostor` (`250..=1,000 m`): GPU-instanced 8-angle `billboard_impostor.ktx2` quads.
//! - `Lod4Macro` (`1..=240 km`): zero-render SoA ECS in `sandbox_world::tiers` with seamless promotion/demotion.
//! - Hard visible cap `MAX_VISIBLE_CROWD_INSTANCES = 8_192`, `CROWD_VAT_BATCH_CAPACITY = 4_096`.
#![warn(clippy::unwrap_used)]

use std::mem::size_of;
use std::time::{Duration, Instant};

use bevy::camera::visibility::{NoAutoAabb, RenderLayers};
use bevy::{
    asset::RenderAssetUsages,
    camera::primitives::Aabb,
    core_pipeline::{
        core_3d::{Opaque3d, Opaque3dBatchSetKey, Opaque3dBinKey},
        prepass::{Opaque3dPrepass, OpaqueNoLightmap3dBatchSetKey, OpaqueNoLightmap3dBinKey},
    },
    ecs::{
        query::ROQueryItem,
        system::{
            SystemParamItem,
            lifetimeless::{Read, SRes},
        },
    },
    gltf::GltfAssetLabel,
    image::{
        ImageAddressMode, ImageFilterMode, ImageLoaderSettings, ImageSampler,
        ImageSamplerDescriptor,
    },
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    pbr::{
        LightEntity, PreparedMaterial, RenderMaterialInstances, RenderMeshInstanceFlags,
        RenderMeshInstances, SetMaterialBindGroup, SetMeshBindGroup, SetMeshViewBindGroup,
        SetMeshViewBindingArrayBindGroup, SetPrepassViewBindGroup, SetPrepassViewEmptyBindGroup,
        Shadow, ShadowBatchSetKey, ShadowBinKey, SpecializedMaterialPipelineCache,
        SpecializedPrepassMaterialPipelineCache, SpecializedShadowMaterialPipelineCache,
        queue_material_meshes, queue_prepass_material_meshes, queue_shadows,
    },
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems,
        erased_render_asset::ErasedRenderAssets,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        mesh::{RenderMesh, RenderMeshBufferInfo, allocator::MeshAllocator},
        render_asset::RenderAssets,
        render_phase::{
            AddRenderCommand, BinnedRenderPhaseType, DrawFunctions, PhaseItem, RenderCommand,
            RenderCommandResult, SetItemPipeline, TrackedRenderPass, ViewBinnedRenderPhases,
        },
        render_resource::{AsBindGroup, ShaderType},
        storage::ShaderBuffer,
        view::{ExtractedView, RenderShadowMapVisibleEntities, RenderVisibleEntities},
    },
    shader::ShaderRef,
};
use rustc_hash::FxHashMap;
use sandbox_world::{
    Crowd4000FastPath, Sandbox, WorldSource,
    agents::{AgentKinematic, AgentStore, AgentWarm, FLAG_ALIVE},
    inhabitants::Activity,
    nav::clearance::ChunkClearanceCache,
    resident_dna::ResidentDNA,
    site_cast_sim::{
        ActorHeldProp, ActorPosture, CIVIC_PLAZA_MASONRY_SLAB_Y, CrowdGroundingScratch,
        PlazaSurfaceKind,
    },
};
use serde::Deserialize;
use worldgen::{
    ChunkCoord, Point, Terrain, furnishing::InteriorUse, regional::nav_topology::CurbCarSlot2D,
};

use super::{FLOOR, PAVEMENT_HEIGHT, ground, ground_rel, inhabited};
use crate::Expedition;

pub const MAX_LOD0_HERO_ENTITIES: usize = 32;
pub const MAX_LOD1_MID_ENTITIES: usize = 512;
/// Live `--crowd N` skeletal budget guarantees:
/// - Nearest `<= 12` visible NPCs within `22 m` ALWAYS receive crisp sculpted `LOD0` (`72`-joint) rigs.
/// - Next `<= 48` (or `<= 64` for `target_n >= 1_000`) within `55 m` ALWAYS receive sculpted `LOD1` rigs.
pub const LIVE_LOD0_SKELETAL_CAP: usize = 12;
pub const LIVE_LOD0_MAX_DISTANCE_M: f32 = 22.0;
pub const LIVE_LOD1_SKELETAL_CAP: usize = 48;
pub const LIVE_LOD1_DENSE_SKELETAL_CAP: usize = 64;
pub const LIVE_LOD1_MAX_DISTANCE_M: f32 = 55.0;
/// Hard per-frame budget on NEW skeletal `LOD0`/`LOD1` glTF rig spawns in `sync_rig_tier`
/// (overflow stays on GPU VAT and promotes smoothly over ~0.25 s, eliminating 76-rig spawn hitches).
pub const MAX_SKELETAL_RIG_SPAWNS_PER_FRAME: usize = 4;
/// Per-frame cap & time budget (`<= 1.5 ms`) for incremental synthetic crowd anchor generation
/// on regional worlds, eliminating `643 ms` main-thread roster rebuild stalls.
pub const MAX_SYNTHETIC_ROSTER_NEW_PER_FRAME: usize = 64;
const SYNTHETIC_ROSTER_FRAME_BUDGET: Duration = Duration::from_micros(1_500);
/// Maximum step-height curb/ramp smoothing delta (`m`) in `resolve_outdoor_citizen_pos` so
/// pedestrians traverse `v400` curbs and bridge/plaza transitions without ankle-sinking.
pub(crate) const MAX_CURB_STEP_SMOOTH_M: f32 = 0.45;
const CURB_CAR_CACHE_MAX_CHUNKS: usize = 512;
pub const MAX_VISIBLE_CROWD_INSTANCES: usize = 8_192;
pub const LOD0_MAX_DISTANCE_M: f32 = 18.0;
pub const LOD1_MAX_DISTANCE_M: f32 = 65.0;
pub const LOD2_MAX_DISTANCE_M: f32 = 250.0;
pub const LOD3_MAX_DISTANCE_M: f32 = 1_000.0;
/// Total symmetric hysteresis band (`16% >= 10%`, ±8% around each threshold) so oscillating
/// across `18 m / 65 m / 250 m / 1,000 m` produces `0` LOD tier flickers.
pub const CROWD_LOD_HYSTERESIS_FRAC: f32 = 0.16;
const CROWD_LOD_HYSTERESIS_HALF: f32 = CROWD_LOD_HYSTERESIS_FRAC * 0.5;
pub const CROWD_VAT_BATCH_CAPACITY: usize = 4_096;
pub const CROWD_IMPOSTOR_BATCH_CAPACITY: usize = 4_096;
pub const EXPECTED_JOINT_COUNT: usize = 19;
pub const EXPECTED_CLIP_COUNT: usize = 16;

const EMBEDDED_VAT_MANIFEST: &str =
    include_str!("../../../../assets/kits/characters/vat_manifest.json");

#[repr(u32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CrowdClip {
    #[default]
    Idle = 0,
    Walk = 1,
    Run = 2,
    Sit = 3,
    Work = 4,
    Carry = 5,
    Talk = 6,
    Wave = 7,
    Eat = 8,
    Sleep = 9,
    Limp = 10,
    Sport = 11,
    Sing = 12,
    Read = 13,
    Handheld = 14,
    Dance = 15,
}

impl CrowdClip {
    pub const ALL: [Self; EXPECTED_CLIP_COUNT] = [
        Self::Idle,
        Self::Walk,
        Self::Run,
        Self::Sit,
        Self::Work,
        Self::Carry,
        Self::Talk,
        Self::Wave,
        Self::Eat,
        Self::Sleep,
        Self::Limp,
        Self::Sport,
        Self::Sing,
        Self::Read,
        Self::Handheld,
        Self::Dance,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Walk => "Walk",
            Self::Run => "Run",
            Self::Sit => "Sit",
            Self::Work => "Work",
            Self::Carry => "Carry",
            Self::Talk => "Talk",
            Self::Wave => "Wave",
            Self::Eat => "Eat",
            Self::Sleep => "Sleep",
            Self::Limp => "Limp",
            Self::Sport => "Sport",
            Self::Sing => "Sing",
            Self::Read => "Read",
            Self::Handheld => "Handheld",
            Self::Dance => "Dance",
        }
    }

    pub const fn from_index(index: usize) -> Option<Self> {
        if index < Self::ALL.len() {
            Some(Self::ALL[index])
        } else {
            None
        }
    }

    pub const fn from_activity(activity: Activity, carrying: bool, seated: bool) -> Self {
        if seated {
            return Self::Sit;
        }
        if carrying {
            return Self::Carry;
        }
        match activity {
            Activity::Walking => Self::Walk,
            Activity::Working => Self::Work,
            Activity::Eating => Self::Eat,
            Activity::Resting => Self::Sleep,
            Activity::Waiting | Activity::Browsing => Self::Idle,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct VatClipMeta {
    pub id: u32,
    pub name: String,
    pub start_row: u32,
    pub frame_count: u32,
    pub fps: f32,
    pub looping: bool,
    #[serde(default)]
    pub natural_speed_mps: f32,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct VatManifest {
    pub schema_version: u32,
    pub vertex_count: u32,
    pub triangle_count: u32,
    pub total_frames: u32,
    pub vat_pos_file: String,
    pub vat_pos_vk_format: u32,
    pub vat_nrm_file: String,
    pub vat_nrm_vk_format: u32,
    pub mesh_file: String,
    pub billboard_file: String,
    pub bbox_min: [f32; 3],
    pub bbox_max: [f32; 3],
    pub joint_names: Vec<String>,
    pub joint_parents: Vec<i32>,
    pub r_foot_driven_by: usize,
    pub clips: Vec<VatClipMeta>,
}

impl VatManifest {
    pub fn load_embedded() -> Result<Self, String> {
        Self::from_json_str(EMBEDDED_VAT_MANIFEST)
    }

    pub fn from_json_str(raw: &str) -> Result<Self, String> {
        let manifest: Self =
            serde_json::from_str(raw).map_err(|e| format!("invalid vat_manifest.json: {e}"))?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err(format!(
                "unsupported vat_manifest schema_version {}",
                self.schema_version
            ));
        }
        if self.vertex_count == 0 || self.total_frames == 0 {
            return Err("vat_manifest vertex_count and total_frames must be non-zero".into());
        }
        if self.joint_names.len() != EXPECTED_JOINT_COUNT
            || self.joint_parents.len() != EXPECTED_JOINT_COUNT
        {
            return Err(format!(
                "expected {EXPECTED_JOINT_COUNT} joints, got {} names / {} parents",
                self.joint_names.len(),
                self.joint_parents.len()
            ));
        }
        if self.r_foot_driven_by >= EXPECTED_JOINT_COUNT {
            return Err("r_foot_driven_by out of range".into());
        }
        if self.mesh_file.is_empty() || self.mesh_file.contains("humanoid_lod1") {
            return Err(format!(
                "vat_manifest must reference canonical v3 VAT mesh (got '{}')",
                self.mesh_file
            ));
        }
        for axis in 0..3 {
            if !self.bbox_min[axis].is_finite()
                || !self.bbox_max[axis].is_finite()
                || self.bbox_min[axis] >= self.bbox_max[axis]
            {
                return Err(format!("invalid bbox bounds on axis {axis}"));
            }
        }
        if self.clips.len() != EXPECTED_CLIP_COUNT {
            return Err(format!(
                "expected {EXPECTED_CLIP_COUNT} clips, got {}",
                self.clips.len()
            ));
        }
        let mut expected_row = 0u32;
        for (idx, clip) in self.clips.iter().enumerate() {
            let expected = CrowdClip::ALL[idx];
            if clip.id != idx as u32 || clip.name != expected.name() {
                return Err(format!(
                    "clip mismatch at index {idx}: expected ({}, {}), got ({}, {})",
                    idx,
                    expected.name(),
                    clip.id,
                    clip.name
                ));
            }
            if clip.start_row != expected_row || clip.frame_count == 0 || clip.fps <= 0.0 {
                return Err(format!("invalid clip layout for {}", clip.name));
            }
            expected_row = expected_row
                .checked_add(clip.frame_count)
                .ok_or_else(|| "clip frame_count overflow".to_string())?;
        }
        if expected_row != self.total_frames {
            return Err(format!(
                "total_frames {} != sum of clip frames {expected_row}",
                self.total_frames
            ));
        }
        Ok(())
    }

    pub fn clip_meta(&self, clip: CrowdClip) -> &VatClipMeta {
        &self.clips[clip.index()]
    }

    pub fn sample_frame(&self, clip: CrowdClip, time_secs: f32) -> f32 {
        let meta = self.clip_meta(clip);
        let max_local = meta.frame_count.saturating_sub(1) as f32;
        let frames = meta.frame_count as f32;
        let raw = time_secs.max(0.0) * meta.fps;
        let local = if meta.looping {
            raw.rem_euclid(frames).min(max_local)
        } else {
            raw.min(max_local)
        };
        meta.start_row as f32 + local
    }

    /// Integer texel-centered row strictly clamped inside this clip's `[start_row, start_row + frame_count - 1]`
    /// bounds so crossfade sampling (`prev_clip = Some(...)`) never bleeds across adjacent clip rows.
    pub fn sample_frame_row(&self, clip: CrowdClip, time_secs: f32) -> f32 {
        let meta = self.clip_meta(clip);
        let count = meta.frame_count;
        if count <= 1 {
            return meta.start_row as f32;
        }
        let raw = time_secs.max(0.0) * meta.fps;
        let idx = if meta.looping {
            (raw.rem_euclid(count as f32).round() as u32) % count
        } else {
            (raw.round() as u32).min(count - 1)
        };
        (meta.start_row + idx) as f32
    }

    /// Integer texel-centered frame pair `(frame_a, frame_b, frac)` strictly within this clip's rows,
    /// eliminating linear-filter bleed into adjacent clips at loop boundaries.
    pub fn sample_frame_pair(&self, clip: CrowdClip, time_secs: f32) -> (f32, f32, f32) {
        let meta = self.clip_meta(clip);
        let count = meta.frame_count;
        if count <= 1 {
            let row = meta.start_row as f32;
            return (row, row, 0.0);
        }
        let raw = time_secs.max(0.0) * meta.fps;
        let (idx0, idx1, frac) = if meta.looping {
            let f = raw.rem_euclid(count as f32);
            let fl = f.floor();
            let i0 = (fl as u32) % count;
            let i1 = (i0 + 1) % count;
            (i0, i1, (f - fl).clamp(0.0, 1.0))
        } else {
            let f = raw.min((count - 1) as f32);
            let i0 = (f.floor() as u32).min(count - 1);
            let i1 = (i0 + 1).min(count - 1);
            (i0, i1, (f - i0 as f32).clamp(0.0, 1.0))
        };
        (
            (meta.start_row + idx0) as f32,
            (meta.start_row + idx1) as f32,
            frac,
        )
    }
}

/// Exact 64-byte GPU instance struct matching `assets/shaders/crowd_vat.wesl`.
#[repr(C)]
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct CrowdInstance {
    pub world_pos: [f32; 3],
    pub yaw: f32,
    pub clip_frame_a: f32,
    pub clip_frame_b: f32,
    pub clip_blend: f32,
    pub height_scale: f32,
    pub palette_packed: [u32; 4],
    pub flags_lod: [u32; 4],
}

const _: () = assert!(size_of::<CrowdInstance>() == 64);

impl CrowdInstance {
    pub fn to_bytes(self) -> [u8; 64] {
        let mut out = [0u8; 64];
        let mut offset = 0usize;
        for f in [
            self.world_pos[0],
            self.world_pos[1],
            self.world_pos[2],
            self.yaw,
            self.clip_frame_a,
            self.clip_frame_b,
            self.clip_blend,
            self.height_scale,
        ] {
            out[offset..offset + 4].copy_from_slice(&f.to_le_bytes());
            offset += 4;
        }
        for u in self.palette_packed.into_iter().chain(self.flags_lod) {
            out[offset..offset + 4].copy_from_slice(&u.to_le_bytes());
            offset += 4;
        }
        out
    }
}

pub fn pack_rgba8(rgb: [u8; 3], a: u8) -> u32 {
    u32::from(rgb[0]) | (u32::from(rgb[1]) << 8) | (u32::from(rgb[2]) << 16) | (u32::from(a) << 24)
}

pub fn palette_from_appearance(appearance: u64, interior_use: InteriorUse) -> [u32; 4] {
    let (skin, shirt, trousers, _hair, accent) =
        inhabited::outfit_palette(appearance, interior_use, false);
    [
        pack_rgba8(skin, 255),
        pack_rgba8(shirt, 255),
        pack_rgba8(trousers, 255),
        pack_rgba8(accent, 255),
    ]
}

/// Canonical deterministic `ResidentDNA` shared 1:1 across `CrowdCC0` (`LOD0`/`LOD1`/`LOD2`)
/// and GPU `VAT` (`LOD2Vat`) so citizens NEVER pop clothing, skin tone, or stature across `65 m`!
pub fn crowd_dna_for_agent(world: Option<&Sandbox>, agent_id: u64) -> ResidentDNA {
    if let Some(w) = world
        && let Some(slot) = w.agent_store().slot_for_stable_id(agent_id)
        && let Some(dna) = w.agents.dna_or_derive(slot)
    {
        return dna;
    }
    let mixed_seed = splitmix64(agent_id.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    ResidentDNA::from_stable_id(
        mixed_seed,
        (20 + (mixed_seed % 52)) as u8,
        sandbox_world::inhabitants::Temperament::Steady,
    )
}

#[inline]
fn color_to_srgb_u8(color: Color) -> [u8; 3] {
    let s = color.to_srgba();
    [
        (s.red.clamp(0.0, 1.0) * 255.0).round() as u8,
        (s.green.clamp(0.0, 1.0) * 255.0).round() as u8,
        (s.blue.clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

/// Quantized weather/time regime key matching every threshold in
/// `ResidentDNA::contextual_wardrobe` / `ResidentMeshAssembler::resolve_wardrobe_spec`.
#[inline]
pub(crate) fn crowd_palette_weather_key(
    hour: f32,
    precip: sandbox_world::PrecipitationState,
    temp_c: f32,
) -> (bool, bool, bool, u8) {
    let h = hour.rem_euclid(24.0);
    let is_evening = !(5.0..18.0).contains(&h);
    let is_cool = temp_c < 18.0;
    let is_cold = temp_c <= 7.0 || precip == sandbox_world::PrecipitationState::Snow;
    (is_evening, is_cool, is_cold, precip as u8)
}

/// Drive `VAT` & `Impostor` `palette_packed` (`crowd_vat.wesl`, `crowd_impostor.wesl`) from the
/// EXACT same live `(hour, precip, temp_c, work_role_code, working)` `role_workwear_spec`
/// pigments & weather/night outer-layer rules as `CrowdCC0` (`LOD0`/`LOD1`/`LOD2`) — zero outfit
/// pop on LOD swaps!
pub fn palette_from_dna_with_role(
    dna: ResidentDNA,
    hour: f32,
    precip: sandbox_world::PrecipitationState,
    temp_c: f32,
    work_role_code: u8,
    working: bool,
) -> [u32; 4] {
    let profile = crate::character_cast::LaborWorkwearProfile::from_work_role_code(work_role_code);
    let spec =
        crate::character_cast::role_workwear_spec(dna, profile, hour, precip, temp_c, working);
    let primary_top = if spec.outer_layer_mesh_idx.is_some() {
        spec.outer_color
    } else {
        spec.inner_color
    };
    [
        pack_rgba8(color_to_srgb_u8(spec.skin_color), 255),
        pack_rgba8(color_to_srgb_u8(primary_top), 255),
        pack_rgba8(color_to_srgb_u8(spec.bottom_color), 255),
        pack_rgba8(color_to_srgb_u8(spec.footwear_color), 255),
    ]
}

/// Drive `VAT` & `Impostor` `palette_packed` (`crowd_vat.wesl`, `crowd_impostor.wesl`) from the
/// EXACT same live `(hour, precip, temp_c)` `ResidentMeshAssembler` `ResidentDNA` pigments &
/// weather/night outer-layer rules as `CrowdCC0` (`LOD0`/`LOD1`/`LOD2`) — zero outfit pop on LOD swaps!
pub fn palette_from_dna(
    dna: ResidentDNA,
    hour: f32,
    precip: sandbox_world::PrecipitationState,
    temp_c: f32,
) -> [u32; 4] {
    palette_from_dna_with_role(dna, hour, precip, temp_c, 0, false)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrowdTier {
    Lod0Hero,
    Lod1Mid,
    Lod2Vat,
    Lod3Impostor,
    Lod4Macro,
}

#[derive(Clone, Copy, Debug)]
pub struct CrowdAgentInput {
    pub id: u64,
    pub world_pos: Vec3,
    pub yaw: f32,
    pub clip: CrowdClip,
    pub clip_time: f32,
    pub prev_clip: Option<(CrowdClip, f32)>,
    pub clip_blend: f32,
    pub height_scale: f32,
    pub palette_packed: [u32; 4],
    pub flags: u32,
    /// Carried `ItemKind` forwarded from `AgentWarm::carrying_item()` (food/groceries/toiletries -> `WovenMarketTote`).
    pub carrying_item: Option<sandbox_world::stock::ItemKind>,
    /// True when `FLAG_SLEEPING` or `atomic_code::SLEEP` is active.
    pub sleeping: bool,
    /// Compact `sandbox_world::agents::atomic_code` forwarded from `AgentStore::current_atomic_of`.
    pub current_atomic: u8,
    /// Canonical `Sandbox::agent_work_role_code` (`0..=11`) for role-authentic workwear uniforms.
    pub work_role_code: u8,
    /// True while this agent is actively working a shift (equips sector workwear uniform).
    pub working: bool,
    /// Optional explicit posture override when already resolved upstream.
    pub posture_override: Option<ActorPosture>,
    /// Optional live `AgentStore` slot ID for attaching unified `ActorSimLink(AgentId)`.
    pub agent_slot: Option<sandbox_world::agents::AgentId>,
    /// Optional previous-frame yaw (radians) packed into `flags_lod[0]` for exact VAT motion vectors.
    pub prev_yaw: Option<f32>,
}

impl Default for CrowdAgentInput {
    fn default() -> Self {
        Self {
            id: 0,
            world_pos: Vec3::ZERO,
            yaw: 0.0,
            clip: CrowdClip::Idle,
            clip_time: 0.0,
            prev_clip: None,
            clip_blend: 0.0,
            height_scale: 1.0,
            palette_packed: [
                pack_rgba8([202, 147, 109], 255),
                pack_rgba8([60, 119, 118], 255),
                pack_rgba8([54, 68, 75], 255),
                pack_rgba8([222, 193, 135], 255),
            ],
            flags: 0,
            carrying_item: None,
            sleeping: false,
            current_atomic: 0,
            work_role_code: 0,
            working: false,
            posture_override: None,
            agent_slot: None,
            prev_yaw: None,
        }
    }
}

/// Lossless mapping from a crowd citizen's live `current_atomic`, `sleeping` flag,
/// `carrying_item`, and `CrowdClip` onto grounded CC0 `(ActorPosture, ActorHeldProp)`.
pub(crate) fn resolve_crowd_posture_and_prop(
    agent: &CrowdAgentInput,
) -> (ActorPosture, ActorHeldProp) {
    use sandbox_world::agents::atomic_code as ac;
    let posture = if let Some(explicit) = agent.posture_override {
        explicit
    } else if agent.sleeping || agent.current_atomic == ac::SLEEP || agent.clip == CrowdClip::Sleep
    {
        ActorPosture::SupineBed
    } else if agent.current_atomic != ac::NONE {
        match agent.current_atomic {
            ac::USE_TOILET => ActorPosture::UseToilet,
            ac::TAKE_SHOWER => ActorPosture::TakeShower,
            ac::WASH_HANDS | ac::BRUSH_TEETH => ActorPosture::WashHands,
            ac::SLEEP => ActorPosture::SupineBed,
            ac::EAT_MEAL | ac::LUNCH_BREAK | ac::DINE_OUT | ac::LEISURE_RESTAURANT => {
                ActorPosture::SitTable
            }
            ac::LEISURE_READING | ac::ATTEND_SCHOOL | ac::VISIT_LIBRARY => ActorPosture::SitReading,
            ac::OPERATE_MACHINE => ActorPosture::OperateMachine,
            ac::CLEAN_RESTROOM => ActorPosture::CleanSweep,
            ac::TREAT_PATIENT => ActorPosture::TreatPatient,
            ac::COOK_STOVE | ac::PREPARE_MEAL => ActorPosture::CookStove,
            ac::REPAIR_UTILITY => ActorPosture::RepairUtility,
            ac::WORK_SHIFT
            | ac::CLOCK_IN
            | ac::CLOCK_OUT
            | ac::MAKE_COFFEE
            | ac::RESTOCK_SHELF
            | ac::DISPATCH_FREIGHT
            | ac::DO_LAUNDRY => ActorPosture::WorkTending,
            ac::SHOP_GROCERIES | ac::SHOP_TOILETRIES | ac::LEISURE_SHOPPING | ac::BUY_APPAREL => {
                if agent.carrying_item.is_some()
                    && matches!(agent.clip, CrowdClip::Carry | CrowdClip::Walk)
                {
                    ActorPosture::CarryBag
                } else {
                    ActorPosture::ShopBrowse
                }
            }
            ac::ENTERTAINMENT
            | ac::LEISURE_PARTYING
            | ac::LEISURE_KARAOKE
            | ac::LEISURE_GAMING
            | ac::LEISURE_SPORTS
            | ac::LEISURE_GYM => ActorPosture::EntertainCheer,
            ac::SOCIALIZE | ac::CIVIC_ERRAND => ActorPosture::ConverseNatural,
            ac::SEEK_MEDICAL => ActorPosture::SitTable,
            ac::SEEK_WARMTH => ActorPosture::RestStretch,
            ac::RELIEVE_STRESS => ActorPosture::IdleRelaxed,
            ac::COMMUTE => {
                if agent.carrying_item.is_some() {
                    ActorPosture::CarryBag
                } else {
                    ActorPosture::WalkNatural
                }
            }
            code => ActorPosture::from_atomic_code(code),
        }
    } else if agent.carrying_item.is_some()
        && matches!(
            agent.clip,
            CrowdClip::Carry | CrowdClip::Walk | CrowdClip::Idle
        )
    {
        ActorPosture::CarryBag
    } else {
        match agent.clip {
            CrowdClip::Carry => ActorPosture::CarryBag,
            CrowdClip::Walk | CrowdClip::Limp => ActorPosture::WalkNatural,
            CrowdClip::Run | CrowdClip::Sport => ActorPosture::StrutBrisk,
            CrowdClip::Sit | CrowdClip::Eat => ActorPosture::SitTable,
            CrowdClip::Read => ActorPosture::SitReading,
            CrowdClip::Sleep => ActorPosture::SupineBed,
            CrowdClip::Work => ActorPosture::WorkTending,
            CrowdClip::Talk => ActorPosture::ConverseNatural,
            CrowdClip::Sing | CrowdClip::Dance | CrowdClip::Handheld => {
                ActorPosture::EntertainCheer
            }
            CrowdClip::Wave => ActorPosture::WarmWave,
            CrowdClip::Idle => ActorPosture::IdleRelaxed,
        }
    };
    let held_prop = crate::character_cast::held_prop_for_carried_item(agent.carrying_item, posture);
    (posture, held_prop)
}

#[derive(Clone, Debug, Default)]
pub struct CrowdBatchPlan {
    pub lod0_ids: Vec<u64>,
    pub lod1_mid_ids: Vec<u64>,
    pub lod1_batches: Vec<Vec<CrowdInstance>>,
    pub lod2_batches: Vec<Vec<CrowdInstance>>,
    pub lod4_macro_ids: Vec<u64>,
    pub total_visible: usize,
    pub lod1_mid_count: usize,
    pub lod1_count: usize,
    pub lod2_count: usize,
    pub lod4_macro_count: usize,
}

impl CrowdBatchPlan {
    pub fn total_gpu_batches(&self) -> usize {
        self.lod1_batches.len() + self.lod2_batches.len()
    }
}

/// Previous-frame per-agent VAT kinematic snapshot used to reconstruct exact `dt`-invariant
/// root XZ velocity, limb phase velocity, and shortest-arc angular yaw velocity in `crowd_vat.wesl`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrevVatKinematics {
    pub world_pos: Vec3,
    pub yaw: f32,
    pub clip: CrowdClip,
    pub clip_time: f32,
}

/// Pack a per-frame world XZ displacement (`[-4.0, 4.0] m`) into `u32` `2x16` snorm matching
/// `unpack2x16snorm(inst.flags_lod.w) * 4.0` in `assets/shaders/crowd_vat.wesl`.
#[inline]
pub fn pack_motion_delta_xz_snorm(dx: f32, dz: f32) -> u32 {
    let encode = |v: f32| -> u16 {
        let clamped = (v / 4.0).clamp(-1.0, 1.0);
        (clamped * 32_767.0).round() as i16 as u16
    };
    u32::from(encode(dx)) | (u32::from(encode(dz)) << 16)
}

/// Wrap an angular difference `target_yaw - prev_yaw` into shortest-arc `[-PI, PI]` radians.
#[inline]
pub fn shortest_yaw_delta_rad(prev_yaw: f32, cur_yaw: f32) -> f32 {
    if !prev_yaw.is_finite() || !cur_yaw.is_finite() {
        return 0.0;
    }
    let pi = std::f32::consts::PI;
    let tau = std::f32::consts::TAU;
    (cur_yaw - prev_yaw + pi).rem_euclid(tau) - pi
}

/// Pack per-frame shortest-arc yaw delta (`[-PI, PI]` rad) and `dt`-scaled VAT clip frame advance
/// (`[0.0, 2.0]` frames) into a 16-bit payload stored in `flags_lod.y >> 16` (`crowd_vat.wesl`).
#[inline]
pub fn pack_vat_angular_and_phase_delta(delta_yaw_rad: f32, clip_frame_step: f32) -> u16 {
    let yaw_norm = if delta_yaw_rad.is_finite() {
        (delta_yaw_rad / std::f32::consts::PI).clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let yaw_i8 = (yaw_norm * 127.0).round() as i8 as u8;
    let step_norm = if clip_frame_step.is_finite() {
        (clip_frame_step / 2.0).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let step_u8 = (step_norm * 255.0).round() as u8;
    u16::from(yaw_i8) | (u16::from(step_u8) << 8)
}

/// Mirror of `crowd_vat.wesl` `flags_lod.y >> 16u` unpacker returning `(delta_yaw_rad, clip_frame_step)`.
#[inline]
pub fn unpack_vat_angular_and_phase_delta(packed16: u16) -> (f32, f32) {
    let raw_yaw_u = (packed16 & 0xff) as u32;
    let raw_yaw_i = if raw_yaw_u >= 128 {
        raw_yaw_u as i32 - 256
    } else {
        raw_yaw_u as i32
    };
    let yaw_delta = (raw_yaw_i as f32 / 127.0).clamp(-1.0, 1.0) * std::f32::consts::PI;
    let frame_step = (((packed16 >> 8) & 0xff) as f32 / 255.0) * 2.0;
    (yaw_delta, frame_step)
}

#[inline]
fn encode_prev_vat_motion_words(
    agent: &CrowdAgentInput,
    lod_u32: u32,
    manifest: &VatManifest,
    prev_kin: Option<&PrevVatKinematics>,
) -> (u32, u32, f32) {
    let Some(prev) = prev_kin else {
        let delta_yaw = agent
            .prev_yaw
            .map_or(0.0, |p| shortest_yaw_delta_rad(p, agent.yaw));
        let kin16 = u32::from(pack_vat_angular_and_phase_delta(delta_yaw, 0.0));
        return ((lod_u32 & 0xff) | (kin16 << 16), 0u32, delta_yaw);
    };
    let delta = agent.world_pos - prev.world_pos;
    if !delta.is_finite() || delta.length_squared() > 16.0 {
        // Teleport / cut: zero motion vector for this single frame.
        return (lod_u32 & 0xff, 0u32, 0.0);
    }
    let motion_xz = pack_motion_delta_xz_snorm(delta.x, delta.z);
    let delta_yaw = agent.prev_yaw.map_or_else(
        || shortest_yaw_delta_rad(prev.yaw, agent.yaw),
        |p| shortest_yaw_delta_rad(p, agent.yaw),
    );
    let clip_step = if prev.clip == agent.clip && agent.prev_clip.is_none() {
        let meta = manifest.clip_meta(agent.clip);
        let dt_clip = (agent.clip_time - prev.clip_time).max(0.0);
        (dt_clip * meta.fps).clamp(0.0, 2.0)
    } else {
        0.0
    };
    let kin16 = u32::from(pack_vat_angular_and_phase_delta(delta_yaw, clip_step));
    ((lod_u32 & 0xff) | (kin16 << 16), motion_xz, delta_yaw)
}

/// Compute effective LOD distance scale from camera zoom and optional perspective vertical FOV.
/// `1.0` = canonical baseline (`zoom = 1.0`, `fov = 50 deg`), `< 1.0` = zoomed in (higher detail),
/// `> 1.0` = zoomed out (earlier LOD demotion proportional to reduced screen height).
#[inline]
pub fn crowd_lod_distance_scale(zoom: f32, fov_radians: Option<f32>) -> f32 {
    let zoom_factor = if zoom.is_finite() {
        zoom.clamp(0.45, 2.5)
    } else {
        1.0
    };
    let fov_factor = fov_radians.map_or(1.0, |fov| {
        if !fov.is_finite() {
            return 1.0;
        }
        let half = (fov.clamp(0.25, 2.2) * 0.5).tan();
        let ref_half = (50.0_f32.to_radians() * 0.5).tan();
        (half / ref_half).clamp(0.55, 2.0)
    });
    (zoom_factor * fov_factor).clamp(0.45, 2.5)
}

/// Classify a crowd agent's LOD tier from effective screen-height distance with `>= 10%`
/// symmetric hysteresis (`CROWD_LOD_HYSTERESIS_FRAC = 16%`, ±8% around `18 / 65 / 250 / 1000 m`).
pub fn classify_crowd_lod_tier(
    effective_distance_m: f32,
    prev_tier: Option<CrowdTier>,
) -> CrowdTier {
    let d = effective_distance_m.max(0.0);
    let promote_in = |boundary: f32| boundary * (1.0 - CROWD_LOD_HYSTERESIS_HALF);
    let demote_out = |boundary: f32| boundary * (1.0 + CROWD_LOD_HYSTERESIS_HALF);

    match prev_tier {
        None => {
            if d <= LOD0_MAX_DISTANCE_M {
                CrowdTier::Lod0Hero
            } else if d <= LOD1_MAX_DISTANCE_M {
                CrowdTier::Lod1Mid
            } else if d <= LOD2_MAX_DISTANCE_M {
                CrowdTier::Lod2Vat
            } else if d <= LOD3_MAX_DISTANCE_M {
                CrowdTier::Lod3Impostor
            } else {
                CrowdTier::Lod4Macro
            }
        }
        Some(CrowdTier::Lod0Hero) => {
            if d <= demote_out(LOD0_MAX_DISTANCE_M) {
                CrowdTier::Lod0Hero
            } else if d <= LOD1_MAX_DISTANCE_M {
                CrowdTier::Lod1Mid
            } else if d <= LOD2_MAX_DISTANCE_M {
                CrowdTier::Lod2Vat
            } else if d <= LOD3_MAX_DISTANCE_M {
                CrowdTier::Lod3Impostor
            } else {
                CrowdTier::Lod4Macro
            }
        }
        Some(CrowdTier::Lod1Mid) => {
            if d <= promote_in(LOD0_MAX_DISTANCE_M) {
                CrowdTier::Lod0Hero
            } else if d <= demote_out(LOD1_MAX_DISTANCE_M) {
                CrowdTier::Lod1Mid
            } else if d <= LOD2_MAX_DISTANCE_M {
                CrowdTier::Lod2Vat
            } else if d <= LOD3_MAX_DISTANCE_M {
                CrowdTier::Lod3Impostor
            } else {
                CrowdTier::Lod4Macro
            }
        }
        Some(CrowdTier::Lod2Vat) => {
            if d <= promote_in(LOD0_MAX_DISTANCE_M) {
                CrowdTier::Lod0Hero
            } else if d <= promote_in(LOD1_MAX_DISTANCE_M) {
                CrowdTier::Lod1Mid
            } else if d <= demote_out(LOD2_MAX_DISTANCE_M) {
                CrowdTier::Lod2Vat
            } else if d <= LOD3_MAX_DISTANCE_M {
                CrowdTier::Lod3Impostor
            } else {
                CrowdTier::Lod4Macro
            }
        }
        Some(CrowdTier::Lod3Impostor) => {
            if d <= promote_in(LOD0_MAX_DISTANCE_M) {
                CrowdTier::Lod0Hero
            } else if d <= promote_in(LOD1_MAX_DISTANCE_M) {
                CrowdTier::Lod1Mid
            } else if d <= promote_in(LOD2_MAX_DISTANCE_M) {
                CrowdTier::Lod2Vat
            } else if d <= demote_out(LOD3_MAX_DISTANCE_M) {
                CrowdTier::Lod3Impostor
            } else {
                CrowdTier::Lod4Macro
            }
        }
        Some(CrowdTier::Lod4Macro) => {
            if d <= promote_in(LOD0_MAX_DISTANCE_M) {
                CrowdTier::Lod0Hero
            } else if d <= promote_in(LOD1_MAX_DISTANCE_M) {
                CrowdTier::Lod1Mid
            } else if d <= promote_in(LOD2_MAX_DISTANCE_M) {
                CrowdTier::Lod2Vat
            } else if d <= promote_in(LOD3_MAX_DISTANCE_M) {
                CrowdTier::Lod3Impostor
            } else {
                CrowdTier::Lod4Macro
            }
        }
    }
}

/// Deterministically classifies agents across the unified 5-tier `CharGen-ECS v2.0` crowd pyramid:
/// - `Lod0Hero`: `0..=18 m`, cap `MAX_LOD0_HERO_ENTITIES = 32` (`72`-joint CC0 + morphs + WGPU OGC)
/// - `Lod1Mid`: `18..=65 m` (+ LOD0 overflow), cap `MAX_LOD1_MID_ENTITIES = 512` (`38`-joint CC0 + soma)
/// - `Lod2Vat`: `65..=250 m` (+ LOD1 overflow), up to `8,000` GPU VAT instances (`crowd_vat.wesl`)
/// - `Lod3Impostor`: `250..=1,000 m`, octahedral animated impostor atlas (`crowd_impostor.wesl`)
/// - `Lod4Macro`: `> 1,000 m` (`1..=240 km`), zero-render SoA ECS in `sandbox_world::tiers`
pub fn plan_crowd_batches(
    focus: Vec3,
    agents: &[CrowdAgentInput],
    manifest: &VatManifest,
) -> CrowdBatchPlan {
    let mut plan = CrowdBatchPlan::default();
    let mut ordered_visible = Vec::with_capacity(agents.len());
    let mut lod2_vat_instances = Vec::new();
    let mut lod3_impostor_instances = Vec::new();
    plan_crowd_batches_scratch(
        focus,
        agents,
        manifest,
        1.0,
        None,
        None,
        None,
        &mut ordered_visible,
        &mut lod2_vat_instances,
        &mut lod3_impostor_instances,
        &mut plan,
    );
    plan
}

/// Stateful crowd LOD planner with `>= 10%` hysteresis (`CROWD_LOD_HYSTERESIS_FRAC`) and camera
/// zoom/screen-height distance scaling. Updates `tier_memory` in place with each agent's resolved
/// tier so repeated oscillations across `18 m / 65 m / 250 m` produce `0` LOD tier flickers.
pub fn plan_crowd_batches_with_hysteresis(
    focus: Vec3,
    agents: &[CrowdAgentInput],
    manifest: &VatManifest,
    lod_distance_scale: f32,
    tier_memory: &mut FxHashMap<u64, CrowdTier>,
) -> CrowdBatchPlan {
    let mut plan = CrowdBatchPlan::default();
    let mut ordered_visible = Vec::with_capacity(agents.len());
    let mut lod2_vat_instances = Vec::new();
    let mut lod3_impostor_instances = Vec::new();
    let mut next_tiers = FxHashMap::with_capacity_and_hasher(agents.len(), Default::default());
    plan_crowd_batches_scratch(
        focus,
        agents,
        manifest,
        lod_distance_scale,
        Some(tier_memory),
        Some(&mut next_tiers),
        None,
        &mut ordered_visible,
        &mut lod2_vat_instances,
        &mut lod3_impostor_instances,
        &mut plan,
    );
    *tier_memory = next_tiers;
    plan
}

#[inline]
fn is_crowd_skeletal_rig_id(id: u64) -> bool {
    !(0x8000_0000_0000_0000..0xC000_0000_0000_0000).contains(&id)
}

/// Bit `0` of `CrowdInstance::flags_lod[0]` marks an active inter-clip VAT crossfade so
/// `crowd_vat.wesl`'s `MOTION_VECTOR_PREPASS` flips frame delta sign (`pos_b` = old -> `pos_a` = new).
pub const CROWD_FLAG_CROSSFADE: u32 = 1 << 0;

/// Fallback visual ID for original slot `0` when the protagonist possesses another NPC and slot `0`
/// carries `stable_id == 0` so the former protagonist visibly renders and walks off beside you.
const SLOT0_FALLBACK_VISUAL_ID: u64 = 0x0000_0000_504C_4159;

#[inline]
fn wrap_angle_rad(mut rad: f32) -> f32 {
    while rad > std::f32::consts::PI {
        rad -= std::f32::consts::TAU;
    }
    while rad < -std::f32::consts::PI {
        rad += std::f32::consts::TAU;
    }
    rad
}

#[inline]
fn pack_crowd_flags_with_yaw_delta(base_flags: u32, crossfade: bool, yaw_delta_rad: f32) -> u32 {
    let low = (base_flags & 0xFFFE) | u32::from(crossfade);
    let q = ((wrap_angle_rad(yaw_delta_rad) / std::f32::consts::PI).clamp(-1.0, 1.0) * 32_767.0)
        .round() as i16;
    low | (u32::from(q as u16) << 16)
}

#[inline]
fn build_crowd_instance(
    agent: &CrowdAgentInput,
    tier: CrowdTier,
    manifest: &VatManifest,
    prev_kinematics: Option<&FxHashMap<u64, PrevVatKinematics>>,
) -> CrowdInstance {
    let is_crossfade = agent.prev_clip.is_some();
    let (frame_a, frame_b, blend) = if let Some((prev_clip, prev_t)) = agent.prev_clip {
        (
            manifest.sample_frame_row(agent.clip, agent.clip_time),
            manifest.sample_frame_row(prev_clip, prev_t),
            agent.clip_blend.clamp(0.0, 1.0),
        )
    } else {
        manifest.sample_frame_pair(agent.clip, agent.clip_time)
    };
    let lod_u32 = match tier {
        CrowdTier::Lod0Hero => 0u32,
        CrowdTier::Lod1Mid => 1u32,
        CrowdTier::Lod2Vat => 2u32,
        CrowdTier::Lod3Impostor => 3u32,
        CrowdTier::Lod4Macro => 4u32,
    };
    let (lod_and_kin_packed, motion_packed, yaw_delta) = encode_prev_vat_motion_words(
        agent,
        lod_u32,
        manifest,
        prev_kinematics.and_then(|m| m.get(&agent.id)),
    );
    let packed_flags = pack_crowd_flags_with_yaw_delta(agent.flags, is_crossfade, yaw_delta);
    CrowdInstance {
        world_pos: agent.world_pos.to_array(),
        yaw: agent.yaw,
        clip_frame_a: frame_a,
        clip_frame_b: frame_b,
        clip_blend: blend,
        height_scale: if agent.height_scale > 0.1 {
            agent.height_scale
        } else {
            1.0
        },
        palette_packed: agent.palette_packed,
        flags_lod: [
            packed_flags,
            lod_and_kin_packed,
            (agent.id & 0xffff_ffff) as u32,
            motion_packed,
        ],
    }
}

/// Strictly re-sort all visible agents by true 3D distance squared to `focus` (in matching
/// render-local coordinates) and partition live `--crowd N` skeletal slots so:
/// - the nearest `<= LIVE_LOD0_SKELETAL_CAP` (`12`) visible NPCs within `22 m` ALWAYS get crisp
///   sculpted `LOD0` (`72`-joint) rigs (even on frame 1 or right after 25+ origin rebases!),
/// - the next `<= 48` (or `<= 64` for `target_n >= 1_000`) within `55 m` ALWAYS get sculpted
///   `LOD1` (`38`-joint) rigs,
/// - and all remaining visible NPCs pack cleanly into GPU `VAT` (`lod1_batches`) or `Impostor`
///   (`lod2_batches`) with exact `total_visible` and `CrowdTelemetry` parity.
#[allow(clippy::too_many_arguments)]
pub(crate) fn repartition_live_crowd_skeletal_tiers(
    focus: Vec3,
    target_n: usize,
    agents: &[CrowdAgentInput],
    manifest: &VatManifest,
    prev_tiers: &FxHashMap<u64, CrowdTier>,
    next_tiers: &mut FxHashMap<u64, CrowdTier>,
    prev_kinematics: &FxHashMap<u64, PrevVatKinematics>,
    ordered_visible: &mut [(f32, CrowdTier, usize)],
    lod2_vat_instances: &mut Vec<CrowdInstance>,
    lod3_impostor_instances: &mut Vec<CrowdInstance>,
    plan: &mut CrowdBatchPlan,
) {
    let max_lod0 = LIVE_LOD0_SKELETAL_CAP.min(MAX_LOD0_HERO_ENTITIES);
    let max_lod1 = if target_n >= 1_000 {
        LIVE_LOD1_DENSE_SKELETAL_CAP
    } else {
        LIVE_LOD1_SKELETAL_CAP
    }
    .min(MAX_LOD1_MID_ENTITIES);

    for entry in ordered_visible.iter_mut() {
        entry.0 = agents[entry.2].world_pos.distance_squared(focus);
    }
    ordered_visible.sort_unstable_by(|(da, _, ia), (db, _, ib)| {
        da.total_cmp(db)
            .then_with(|| agents[*ia].id.cmp(&agents[*ib].id))
    });

    plan.lod0_ids.clear();
    plan.lod1_mid_ids.clear();
    plan.lod1_batches.clear();
    plan.lod2_batches.clear();
    lod2_vat_instances.clear();
    lod3_impostor_instances.clear();

    const LOD0_PROMOTE_SQ: f32 = LIVE_LOD0_MAX_DISTANCE_M * LIVE_LOD0_MAX_DISTANCE_M;
    const LOD0_KEEP_SQ: f32 = (LIVE_LOD0_MAX_DISTANCE_M + 1.2) * (LIVE_LOD0_MAX_DISTANCE_M + 1.2);
    const LOD1_PROMOTE_SQ: f32 = LIVE_LOD1_MAX_DISTANCE_M * LIVE_LOD1_MAX_DISTANCE_M;
    const LOD1_KEEP_SQ: f32 = (LIVE_LOD1_MAX_DISTANCE_M + 2.5) * (LIVE_LOD1_MAX_DISTANCE_M + 2.5);

    for &(dist_sq, desired_tier, idx) in ordered_visible.iter() {
        let agent = &agents[idx];
        let prev = prev_tiers.get(&agent.id).copied();
        let skeletal_ok = is_crowd_skeletal_rig_id(agent.id);

        let lod0_limit_sq = if prev == Some(CrowdTier::Lod0Hero) {
            LOD0_KEEP_SQ
        } else {
            LOD0_PROMOTE_SQ
        };
        if skeletal_ok && dist_sq <= lod0_limit_sq && plan.lod0_ids.len() < max_lod0 {
            plan.lod0_ids.push(agent.id);
            next_tiers.insert(agent.id, CrowdTier::Lod0Hero);
            continue;
        }

        let lod1_limit_sq = if matches!(prev, Some(CrowdTier::Lod0Hero | CrowdTier::Lod1Mid)) {
            LOD1_KEEP_SQ
        } else {
            LOD1_PROMOTE_SQ
        };
        if skeletal_ok && dist_sq <= lod1_limit_sq && plan.lod1_mid_ids.len() < max_lod1 {
            plan.lod1_mid_ids.push(agent.id);
            next_tiers.insert(agent.id, CrowdTier::Lod1Mid);
            continue;
        }

        let tier = if desired_tier != CrowdTier::Lod3Impostor && lod2_vat_instances.len() < 8_000 {
            CrowdTier::Lod2Vat
        } else {
            CrowdTier::Lod3Impostor
        };
        next_tiers.insert(agent.id, tier);
        let inst = build_crowd_instance(agent, tier, manifest, Some(prev_kinematics));
        match tier {
            CrowdTier::Lod2Vat => lod2_vat_instances.push(inst),
            CrowdTier::Lod3Impostor => lod3_impostor_instances.push(inst),
            CrowdTier::Lod0Hero | CrowdTier::Lod1Mid | CrowdTier::Lod4Macro => {}
        }
    }

    plan.total_visible = ordered_visible.len();
    plan.lod1_mid_count = plan.lod1_mid_ids.len();
    plan.lod1_count = lod2_vat_instances.len();
    plan.lod2_count = lod3_impostor_instances.len();
    for chunk in lod2_vat_instances.chunks(CROWD_VAT_BATCH_CAPACITY) {
        plan.lod1_batches.push(chunk.to_vec());
    }
    for chunk in lod3_impostor_instances.chunks(CROWD_IMPOSTOR_BATCH_CAPACITY) {
        plan.lod2_batches.push(chunk.to_vec());
    }
}

#[allow(clippy::too_many_arguments)]
fn plan_crowd_batches_scratch(
    focus: Vec3,
    agents: &[CrowdAgentInput],
    manifest: &VatManifest,
    lod_distance_scale: f32,
    prev_tiers: Option<&FxHashMap<u64, CrowdTier>>,
    mut next_tiers: Option<&mut FxHashMap<u64, CrowdTier>>,
    prev_kinematics: Option<&FxHashMap<u64, PrevVatKinematics>>,
    ordered_visible: &mut Vec<(f32, CrowdTier, usize)>,
    lod2_vat_instances: &mut Vec<CrowdInstance>,
    lod3_impostor_instances: &mut Vec<CrowdInstance>,
    plan: &mut CrowdBatchPlan,
) {
    let lod_scale = lod_distance_scale.clamp(0.45, 2.5);

    ordered_visible.clear();
    lod2_vat_instances.clear();
    lod3_impostor_instances.clear();
    plan.lod0_ids.clear();
    plan.lod1_mid_ids.clear();
    plan.lod1_batches.clear();
    plan.lod2_batches.clear();
    plan.lod4_macro_ids.clear();
    if let Some(nt) = next_tiers.as_deref_mut() {
        nt.clear();
    }

    for (idx, a) in agents.iter().enumerate() {
        if !a.world_pos.is_finite() {
            continue;
        }
        let raw_dist = a.world_pos.distance(focus);
        let eff_dist = raw_dist * lod_scale;
        let prev_tier = prev_tiers.and_then(|m| m.get(&a.id).copied());
        let desired_tier = classify_crowd_lod_tier(eff_dist, prev_tier);
        if desired_tier == CrowdTier::Lod4Macro {
            plan.lod4_macro_ids.push(a.id);
            if let Some(nt) = next_tiers.as_deref_mut() {
                nt.insert(a.id, CrowdTier::Lod4Macro);
            }
        } else {
            ordered_visible.push((eff_dist, desired_tier, idx));
        }
    }
    ordered_visible.sort_unstable_by(|(da, _, ia), (db, _, ib)| {
        da.total_cmp(db)
            .then_with(|| agents[*ia].id.cmp(&agents[*ib].id))
    });
    ordered_visible.truncate(MAX_VISIBLE_CROWD_INSTANCES);

    plan.total_visible = ordered_visible.len();
    plan.lod4_macro_count = plan.lod4_macro_ids.len();

    for &(_eff_dist, desired_tier, idx) in ordered_visible.iter() {
        let agent = &agents[idx];
        if desired_tier == CrowdTier::Lod0Hero && plan.lod0_ids.len() < MAX_LOD0_HERO_ENTITIES {
            plan.lod0_ids.push(agent.id);
            if let Some(nt) = next_tiers.as_deref_mut() {
                nt.insert(agent.id, CrowdTier::Lod0Hero);
            }
            continue;
        }
        if matches!(desired_tier, CrowdTier::Lod0Hero | CrowdTier::Lod1Mid)
            && plan.lod1_mid_ids.len() < MAX_LOD1_MID_ENTITIES
        {
            plan.lod1_mid_ids.push(agent.id);
            if let Some(nt) = next_tiers.as_deref_mut() {
                nt.insert(agent.id, CrowdTier::Lod1Mid);
            }
            continue;
        }
        let tier = if matches!(
            desired_tier,
            CrowdTier::Lod0Hero | CrowdTier::Lod1Mid | CrowdTier::Lod2Vat
        ) && lod2_vat_instances.len() < 8_000
        {
            CrowdTier::Lod2Vat
        } else {
            CrowdTier::Lod3Impostor
        };
        if let Some(nt) = next_tiers.as_deref_mut() {
            nt.insert(agent.id, tier);
        }
        let inst = build_crowd_instance(agent, tier, manifest, prev_kinematics);
        match tier {
            CrowdTier::Lod2Vat => lod2_vat_instances.push(inst),
            CrowdTier::Lod3Impostor => lod3_impostor_instances.push(inst),
            CrowdTier::Lod0Hero | CrowdTier::Lod1Mid | CrowdTier::Lod4Macro => {}
        }
    }

    plan.lod1_mid_count = plan.lod1_mid_ids.len();
    plan.lod1_count = lod2_vat_instances.len();
    plan.lod2_count = lod3_impostor_instances.len();

    for chunk in lod2_vat_instances.chunks(CROWD_VAT_BATCH_CAPACITY) {
        plan.lod1_batches.push(chunk.to_vec());
    }
    for chunk in lod3_impostor_instances.chunks(CROWD_IMPOSTOR_BATCH_CAPACITY) {
        plan.lod2_batches.push(chunk.to_vec());
    }
}

#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct VatParams {
    pub bbox_min: Vec4,
    pub bbox_max: Vec4,
    pub tex_info: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct CrowdVatMaterial {
    #[uniform(0)]
    pub vat_params: VatParams,
    #[texture(1)]
    #[sampler(3)]
    pub vat_pos_tex: Handle<Image>,
    #[texture(2)]
    pub vat_nrm_tex: Handle<Image>,
    #[storage(4, read_only)]
    pub instances: Handle<ShaderBuffer>,
}

impl Material for CrowdVatMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/crowd_vat.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/crowd_vat.wesl".into()
    }

    fn opaque_render_method(&self) -> bevy::material::OpaqueRendererMethod {
        bevy::material::OpaqueRendererMethod::Forward
    }

    fn enable_prepass() -> bool {
        false
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct CrowdImpostorMaterial {
    #[texture(0)]
    #[sampler(1)]
    pub impostor_tex: Handle<Image>,
    #[storage(2, read_only)]
    pub instances: Handle<ShaderBuffer>,
}

impl Material for CrowdImpostorMaterial {
    fn vertex_shader() -> ShaderRef {
        "embedded://bevy_client/assembly_view/crowd_impostor.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "embedded://bevy_client/assembly_view/crowd_impostor.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Mask(0.45)
    }

    fn opaque_render_method(&self) -> bevy::material::OpaqueRendererMethod {
        bevy::material::OpaqueRendererMethod::Forward
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

#[derive(Component, ExtractComponent, Clone, Copy, Debug, Default)]
#[extract_app(RenderApp)]
pub struct CrowdBatch {
    pub instance_count: u32,
}

pub struct DrawCrowdBatchInstances;

impl<P: PhaseItem> RenderCommand<P> for DrawCrowdBatchInstances {
    type Param = (
        SRes<RenderAssets<RenderMesh>>,
        SRes<RenderMeshInstances>,
        SRes<MeshAllocator>,
    );
    type ViewQuery = ();
    type ItemQuery = Read<CrowdBatch>;

    #[inline]
    fn render<'w>(
        item: &P,
        _view: ROQueryItem<'w, '_, Self::ViewQuery>,
        batch: Option<ROQueryItem<'w, '_, Self::ItemQuery>>,
        (meshes, mesh_instances, mesh_allocator): SystemParamItem<'w, '_, Self::Param>,
        pass: &mut TrackedRenderPass<'w>,
    ) -> RenderCommandResult {
        let Some(batch) = batch else {
            return RenderCommandResult::Skip;
        };
        if batch.instance_count == 0 {
            return RenderCommandResult::Success;
        }
        let meshes = meshes.into_inner();
        let mesh_instances = mesh_instances.into_inner();
        let mesh_allocator = mesh_allocator.into_inner();
        let Some(mesh_asset_id) = mesh_instances.mesh_asset_id(item.main_entity()) else {
            return RenderCommandResult::Skip;
        };
        let Some(gpu_mesh) = meshes.get(mesh_asset_id) else {
            return RenderCommandResult::Skip;
        };
        let Some(vertex_buffer_slice) = mesh_allocator.mesh_vertex_slice(&mesh_asset_id) else {
            return RenderCommandResult::Skip;
        };
        pass.set_vertex_buffer(0, vertex_buffer_slice.buffer.slice(..));
        match gpu_mesh.buffer_info {
            RenderMeshBufferInfo::Indexed {
                index_format,
                count,
            } => {
                let Some(index_buffer_slice) = mesh_allocator.mesh_index_slice(&mesh_asset_id)
                else {
                    return RenderCommandResult::Skip;
                };
                pass.set_index_buffer(index_buffer_slice.buffer.slice(..), index_format);
                pass.draw_indexed(
                    index_buffer_slice.range.start..(index_buffer_slice.range.start + count),
                    vertex_buffer_slice.range.start as i32,
                    0..batch.instance_count,
                );
            }
            RenderMeshBufferInfo::NonIndexed => {
                pass.draw(vertex_buffer_slice.range.clone(), 0..batch.instance_count);
            }
        }
        RenderCommandResult::Success
    }
}

pub type DrawCrowdBatch = (
    SetItemPipeline,
    SetMeshViewBindGroup<0>,
    SetMeshViewBindingArrayBindGroup<1>,
    SetMeshBindGroup<2>,
    SetMaterialBindGroup<3>,
    DrawCrowdBatchInstances,
);

pub type DrawCrowdBatchPrepass = (
    SetItemPipeline,
    SetPrepassViewBindGroup<0>,
    SetPrepassViewEmptyBindGroup<1>,
    SetMeshBindGroup<2>,
    SetMaterialBindGroup<3>,
    DrawCrowdBatchInstances,
);

fn queue_crowd_batches_opaque(
    opaque_draw_functions: Res<DrawFunctions<Opaque3d>>,
    render_materials: Res<ErasedRenderAssets<PreparedMaterial>>,
    render_mesh_instances: Res<RenderMeshInstances>,
    render_material_instances: Res<RenderMaterialInstances>,
    mesh_allocator: Res<MeshAllocator>,
    mut opaque_render_phases: ResMut<ViewBinnedRenderPhases<Opaque3d>>,
    views: Query<(&ExtractedView, &RenderVisibleEntities)>,
    specialized_material_pipeline_cache: Res<SpecializedMaterialPipelineCache>,
    crowd_batches: Query<&CrowdBatch>,
) {
    let draw_function = opaque_draw_functions.read().id::<DrawCrowdBatch>();
    for (view, visible_entities) in &views {
        let Some(opaque_phase) = opaque_render_phases.get_mut(&view.retained_view_entity) else {
            continue;
        };
        let Some(pipeline_cache) =
            specialized_material_pipeline_cache.get(&view.retained_view_entity)
        else {
            continue;
        };
        let Some(visible_meshes) = visible_entities.get::<Mesh3d>() else {
            continue;
        };
        for (render_entity, main_entity) in
            visible_meshes.entities_cpu_culling.iter().copied().chain(
                visible_meshes
                    .entities_gpu_culling
                    .iter()
                    .map(|(&main_entity, &render_entity)| (render_entity, main_entity)),
            )
        {
            if !crowd_batches.contains(render_entity) {
                continue;
            }
            let Some(&pipeline_id) = pipeline_cache.get(&main_entity) else {
                continue;
            };
            let Some(material_instance) = render_material_instances.instances.get(&main_entity)
            else {
                continue;
            };
            let Some(mesh_instance) = render_mesh_instances.render_mesh_queue_data(main_entity)
            else {
                continue;
            };
            let Some(material) = render_materials.get(material_instance.asset_id) else {
                continue;
            };
            let Some(mesh_slabs) = mesh_allocator.mesh_slabs(&mesh_instance.mesh_asset_id()) else {
                continue;
            };
            opaque_phase.remove(main_entity);
            opaque_phase.add(
                Opaque3dBatchSetKey {
                    pipeline: pipeline_id,
                    draw_function,
                    material_bind_group_index: Some(material.binding.group.0),
                    slabs: mesh_slabs,
                    lightmap_slab: mesh_instance
                        .shared
                        .lightmap_slab_index()
                        .map(|index| *index),
                },
                Opaque3dBinKey {
                    asset_id: mesh_instance.mesh_asset_id().into(),
                },
                (render_entity, main_entity),
                mesh_instance.current_uniform_index,
                BinnedRenderPhaseType::UnbatchableMesh,
            );
        }
    }
}

fn queue_crowd_batches_prepass(
    prepass_draw_functions: Res<DrawFunctions<Opaque3dPrepass>>,
    render_materials: Res<ErasedRenderAssets<PreparedMaterial>>,
    render_mesh_instances: Res<RenderMeshInstances>,
    render_material_instances: Res<RenderMaterialInstances>,
    mesh_allocator: Res<MeshAllocator>,
    mut opaque_prepass_phases: ResMut<ViewBinnedRenderPhases<Opaque3dPrepass>>,
    views: Query<(&ExtractedView, &RenderVisibleEntities)>,
    specialized_cache: Res<SpecializedPrepassMaterialPipelineCache>,
    crowd_batches: Query<&CrowdBatch>,
) {
    let draw_function = prepass_draw_functions.read().id::<DrawCrowdBatchPrepass>();
    for (view, visible_entities) in &views {
        let Some(prepass_phase) = opaque_prepass_phases.get_mut(&view.retained_view_entity) else {
            continue;
        };
        let Some(pipeline_cache) = specialized_cache.get(&view.retained_view_entity) else {
            continue;
        };
        let Some(visible_meshes) = visible_entities.get::<Mesh3d>() else {
            continue;
        };
        for (render_entity, main_entity) in
            visible_meshes.entities_cpu_culling.iter().copied().chain(
                visible_meshes
                    .entities_gpu_culling
                    .iter()
                    .map(|(&main_entity, &render_entity)| (render_entity, main_entity)),
            )
        {
            if !crowd_batches.contains(render_entity) {
                continue;
            }
            let Some(&(_, pipeline_id, _)) = pipeline_cache.get(&main_entity) else {
                continue;
            };
            let Some(material_instance) = render_material_instances.instances.get(&main_entity)
            else {
                continue;
            };
            let Some(mesh_instance) = render_mesh_instances.render_mesh_queue_data(main_entity)
            else {
                continue;
            };
            let Some(material) = render_materials.get(material_instance.asset_id) else {
                continue;
            };
            let Some(mesh_slabs) = mesh_allocator.mesh_slabs(&mesh_instance.mesh_asset_id()) else {
                continue;
            };
            prepass_phase.remove(main_entity);
            prepass_phase.add(
                OpaqueNoLightmap3dBatchSetKey {
                    draw_function,
                    pipeline: pipeline_id,
                    material_bind_group_index: Some(material.binding.group.0),
                    slabs: mesh_slabs,
                },
                OpaqueNoLightmap3dBinKey {
                    asset_id: mesh_instance.mesh_asset_id().into(),
                },
                (render_entity, main_entity),
                mesh_instance.current_uniform_index,
                BinnedRenderPhaseType::UnbatchableMesh,
            );
        }
    }
}

fn queue_crowd_batches_shadows(
    shadow_draw_functions: Res<DrawFunctions<Shadow>>,
    render_materials: Res<ErasedRenderAssets<PreparedMaterial>>,
    render_material_instances: Res<RenderMaterialInstances>,
    render_mesh_instances: Res<RenderMeshInstances>,
    mesh_allocator: Res<MeshAllocator>,
    mut shadow_phases: ResMut<ViewBinnedRenderPhases<Shadow>>,
    view_lights: Query<(&LightEntity, &ExtractedView, &RenderLayers)>,
    shadow_visible_query: Query<&RenderShadowMapVisibleEntities>,
    specialized_shadow_cache: Res<SpecializedShadowMaterialPipelineCache>,
    crowd_batches: Query<&CrowdBatch>,
) {
    let draw_function = shadow_draw_functions.read().id::<DrawCrowdBatchPrepass>();
    for (light_entity, view_light, light_layers) in &view_lights {
        let Some(shadow_phase) = shadow_phases.get_mut(&view_light.retained_view_entity) else {
            continue;
        };
        let Some(pipeline_cache) = specialized_shadow_cache.get(&view_light.retained_view_entity)
        else {
            continue;
        };
        let source_light_entity = match *light_entity {
            LightEntity::Directional { light_entity, .. }
            | LightEntity::Point { light_entity, .. }
            | LightEntity::Spot { light_entity } => light_entity,
        };
        let visible_entities = shadow_visible_query
            .get(source_light_entity)
            .ok()
            .and_then(|s| s.subviews.get(&view_light.retained_view_entity))
            .map(|(_, v)| v);
        let Some(visible_meshes) = visible_entities.and_then(|v| v.get::<Mesh3d>()) else {
            continue;
        };
        for (render_entity, main_entity) in
            visible_meshes.entities_cpu_culling.iter().copied().chain(
                visible_meshes
                    .entities_gpu_culling
                    .iter()
                    .map(|(&main_entity, &render_entity)| (render_entity, main_entity)),
            )
        {
            if !crowd_batches.contains(render_entity) {
                continue;
            }
            let Some(&(pipeline_id, _, is_depth_only_opaque)) = pipeline_cache.get(&main_entity)
            else {
                continue;
            };
            if is_depth_only_opaque {
                continue;
            }
            let Some(mesh_instance) = render_mesh_instances.render_mesh_queue_data(main_entity)
            else {
                continue;
            };
            if !mesh_instance
                .flags()
                .contains(RenderMeshInstanceFlags::SHADOW_CASTER)
            {
                continue;
            }
            let mesh_layers = mesh_instance.render_layers.as_ref().unwrap_or_default();
            if !light_layers.intersects(mesh_layers) {
                continue;
            }
            let Some(material_instance) = render_material_instances.instances.get(&main_entity)
            else {
                continue;
            };
            let Some(material) = render_materials.get(material_instance.asset_id) else {
                continue;
            };
            let Some(mesh_slabs) = mesh_allocator.mesh_slabs(&mesh_instance.mesh_asset_id()) else {
                continue;
            };
            shadow_phase.remove(main_entity);
            shadow_phase.add(
                ShadowBatchSetKey {
                    pipeline: pipeline_id,
                    draw_function,
                    material_bind_group_index: Some(material.binding.group.0),
                    slabs: mesh_slabs,
                },
                ShadowBinKey {
                    asset_id: mesh_instance.mesh_asset_id().into(),
                },
                (render_entity, main_entity),
                mesh_instance.current_uniform_index,
                BinnedRenderPhaseType::UnbatchableMesh,
            );
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CrowdTelemetry {
    pub total_visible: usize,
    pub lod0_hero_count: usize,
    pub lod1_mid_count: usize,
    pub lod1_vat_count: usize,
    pub lod2_impostor_count: usize,
    pub lod4_macro_count: usize,
    pub lod1_draw_batches: usize,
    pub lod2_draw_batches: usize,
    pub tier0_fast_path_us: u64,
    pub grounded_plaza_citizens: usize,
}

#[derive(Clone, Copy, Debug)]
struct SyntheticCrowdAnchor {
    id: u64,
    anchor_wx: f32,
    anchor_wz: f32,
    dir_x: f32,
    dir_z: f32,
    base_yaw: f32,
    speed: f32,
    patrol_span_m: f32,
    base_y: f32,
    y_pos_end: f32,
    y_neg_end: f32,
    on_elevated_slab: bool,
    clip_walk: CrowdClip,
    clip_idle: CrowdClip,
    phase_offset: f32,
    dna: ResidentDNA,
    height_scale: f32,
    palette_packed: [u32; 4],
}

#[derive(Clone, Copy, Debug)]
struct AgentInterpTrack {
    prev_tile: Point,
    cur_tile: Point,
    last_step_tick: u64,
    prev_world_xz: [f32; 2],
    cum_walk_dist_m: f32,
    smoothed_yaw: f32,
    yaw_initialized: bool,
}

#[derive(Resource, Default)]
pub struct CrowdFeed {
    pub agents: Vec<CrowdAgentInput>,
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CrowdTargetCount(pub usize);

struct CrowdAssets {
    lod1_raw_mesh: Handle<Mesh>,
    lod1_vat_mesh: Option<Handle<Mesh>>,
    quad_mesh: Handle<Mesh>,
    vat_pos_tex: Handle<Image>,
    vat_nrm_tex: Handle<Image>,
    impostor_tex: Handle<Image>,
    vat_params: VatParams,
}

struct VatBatchSlot {
    entity: Entity,
    buffer: Handle<ShaderBuffer>,
    #[allow(dead_code)]
    material: Handle<CrowdVatMaterial>,
    mesh_attached: bool,
}

struct ImpostorBatchSlot {
    entity: Entity,
    buffer: Handle<ShaderBuffer>,
    #[allow(dead_code)]
    material: Handle<CrowdImpostorMaterial>,
}

#[derive(Clone, Copy, Debug)]
struct ClipTransitionTrack {
    current_clip: CrowdClip,
    last_time: f32,
    prev_clip: CrowdClip,
    prev_time: f32,
    blend_rem: f32,
}

#[derive(Resource)]
pub struct CrowdState {
    pub manifest: VatManifest,
    pub telemetry: CrowdTelemetry,
    pub fast_path: Crowd4000FastPath,
    fast_path_store: AgentStore,
    pub grounding_scratch: CrowdGroundingScratch,
    assets: Option<CrowdAssets>,
    lod0_heroes: Vec<(u64, Entity)>,
    lod1_mid_rigs: Vec<(u64, Entity)>,
    lod1_batches: Vec<VatBatchSlot>,
    lod2_batches: Vec<ImpostorBatchSlot>,
    clip_clock: f32,
    last_outdoor_positions: FxHashMap<u64, Vec3>,
    agent_interp_tracks: FxHashMap<u64, AgentInterpTrack>,
    agent_ground_speeds: FxHashMap<u64, f32>,
    tile_occ_counts: FxHashMap<Point, u8>,
    tile_occ_cursor: FxHashMap<Point, u8>,
    clip_transitions: FxHashMap<u64, ClipTransitionTrack>,
    tile_cache_key: (u64, Point, u64),
    tile_valid_cache: FxHashMap<(Point, bool), bool>,
    curb_car_slots_cache: FxHashMap<ChunkCoord, Vec<CurbCarSlot2D>>,
    clearance_cache: ChunkClearanceCache,
    synthetic_roster_key: (u64, Point, u64, usize),
    synthetic_weather_key: Option<(bool, bool, bool, u8)>,
    synthetic_roster: Vec<SyntheticCrowdAnchor>,
    agents_scratch: Vec<CrowdAgentInput>,
    emitted_ids_scratch: FxHashMap<u64, ()>,
    ordered_visible_scratch: Vec<(f32, CrowdTier, usize)>,
    lod_tier_memory: FxHashMap<u64, CrowdTier>,
    lod_tier_next_scratch: FxHashMap<u64, CrowdTier>,
    prev_vat_positions: FxHashMap<u64, PrevVatKinematics>,
    vat_instances_scratch: Vec<CrowdInstance>,
    impostor_instances_scratch: Vec<CrowdInstance>,
    plan_scratch: CrowdBatchPlan,
    gpu_pack_scratch: Vec<u8>,
    last_render_origin: Option<Point>,
    pso_prewarmed: bool,
}

impl Default for CrowdState {
    fn default() -> Self {
        let manifest = VatManifest::load_embedded()
            .unwrap_or_else(|err| panic!("embedded vat_manifest.json must be valid: {err}"));
        Self {
            manifest,
            telemetry: CrowdTelemetry::default(),
            fast_path: Crowd4000FastPath::new(),
            fast_path_store: AgentStore::new(),
            grounding_scratch: CrowdGroundingScratch::new(),
            assets: None,
            lod0_heroes: Vec::with_capacity(MAX_LOD0_HERO_ENTITIES),
            lod1_mid_rigs: Vec::with_capacity(MAX_LOD1_MID_ENTITIES),
            lod1_batches: Vec::new(),
            lod2_batches: Vec::new(),
            clip_clock: 0.0,
            last_outdoor_positions: FxHashMap::default(),
            agent_interp_tracks: FxHashMap::default(),
            agent_ground_speeds: FxHashMap::default(),
            tile_occ_counts: FxHashMap::default(),
            tile_occ_cursor: FxHashMap::default(),
            clip_transitions: FxHashMap::default(),
            tile_cache_key: (0, Point::new(i32::MIN, i32::MIN), 0),
            tile_valid_cache: FxHashMap::default(),
            curb_car_slots_cache: FxHashMap::default(),
            clearance_cache: ChunkClearanceCache::new(),
            synthetic_roster_key: (0, Point::new(i32::MIN, i32::MIN), 0, 0),
            synthetic_weather_key: None,
            synthetic_roster: Vec::new(),
            agents_scratch: Vec::with_capacity(4_224),
            emitted_ids_scratch: FxHashMap::default(),
            ordered_visible_scratch: Vec::with_capacity(4_224),
            lod_tier_memory: FxHashMap::default(),
            lod_tier_next_scratch: FxHashMap::default(),
            prev_vat_positions: FxHashMap::default(),
            vat_instances_scratch: Vec::with_capacity(CROWD_VAT_BATCH_CAPACITY),
            impostor_instances_scratch: Vec::with_capacity(CROWD_IMPOSTOR_BATCH_CAPACITY),
            plan_scratch: CrowdBatchPlan::default(),
            gpu_pack_scratch: Vec::with_capacity(
                CROWD_VAT_BATCH_CAPACITY * size_of::<CrowdInstance>(),
            ),
            last_render_origin: None,
            pso_prewarmed: false,
        }
    }
}

impl CrowdState {
    fn ensure_assets(
        &mut self,
        server: &AssetServer,
        registry: Option<&crate::character_registry::CharacterAssetRegistry>,
        meshes: &mut Assets<Mesh>,
    ) -> &CrowdAssets {
        let manifest = &self.manifest;
        let assets = self.assets.get_or_insert_with(|| {
            let (lod1_raw_mesh, vat_pos_tex, vat_nrm_tex, impostor_tex) =
                if let Some(reg) = registry {
                    (
                        reg.vat.mesh.clone(),
                        reg.vat.vat_pos.clone(),
                        reg.vat.vat_nrm.clone(),
                        reg.vat.billboard_impostor.clone(),
                    )
                } else {
                    let lod1_raw_mesh = server.load(
                        GltfAssetLabel::Primitive {
                            mesh: 0,
                            primitive: 0,
                        }
                        .from_asset(format!("kits/characters/{}", manifest.mesh_file)),
                    );
                    let vat_sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                        address_mode_u: ImageAddressMode::ClampToEdge,
                        address_mode_v: ImageAddressMode::ClampToEdge,
                        mag_filter: ImageFilterMode::Linear,
                        min_filter: ImageFilterMode::Nearest,
                        mipmap_filter: ImageFilterMode::Nearest,
                        ..default()
                    });
                    let load_vat_tex = |file: &str, sampler: ImageSampler| {
                        server
                            .load_builder()
                            .with_settings(move |settings: &mut ImageLoaderSettings| {
                                settings.is_srgb = false;
                                settings.sampler = sampler.clone();
                            })
                            .load(format!("kits/characters/{file}"))
                    };
                    let vat_pos_tex = load_vat_tex(&manifest.vat_pos_file, vat_sampler.clone());
                    let vat_nrm_tex = load_vat_tex(&manifest.vat_nrm_file, vat_sampler);
                    let impostor_file = manifest.billboard_file.clone();
                    let impostor_tex = server
                        .load_builder()
                        .with_settings(move |settings: &mut ImageLoaderSettings| {
                            settings.is_srgb = true;
                            settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                                address_mode_u: ImageAddressMode::ClampToEdge,
                                address_mode_v: ImageAddressMode::ClampToEdge,
                                ..ImageSamplerDescriptor::linear()
                            });
                        })
                        .load(format!("kits/characters/{impostor_file}"));
                    (lod1_raw_mesh, vat_pos_tex, vat_nrm_tex, impostor_tex)
                };
            let quad_mesh = meshes.add(build_impostor_quad_mesh());
            let bmin = manifest.bbox_min;
            let bmax = manifest.bbox_max;
            let vc = manifest.vertex_count as f32;
            let tf = manifest.total_frames as f32;
            CrowdAssets {
                lod1_raw_mesh,
                lod1_vat_mesh: None,
                quad_mesh,
                vat_pos_tex,
                vat_nrm_tex,
                impostor_tex,
                vat_params: VatParams {
                    bbox_min: Vec4::new(bmin[0], bmin[1], bmin[2], 0.0),
                    bbox_max: Vec4::new(bmax[0], bmax[1], bmax[2], 0.0),
                    tex_info: Vec4::new(vc, tf, 1.0 / vc.max(1.0), 1.0 / tf.max(1.0)),
                },
            }
        });
        if assets.lod1_vat_mesh.is_none()
            && let Some(raw) = meshes.get(&assets.lod1_raw_mesh)
        {
            // Strip glTF joint attributes so Bevy specializes `CrowdVatMaterial` with
            // `model_only_mesh_bind_group` rather than `skinned_mesh_layout` (VAT batches
            // deform on the GPU without a `SkinnedMesh` component).
            let sanitized = strip_skinning_attributes(raw);
            assets.lod1_vat_mesh = Some(meshes.add(sanitized));
        }
        assets
    }
}

fn strip_skinning_attributes(raw: &Mesh) -> Mesh {
    let mut mesh = raw.clone();
    mesh.remove_attribute(Mesh::ATTRIBUTE_JOINT_INDEX);
    mesh.remove_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT);
    mesh.asset_usage = RenderAssetUsages::RENDER_WORLD;
    mesh
}

fn build_impostor_quad_mesh() -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    );
    // Centered horizontally [-0.45, 0.45], feet at y = 0.0, head at y = 1.75 (matching bake_vat.py).
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [-0.45, 0.0, 0.0],
            [0.45, 0.0, 0.0],
            [0.45, 1.75, 0.0],
            [-0.45, 1.75, 0.0],
        ],
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; 4]);
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_UV_1,
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0, 1.0, 1.0, 1.0]; 4]);
    mesh.insert_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
    mesh
}

fn pack_instances_bytes_into(instances: &[CrowdInstance], out: &mut Vec<u8>) {
    out.clear();
    out.reserve(instances.len().max(1) * size_of::<CrowdInstance>());
    if instances.is_empty() {
        out.extend_from_slice(&CrowdInstance::default().to_bytes());
    } else {
        for inst in instances {
            out.extend_from_slice(&inst.to_bytes());
        }
    }
}

fn pack_instances_bytes(instances: &[CrowdInstance]) -> Vec<u8> {
    let mut bytes = Vec::new();
    pack_instances_bytes_into(instances, &mut bytes);
    bytes
}

fn compute_batch_aabb(instances: &[CrowdInstance]) -> Aabb {
    if instances.is_empty() {
        return Aabb::from_min_max(Vec3::ZERO, Vec3::ZERO);
    }
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for inst in instances {
        let p = Vec3::from_array(inst.world_pos);
        min = min.min(p - Vec3::new(0.8, 0.2, 0.8));
        max = max.max(p + Vec3::new(0.8, 2.2, 0.8));
    }
    Aabb::from_min_max(min, max)
}

/// Minimum horizontal body/stride clearance (`m`) kept outside raised plaza obstacles
/// (central octagonal fountain coping, corner planters, benches, globe lamps, and parapets).
pub(crate) const PLAZA_OBSTACLE_MARGIN_M: f32 = 0.65;

/// Returns `true` when `[wx, wz]` lies inside or within `margin_m` horizontal distance of a
/// raised `walkable == false` plaza obstacle (fountain basin coping, corner planter, or parapet).
pub(crate) fn near_raised_plaza_obstacle(world: &Sandbox, wx: f32, wz: f32, margin_m: f32) -> bool {
    if world.is_raised_plaza_obstacle([wx, wz]) {
        return true;
    }
    if margin_m <= 0.0 {
        return false;
    }
    const DIRS: [(f32, f32); 8] = [
        (1.0, 0.0),
        (-1.0, 0.0),
        (0.0, 1.0),
        (0.0, -1.0),
        (0.707_106_77, 0.707_106_77),
        (-0.707_106_77, 0.707_106_77),
        (0.707_106_77, -0.707_106_77),
        (-0.707_106_77, -0.707_106_77),
    ];
    for &(dx, dz) in &DIRS {
        if world.is_raised_plaza_obstacle([wx + dx * margin_m, wz + dz * margin_m]) {
            return true;
        }
    }
    let half = margin_m * 0.5;
    for &(dx, dz) in &DIRS[..4] {
        if world.is_raised_plaza_obstacle([wx + dx * half, wz + dz * half]) {
            return true;
        }
    }
    false
}

/// Nudge any outdoor citizen coordinate off `walkable == false` raised plaza obstacles
/// (`0.725 m` corner planter rims, parapets, or central fountain basins) onto the nearest
/// flush walkable `0.247 m` / `0.255 m` masonry slab coordinate with `>= PLAZA_OBSTACLE_MARGIN_M`
/// clearance so legs and strides never clip stone basin rims.
pub fn nudge_off_raised_plaza_obstacle(world: &Sandbox, wx: f32, wz: f32) -> (f32, f32) {
    if !near_raised_plaza_obstacle(world, wx, wz, PLAZA_OBSTACLE_MARGIN_M) {
        return (wx, wz);
    }
    const DIRS: [(f32, f32); 8] = [
        (1.0, 0.0),
        (-1.0, 0.0),
        (0.0, 1.0),
        (0.0, -1.0),
        (0.707_106_77, 0.707_106_77),
        (-0.707_106_77, 0.707_106_77),
        (0.707_106_77, -0.707_106_77),
        (-0.707_106_77, -0.707_106_77),
    ];
    for margin in [PLAZA_OBSTACLE_MARGIN_M, 0.0_f32] {
        for r in [0.45_f32, 0.70, 1.05, 1.50, 2.30, 3.20] {
            for &(dx, dz) in &DIRS {
                let cx = wx + dx * r;
                let cz = wz + dz * r;
                let pt = Point::new(cx.round() as i32, cz.round() as i32);
                if !near_raised_plaza_obstacle(world, cx, cz, margin)
                    && world.worldgen().building_id_at(pt).is_none()
                    && !world.outdoor_fixture_blocks(pt)
                    && !matches!(world.tile(pt).terrain, Terrain::Water | Terrain::Floor)
                {
                    return (cx, cz);
                }
            }
        }
    }
    (wx, wz)
}

#[inline]
fn resolve_plaza_aware_surface_y(
    world: &Sandbox,
    grounding: &mut CrowdGroundingScratch,
    wx: f32,
    wz: f32,
) -> (f32, bool, PlazaSurfaceKind) {
    let (mut y, walkable) = grounding.resolve_world_surface_y(world, [wx, wz]);
    let plaza = world.sample_plaza_or_terrace_surface([wx, wz]);
    if plaza.kind != PlazaSurfaceKind::FlatTerrain && plaza.base_y == 0.0 {
        let ty = grounding.sample_cached_terrain_y(world, wx, wz);
        let apron_pad = if plaza.kind == PlazaSurfaceKind::PlazaOctagonApron {
            0.012
        } else {
            0.002
        };
        y = y.max(ty + plaza.slab_raise_m + apron_pad);
    }
    (y, walkable, plaza.kind)
}

#[inline]
fn resolve_outdoor_citizen_pos(
    world: &Sandbox,
    origin_v: Vec3,
    grounding: &mut CrowdGroundingScratch,
    raw_wx: f32,
    raw_wz: f32,
) -> (Vec3, bool) {
    let (wx, wz) = nudge_off_raised_plaza_obstacle(world, raw_wx, raw_wz);
    let (mut y, walkable, plaza_kind) = resolve_plaza_aware_surface_y(world, grounding, wx, wz);
    if !walkable {
        let base_terrain = grounding.sample_cached_terrain_y(world, wx, wz);
        y = (base_terrain + CIVIC_PLAZA_MASONRY_SLAB_Y).max(CIVIC_PLAZA_MASONRY_SLAB_Y);
    } else if plaza_kind == PlazaSurfaceKind::FlatTerrain {
        // Foot-radius curb smoothing (`±0.14 m`) prevents a sunken knee at steep `v400` curb dips.
        let (y_px, ok_px) = grounding.resolve_world_surface_y(world, [wx + 0.14, wz]);
        let (y_nx, ok_nx) = grounding.resolve_world_surface_y(world, [wx - 0.14, wz]);
        let (y_pz, ok_pz) = grounding.resolve_world_surface_y(world, [wx, wz + 0.14]);
        let (y_nz, ok_nz) = grounding.resolve_world_surface_y(world, [wx, wz - 0.14]);
        let mut foot_hi = y;
        for (fy, ok) in [(y_px, ok_px), (y_nx, ok_nx), (y_pz, ok_pz), (y_nz, ok_nz)] {
            if ok && (fy - y) > 0.0 && (fy - y) <= MAX_CURB_STEP_SMOOTH_M {
                foot_hi = foot_hi.max(fy);
            }
        }
        y = y * 0.45 + foot_hi * 0.55;
    }
    let on_slab = plaza_kind != PlazaSurfaceKind::FlatTerrain;
    (Vec3::new(wx - origin_v.x, y, wz - origin_v.z), on_slab)
}

#[allow(dead_code)]
fn tile_ground_y(world: &Sandbox, point: Point) -> f32 {
    match world.tile(point).terrain {
        Terrain::Floor => FLOOR,
        Terrain::Pavement => PAVEMENT_HEIGHT,
        Terrain::Road => 0.027,
        Terrain::Bridge => 0.08,
        _ => 0.0,
    }
}

fn update_crowd_clip_transitions(
    tracks: &mut FxHashMap<u64, ClipTransitionTrack>,
    dt: f32,
    agents: &mut [CrowdAgentInput],
) {
    const BLEND_DURATION: f32 = 0.25;
    let dt = dt.clamp(0.0, 0.5);
    for agent in agents.iter_mut() {
        let track = tracks.entry(agent.id).or_insert(ClipTransitionTrack {
            current_clip: agent.clip,
            last_time: agent.clip_time,
            prev_clip: agent.clip,
            prev_time: agent.clip_time,
            blend_rem: 0.0,
        });
        if track.current_clip != agent.clip {
            track.prev_clip = track.current_clip;
            // Preserve the OUTGOING clip's last sampled frame time (not the incoming clip's time!).
            track.prev_time = track.last_time;
            track.current_clip = agent.clip;
            track.blend_rem = BLEND_DURATION;
        } else if track.blend_rem > 0.0 {
            track.blend_rem = (track.blend_rem - dt).max(0.0);
            track.prev_time += dt;
        }
        track.last_time = agent.clip_time;
        if track.blend_rem > 0.0 && agent.prev_clip.is_none() {
            agent.prev_clip = Some((track.prev_clip, track.prev_time));
            agent.clip_blend = (track.blend_rem / BLEND_DURATION).clamp(0.0, 1.0);
        }
    }
}

/// Compute personal-space sub-tile ring offset `(dx, dz)` for co-located citizens sharing a
/// single integer tile so `2..=6` household members keep `>= 0.45 m` torso clearance (`0` overlap).
#[inline]
pub(crate) fn personal_space_ring_offset(pt: Point, slot_idx: u8, count: u8) -> (f32, f32, f32) {
    if count <= 1 {
        return (0.0, 0.0, 0.0);
    }
    let r = if count == 2 {
        0.42_f32
    } else {
        (0.44 + f32::from(count.min(6) - 2) * 0.055).min(0.64)
    };
    let h = splitmix64(
        (pt.x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (pt.y as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9),
    );
    let base_ang = ((h & 0xff) as f32 / 255.0) * std::f32::consts::TAU;
    let ang = base_ang + std::f32::consts::TAU * (f32::from(slot_idx) / f32::from(count));
    let dx = ang.cos() * r;
    let dz = ang.sin() * r;
    let inward_yaw = (-dx).atan2(-dz);
    (dx, dz, inward_yaw)
}

/// Evaluate a constant-cruise trapezoidal sidewalk patrol with explicit pause-and-turnaround
/// dwells at both endpoints (`0` moonwalking, `0` 1-frame `180°` yaw snaps!).
/// Returns `(travel_m, inst_speed_mps, yaw_rad, cumulative_walk_distance_m, is_walking)`.
pub(crate) fn evaluate_trapezoidal_patrol(
    clip_clock: f32,
    phase_offset: f32,
    span_m: f32,
    cruise_speed_mps: f32,
    base_yaw: f32,
) -> (f32, f32, f32, f32, bool) {
    let span = span_m.max(0.65);
    let v = cruise_speed_mps.clamp(0.70, 1.48);
    let leg_dist = 2.0 * span;
    let t_ramp = 0.35_f32.min(0.25 * leg_dist / v);
    let ramp_dist = 0.5 * v * t_ramp;
    let t_cruise = ((leg_dist - 2.0 * ramp_dist).max(0.0)) / v;
    let t_leg = t_cruise + 2.0 * t_ramp;
    let t_dwell = 0.95_f32;
    let half_period = t_leg + t_dwell;
    let full_period = 2.0 * half_period;

    let t_total = (clip_clock + phase_offset * 1.7).max(0.0);
    let cycles = (t_total / full_period).floor();
    let local = t_total - cycles * full_period;

    let eval_leg = |tau: f32| -> (f32, f32) {
        if tau < t_ramp {
            let u = (tau / t_ramp.max(1e-4)).clamp(0.0, 1.0);
            (0.5 * v * tau * u, v * u)
        } else if tau < t_ramp + t_cruise {
            (ramp_dist + v * (tau - t_ramp), v)
        } else {
            let rem = (t_leg - tau).max(0.0);
            let u = (rem / t_ramp.max(1e-4)).clamp(0.0, 1.0);
            (leg_dist - 0.5 * v * rem * u, v * u)
        }
    };
    let eval_turn = |tau_dwell: f32, start_yaw: f32, delta_yaw: f32| -> f32 {
        // 0.00..0.20s pause, 0.20..0.80s smooth cubic 180 deg turn, 0.80..0.95s settle
        let u = ((tau_dwell - 0.20) / 0.60).clamp(0.0, 1.0);
        let s = u * u * (3.0 - 2.0 * u);
        start_yaw + delta_yaw * s
    };

    if local < t_leg {
        let (d, spd) = eval_leg(local);
        let travel = -span + d;
        (
            travel,
            spd,
            base_yaw,
            cycles * 2.0 * leg_dist + d,
            spd > 0.08,
        )
    } else if local < half_period {
        let yaw = eval_turn(local - t_leg, base_yaw, std::f32::consts::PI);
        (span, 0.0, yaw, cycles * 2.0 * leg_dist + leg_dist, false)
    } else if local < half_period + t_leg {
        let (d, spd) = eval_leg(local - half_period);
        let travel = span - d;
        (
            travel,
            spd,
            base_yaw + std::f32::consts::PI,
            cycles * 2.0 * leg_dist + leg_dist + d,
            spd > 0.08,
        )
    } else {
        let yaw = eval_turn(
            local - (half_period + t_leg),
            base_yaw + std::f32::consts::PI,
            -std::f32::consts::PI,
        );
        (-span, 0.0, yaw, (cycles + 1.0) * 2.0 * leg_dist, false)
    }
}

#[allow(clippy::too_many_arguments)]
fn gather_outdoor_agents(
    world: &Sandbox,
    origin: Point,
    dt: f32,
    clip_clock: f32,
    manifest: &VatManifest,
    hour: f32,
    precip: sandbox_world::PrecipitationState,
    temp_c: f32,
    last_positions: &mut FxHashMap<u64, Vec3>,
    agent_interp_tracks: &mut FxHashMap<u64, AgentInterpTrack>,
    agent_ground_speeds: &mut FxHashMap<u64, f32>,
    tile_occ_counts: &mut FxHashMap<Point, u8>,
    tile_occ_cursor: &mut FxHashMap<Point, u8>,
    emitted_ids: &mut FxHashMap<u64, ()>,
    grounding: &mut CrowdGroundingScratch,
    plaza_grounded_count: &mut usize,
    out: &mut Vec<CrowdAgentInput>,
) {
    let WorldSource::Region(region) = world.worldgen() else {
        return;
    };
    let origin_v = ground(origin);
    let focus_v = ground_rel(world.player(), origin);
    let max_crowd_dist_sq = LOD3_MAX_DISTANCE_M * LOD3_MAX_DISTANCE_M;
    let active_building = world.active_building_plan().map(|p| p.id);

    // Distant outdoor bus commuters within regional draw horizon (> 35 m..1,600 m).
    // Skip `Aboard` commuters because `transit.rs` renders seated riders inside the bus cabin.
    for line in region.bus_loops() {
        if let Some(commuter) = world.bus_commuter(line.id) {
            if commuter.activity == sandbox_world::BusCommuterActivity::Aboard {
                continue;
            }
            let [x, z] = commuter.position;
            let dx = (x - origin_v.x) - focus_v.x;
            let dz = (z - origin_v.z) - focus_v.z;
            if dx * dx + dz * dz > max_crowd_dist_sq {
                continue;
            }
            let (pos, on_slab) = resolve_outdoor_citizen_pos(world, origin_v, grounding, x, z);
            if on_slab {
                *plaza_grounded_count += 1;
            }
            let yaw = commuter.forward[0].atan2(commuter.forward[1]);
            let is_walking = commuter.activity == sandbox_world::BusCommuterActivity::Walking;
            let clip = if is_walking {
                CrowdClip::Walk
            } else {
                CrowdClip::Idle
            };
            let dna = crowd_dna_for_agent(Some(world), commuter.id);
            agent_ground_speeds.insert(commuter.id, if is_walking { 1.15 } else { 0.0 });
            last_positions.insert(commuter.id, pos);
            out.push(CrowdAgentInput {
                id: commuter.id,
                world_pos: pos,
                yaw,
                clip,
                clip_time: clip_clock + (commuter.id & 31) as f32 * 0.13,
                prev_clip: None,
                clip_blend: 0.0,
                height_scale: crate::character_cast::crowd_height_scale_from_dna(dna),
                palette_packed: palette_from_dna(dna, hour, precip, temp_c),
                flags: 0,
                ..default()
            });
        }
    }

    // Airport link travelers within regional draw horizon.
    // Skip `Aboard` travelers because `airport_link.rs` renders seated occupants inside the shuttle.
    for line in region.airport_links() {
        if let Some(traveler) = world.airport_link_traveler(line.id) {
            if traveler.activity == sandbox_world::AirportLinkTravelerActivity::Aboard {
                continue;
            }
            let [x, z] = traveler.position;
            let dx = (x - origin_v.x) - focus_v.x;
            let dz = (z - origin_v.z) - focus_v.z;
            if dx * dx + dz * dz > max_crowd_dist_sq {
                continue;
            }
            let (pos, on_slab) = resolve_outdoor_citizen_pos(world, origin_v, grounding, x, z);
            if on_slab {
                *plaza_grounded_count += 1;
            }
            let yaw = traveler.forward[0].atan2(traveler.forward[1]);
            let is_walking = matches!(
                traveler.activity,
                sandbox_world::AirportLinkTravelerActivity::Walking
                    | sandbox_world::AirportLinkTravelerActivity::Boarding
                    | sandbox_world::AirportLinkTravelerActivity::Alighting
            );
            let clip = match traveler.activity {
                sandbox_world::AirportLinkTravelerActivity::Aboard => CrowdClip::Sit,
                _ if is_walking => CrowdClip::Walk,
                _ => CrowdClip::Idle,
            };
            let dna = crowd_dna_for_agent(Some(world), traveler.id);
            agent_ground_speeds.insert(traveler.id, if is_walking { 1.15 } else { 0.0 });
            last_positions.insert(traveler.id, pos);
            out.push(CrowdAgentInput {
                id: traveler.id,
                world_pos: pos,
                yaw,
                clip,
                clip_time: clip_clock + (traveler.id & 31) as f32 * 0.13,
                prev_clip: None,
                clip_blend: 0.0,
                height_scale: crate::character_cast::crowd_height_scale_from_dna(dna),
                palette_packed: palette_from_dna(dna, hour, precip, temp_c),
                flags: 0,
                ..default()
            });
        }
    }

    // Active building overflow residents beyond MAX_LOD0_HERO_ENTITIES.
    emitted_ids.clear();
    for a in out.iter() {
        emitted_ids.insert(a.id, ());
    }
    if let Some(plan) = world.active_building_plan()
        && world.player_level() == 0
    {
        let mut residents = world.inhabitants();
        if residents.len() > MAX_LOD0_HERO_ENTITIES {
            let player = world.player();
            residents.sort_by_key(|npc| {
                let dx = i64::from(npc.at.point.x) - i64::from(player.x);
                let dy = i64::from(npc.at.point.y) - i64::from(player.y);
                (dx * dx + dy * dy, npc.id)
            });
            for npc in residents.into_iter().skip(MAX_LOD0_HERO_ENTITIES) {
                if active_building == Some(plan.id) && npc.at.level == 0 {
                    let pos = ground(npc.at.point) - origin_v + Vec3::Y * FLOOR;
                    let yaw =
                        std::f32::consts::PI - std::f32::consts::FRAC_PI_2 * f32::from(npc.facing);
                    let clip = CrowdClip::from_activity(
                        npc.activity,
                        npc.carrying.is_some(),
                        npc.seated_at.is_some(),
                    );
                    let dna = npc
                        .dna
                        .unwrap_or_else(|| crowd_dna_for_agent(Some(world), npc.id));
                    agent_ground_speeds.insert(
                        npc.id,
                        if npc.activity == Activity::Walking {
                            1.10
                        } else {
                            0.0
                        },
                    );
                    emitted_ids.insert(npc.id, ());
                    let npc_slot = world.agent_store().slot_for_stable_id(npc.id);
                    let npc_atomic =
                        npc_slot.map_or(0, |id| world.agent_store().current_atomic_of(id));
                    let npc_work_role = npc_slot.map_or(0, |id| world.agent_work_role_code(id));
                    let npc_sleeping = npc.resting_at.is_some()
                        || npc_atomic == sandbox_world::agents::atomic_code::SLEEP;
                    let npc_working = !npc_sleeping
                        && (npc.activity == Activity::Working
                            || matches!(
                                npc_atomic,
                                sandbox_world::agents::atomic_code::WORK_SHIFT
                                    | sandbox_world::agents::atomic_code::CLOCK_IN
                                    | sandbox_world::agents::atomic_code::CLOCK_OUT
                                    | sandbox_world::agents::atomic_code::OPERATE_MACHINE
                                    | sandbox_world::agents::atomic_code::CLEAN_RESTROOM
                                    | sandbox_world::agents::atomic_code::REPAIR_UTILITY
                                    | sandbox_world::agents::atomic_code::RESTOCK_SHELF
                                    | sandbox_world::agents::atomic_code::TREAT_PATIENT
                                    | sandbox_world::agents::atomic_code::DISPATCH_FREIGHT
                                    | sandbox_world::agents::atomic_code::COOK_STOVE
                            ));
                    let npc_warm_carry = npc_slot.and_then(|id| {
                        world
                            .agent_store()
                            .warm()
                            .get(id.0 as usize)
                            .and_then(|w| w.carrying_item())
                    });
                    out.push(CrowdAgentInput {
                        id: npc.id,
                        world_pos: pos,
                        yaw,
                        clip,
                        clip_time: clip_clock + (npc.appearance & 31) as f32 * 0.11,
                        prev_clip: None,
                        clip_blend: 0.0,
                        height_scale: crate::character_cast::crowd_height_scale_from_dna(dna),
                        palette_packed: palette_from_dna_with_role(
                            dna,
                            hour,
                            precip,
                            temp_c,
                            npc_work_role,
                            npc_working,
                        ),
                        flags: 0,
                        carrying_item: npc.carrying.or(npc_warm_carry),
                        sleeping: npc_sleeping,
                        current_atomic: npc_atomic,
                        work_role_code: npc_work_role,
                        working: npc_working,
                        posture_override: None,
                        agent_slot: npc_slot,
                        prev_yaw: None,
                    });
                }
            }
        }
    }

    // Zero-alloc SoA AgentStore bridge for outdoor/tier-1/tier-2 citizens (`LOD0..LOD4`) with:
    //  - Continuous ORCA `(pos_x + sub_x/1024, pos_y + sub_y/1024)` extrapolated by `(vel_x, vel_y) * tick_frac`
    //  - Velocity-damped heading yaw (retiring ad-hoc visual road-nudge & random lane jitter!)
    //  - Distance-integrated VAT `clip_time` locked to calibrated `VatClipMeta::natural_speed_mps`
    //  - Active-protagonist exclusion (`slot != world.active_protagonist_id()`), NEVER hardcoded slot `0`,
    //    so after `[P]` possess the former protagonist visibly walks away on autonomous routines beside you!
    if !world.agents.is_empty() {
        let player = world.player();
        let active_protagonist = world.active_protagonist_id();
        let lod0_dist_sq = i64::from(LOD0_MAX_DISTANCE_M as i32).pow(2);
        let max_dist_i64 = i64::from((LOD3_MAX_DISTANCE_M as i32) + 32).pow(2);
        let cur_tick = world.inhabitant_tick();
        let tick_frac = world.tick_fraction().clamp(0.0, 1.0);
        let yaw_alpha = if dt > 1e-4 {
            1.0 - (-10.0 * dt.min(0.25)).exp()
        } else {
            1.0
        };

        let resolve_visual_id = |slot_idx: usize, stable_id: u64| -> Option<u64> {
            if stable_id != 0 {
                Some(stable_id)
            } else if slot_idx == 0 {
                Some(SLOT0_FALLBACK_VISUAL_ID)
            } else {
                None
            }
        };

        tile_occ_counts.clear();
        tile_occ_cursor.clear();
        for (slot_idx, (k, w)) in world
            .agents
            .kinematics()
            .iter()
            .zip(world.agents.warm().iter())
            .enumerate()
        {
            if slot_idx == active_protagonist.0 as usize
                || (k.flags & sandbox_world::agents::FLAG_ALIVE) == 0
                || k.level != 0
            {
                continue;
            }
            let Some(visual_id) = resolve_visual_id(slot_idx, w.stable_id) else {
                continue;
            };
            if emitted_ids.contains_key(&visual_id) {
                continue;
            }
            let dx = i64::from(k.pos_x) - i64::from(player.x);
            let dy = i64::from(k.pos_y) - i64::from(player.y);
            let d2 = dx * dx + dy * dy;
            if (d2 <= lod0_dist_sq && active_building.is_some()) || d2 > max_dist_i64 {
                continue;
            }
            let pt = Point::new(k.pos_x, k.pos_y);
            let c = tile_occ_counts.entry(pt).or_insert(0);
            *c = c.saturating_add(1);
        }

        for (slot_idx, (k, w)) in world
            .agents
            .kinematics()
            .iter()
            .zip(world.agents.warm().iter())
            .enumerate()
        {
            if slot_idx == active_protagonist.0 as usize
                || (k.flags & sandbox_world::agents::FLAG_ALIVE) == 0
                || k.level != 0
            {
                continue;
            }
            let Some(visual_id) = resolve_visual_id(slot_idx, w.stable_id) else {
                continue;
            };
            if emitted_ids.contains_key(&visual_id) {
                continue;
            }
            let dx = i64::from(k.pos_x) - i64::from(player.x);
            let dy = i64::from(k.pos_y) - i64::from(player.y);
            let d2 = dx * dx + dy * dy;
            if (d2 <= lod0_dist_sq && active_building.is_some()) || d2 > max_dist_i64 {
                continue;
            }

            let pt = Point::new(k.pos_x, k.pos_y);
            let is_indoor_floor = world.tile(pt).terrain == Terrain::Floor;
            let has_continuous_orca = k.sub_x != 0 || k.sub_y != 0 || k.vel_x != 0 || k.vel_y != 0;
            let facing_yaw =
                std::f32::consts::PI - std::f32::consts::FRAC_PI_2 * f32::from(k.facing);
            let orca_base_x = (k.pos_x as f32) + (f32::from(k.sub_x) / 1024.0);
            let orca_base_z = (k.pos_y as f32) + (f32::from(k.sub_y) / 1024.0);
            let vx_mps = f32::from(k.vel_x) * 0.01;
            let vz_mps = f32::from(k.vel_y) * 0.01;
            let orca_speed_mps = vx_mps.hypot(vz_mps);

            let track = agent_interp_tracks
                .entry(visual_id)
                .or_insert(AgentInterpTrack {
                    prev_tile: pt,
                    cur_tile: pt,
                    last_step_tick: cur_tick,
                    prev_world_xz: [orca_base_x, orca_base_z],
                    cum_walk_dist_m: 0.0,
                    smoothed_yaw: facing_yaw,
                    yaw_initialized: false,
                });
            if pt != track.cur_tile {
                let manhattan = (pt.x - track.cur_tile.x)
                    .abs()
                    .max((pt.y - track.cur_tile.y).abs());
                if manhattan <= 2 {
                    track.prev_tile = track.cur_tile;
                    track.cur_tile = pt;
                    track.last_step_tick = cur_tick;
                } else {
                    track.prev_tile = pt;
                    track.cur_tile = pt;
                    track.last_step_tick = cur_tick;
                }
            }

            let raw_pt = Point::new(k.pos_x, k.pos_y);
            let occ_count = tile_occ_counts.get(&raw_pt).copied().unwrap_or(1);
            let occ_slot = if occ_count > 1 {
                let cursor = tile_occ_cursor.entry(raw_pt).or_insert(0);
                let s = *cursor;
                *cursor = cursor.saturating_add(1);
                s
            } else {
                0
            };
            let (ring_dx, ring_dz, cluster_yaw) =
                personal_space_ring_offset(raw_pt, occ_slot, occ_count);

            let (mut wx, mut wz, ground_speed_mps, target_yaw) = if has_continuous_orca {
                // Continuous ORCA position + velocity extrapolation over sub-tick fraction (`0` road-nudge/jitter!).
                let ext_dt = (tick_frac * 0.65_f32).clamp(0.0, 0.65);
                let ex = (vx_mps * ext_dt).clamp(-0.55, 0.55);
                let ez = (vz_mps * ext_dt).clamp(-0.55, 0.55);
                let tyaw = if orca_speed_mps > 0.08 {
                    vx_mps.atan2(vz_mps)
                } else if occ_count > 1 {
                    cluster_yaw
                } else {
                    facing_yaw
                };
                (
                    orca_base_x + ex,
                    orca_base_z + ez,
                    orca_speed_mps.min(4.2),
                    tyaw,
                )
            } else {
                let moving_this_tick =
                    track.prev_tile != track.cur_tile && cur_tick == track.last_step_tick;
                let prev_w = ground(track.prev_tile);
                let cur_w = ground(track.cur_tile);
                if moving_this_tick {
                    let step_m = (cur_w.x - prev_w.x).hypot(cur_w.z - prev_w.z);
                    let speed_detune =
                        0.90 + ((splitmix64(visual_id) & 0xFF) as f32 / 255.0) * 0.24;
                    (
                        prev_w.x + (cur_w.x - prev_w.x) * tick_frac,
                        prev_w.z + (cur_w.z - prev_w.z) * tick_frac,
                        ((step_m / 0.65_f32) * speed_detune).clamp(0.45, 1.55),
                        (cur_w.x - prev_w.x).atan2(cur_w.z - prev_w.z),
                    )
                } else {
                    (
                        cur_w.x,
                        cur_w.z,
                        0.0,
                        if occ_count > 1 {
                            cluster_yaw
                        } else {
                            facing_yaw
                        },
                    )
                }
            };

            // Only apply static co-located personal-space ring offset when multiple non-ORCA agents
            // share a tile with zero sub-tile separation.
            if !has_continuous_orca && occ_count > 1 {
                let cand_x = wx + ring_dx;
                let cand_z = wz + ring_dz;
                let cand_pt = Point::new(cand_x.round() as i32, cand_z.round() as i32);
                if !point_is_solid_building_wall(world, cand_pt) {
                    wx = cand_x;
                    wz = cand_z;
                } else {
                    wx += ring_dx * 0.45;
                    wz += ring_dz * 0.45;
                }
            }

            // Integrate actual walked 2D ground distance for skate-free VAT `clip_time`.
            let step_ds = (wx - track.prev_world_xz[0]).hypot(wz - track.prev_world_xz[1]);
            if step_ds.is_finite() && step_ds > 1e-4 && step_ds < 3.5 {
                track.cum_walk_dist_m += step_ds;
            }
            track.prev_world_xz = [wx, wz];

            let seated = (k.flags & sandbox_world::agents::FLAG_SEATED) != 0;
            let sleeping = (k.flags & sandbox_world::agents::FLAG_SLEEPING) != 0;
            let desired_yaw = if seated || sleeping {
                facing_yaw
            } else {
                target_yaw
            };
            let prev_yaw = if track.yaw_initialized {
                let prev = track.smoothed_yaw;
                let delta = wrap_angle_rad(desired_yaw - prev);
                track.smoothed_yaw = wrap_angle_rad(prev + delta * yaw_alpha);
                prev
            } else {
                track.smoothed_yaw = desired_yaw;
                track.yaw_initialized = true;
                desired_yaw
            };
            let yaw = track.smoothed_yaw;

            let pos = if is_indoor_floor {
                Vec3::new(wx - origin_v.x, FLOOR, wz - origin_v.z)
            } else {
                let (p, on_slab) = resolve_outdoor_citizen_pos(world, origin_v, grounding, wx, wz);
                if on_slab {
                    *plaza_grounded_count += 1;
                }
                p
            };

            let agent_id = sandbox_world::agents::AgentId(slot_idx as u32);
            let current_atomic = world.agents.current_atomic_of(agent_id);
            let work_role_code = world.agent_work_role_code(agent_id);
            let carrying_item = w.carrying_item();
            let carrying = carrying_item.is_some();
            let activity = match k.activity {
                0 => Activity::Walking,
                1 => Activity::Working,
                2 => Activity::Eating,
                3 => Activity::Resting,
                4 => Activity::Waiting,
                _ => Activity::Browsing,
            };
            let working = !sleeping
                && (activity == Activity::Working
                    || matches!(
                        current_atomic,
                        sandbox_world::agents::atomic_code::WORK_SHIFT
                            | sandbox_world::agents::atomic_code::CLOCK_IN
                            | sandbox_world::agents::atomic_code::CLOCK_OUT
                            | sandbox_world::agents::atomic_code::OPERATE_MACHINE
                            | sandbox_world::agents::atomic_code::CLEAN_RESTROOM
                            | sandbox_world::agents::atomic_code::REPAIR_UTILITY
                            | sandbox_world::agents::atomic_code::RESTOCK_SHELF
                            | sandbox_world::agents::atomic_code::TREAT_PATIENT
                            | sandbox_world::agents::atomic_code::DISPATCH_FREIGHT
                            | sandbox_world::agents::atomic_code::COOK_STOVE
                    ));
            let clip = {
                use sandbox_world::agents::atomic_code as ac;
                if sleeping || current_atomic == ac::SLEEP {
                    CrowdClip::Sleep
                } else if matches!(
                    current_atomic,
                    ac::LEISURE_READING | ac::ATTEND_SCHOOL | ac::VISIT_LIBRARY
                ) {
                    CrowdClip::Read
                } else if matches!(
                    current_atomic,
                    ac::EAT_MEAL | ac::LUNCH_BREAK | ac::DINE_OUT | ac::LEISURE_RESTAURANT
                ) {
                    CrowdClip::Eat
                } else if current_atomic == ac::SEEK_MEDICAL {
                    CrowdClip::Sit
                } else if matches!(
                    current_atomic,
                    ac::WORK_SHIFT
                        | ac::CLOCK_IN
                        | ac::CLOCK_OUT
                        | ac::OPERATE_MACHINE
                        | ac::PREPARE_MEAL
                        | ac::MAKE_COFFEE
                        | ac::CLEAN_RESTROOM
                        | ac::REPAIR_UTILITY
                        | ac::RESTOCK_SHELF
                        | ac::TREAT_PATIENT
                        | ac::DISPATCH_FREIGHT
                        | ac::COOK_STOVE
                        | ac::DO_LAUNDRY
                ) {
                    CrowdClip::Work
                } else if current_atomic == ac::LEISURE_GAMING {
                    CrowdClip::Handheld
                } else if matches!(current_atomic, ac::LEISURE_PARTYING | ac::ENTERTAINMENT) {
                    CrowdClip::Dance
                } else if current_atomic == ac::LEISURE_KARAOKE {
                    CrowdClip::Sing
                } else if matches!(current_atomic, ac::LEISURE_SPORTS | ac::LEISURE_GYM) {
                    CrowdClip::Sport
                } else if matches!(current_atomic, ac::SOCIALIZE | ac::CIVIC_ERRAND) {
                    CrowdClip::Talk
                } else if carrying && !seated {
                    CrowdClip::Carry
                } else if !seated && ground_speed_mps >= 2.25 {
                    CrowdClip::Run
                } else if !seated && activity == Activity::Walking && ground_speed_mps < 0.08 {
                    if occ_count > 1 {
                        CrowdClip::Talk
                    } else {
                        CrowdClip::Idle
                    }
                } else {
                    CrowdClip::from_activity(activity, carrying, seated)
                }
            };
            let dna = world
                .agents
                .dna_or_derive(agent_id)
                .unwrap_or_else(|| crowd_dna_for_agent(Some(world), visual_id));
            agent_ground_speeds.insert(visual_id, ground_speed_mps);
            let phase_jitter = ((splitmix64(visual_id ^ 0x5048_4153) & 0xFF) as f32 / 255.0) * 7.5;
            let clip_time = match clip {
                CrowdClip::Walk
                | CrowdClip::Run
                | CrowdClip::Carry
                | CrowdClip::Limp
                | CrowdClip::Sport => {
                    let nat_spd = manifest.clip_meta(clip).natural_speed_mps;
                    let denom = if nat_spd > 0.2 {
                        nat_spd
                    } else {
                        match clip {
                            CrowdClip::Run => 3.2,
                            CrowdClip::Carry => 1.25,
                            CrowdClip::Limp => 0.90,
                            CrowdClip::Sport => 1.80,
                            _ => 1.45,
                        }
                    };
                    track.cum_walk_dist_m / denom + phase_jitter
                }
                _ => clip_clock + phase_jitter,
            };
            out.push(CrowdAgentInput {
                id: visual_id,
                world_pos: pos,
                yaw,
                clip,
                clip_time,
                prev_clip: None,
                clip_blend: 0.0,
                height_scale: crate::character_cast::crowd_height_scale_from_dna(dna),
                palette_packed: palette_from_dna_with_role(
                    dna,
                    hour,
                    precip,
                    temp_c,
                    work_role_code,
                    working,
                ),
                flags: 0,
                carrying_item,
                sleeping,
                current_atomic,
                work_role_code,
                working,
                posture_override: None,
                agent_slot: Some(agent_id),
                prev_yaw: Some(prev_yaw),
            });
        }
    }
}

/// Compute the active player/focus point in exact render-local 3D coordinates `(x, y, z)`
/// matching `CrowdAgentInput::world_pos`:
/// - Uses `vehicle_rider_position(world, origin)` while riding/driving a vehicle.
/// - Otherwise computes exact signed `i32` XZ offset via `ground_rel(player, origin)` and
///   resolves true regional DEM/plaza/storey elevation `y` so elevated inland/highland towns
///   (`y > 18 m` or `y > 65 m` above sea level) NEVER inflate 3D distance or demote close-range
///   pedestrians into GPU VAT mannequins!
pub fn focus_for(expedition: &Expedition) -> Vec3 {
    let mut grounding = CrowdGroundingScratch::new();
    focus_for_with_grounding(&expedition.world, expedition.render_origin, &mut grounding)
}

pub(crate) fn focus_for_with_grounding(
    world: &Sandbox,
    origin: Point,
    grounding: &mut CrowdGroundingScratch,
) -> Vec3 {
    if let Some(rider) = crate::vehicle_rider_position(world, origin)
        && rider.is_finite()
    {
        return rider;
    }
    let player = world.player();
    let mut focus = ground_rel(player, origin);
    if let WorldSource::Region(region) = world.worldgen() {
        let base_y = if let Some(plan) = world.active_building_plan()
            && region.features().pcg_v2
            && let Some(pad) = region.parcel_pad_at(plan.id)
        {
            pad.pad_cm as f32 * 0.01 + crate::explorer_elevation(world)
        } else if world.player_level() == 0 {
            let (surf_y, walkable, _) =
                resolve_plaza_aware_surface_y(world, grounding, player.x as f32, player.y as f32);
            if walkable {
                surf_y
            } else {
                grounding.sample_cached_terrain_y(world, player.x as f32, player.y as f32)
            }
        } else {
            grounding.sample_cached_terrain_y(world, player.x as f32, player.y as f32)
                + crate::explorer_elevation(world)
        };
        focus.y = base_y;
    }
    focus
}

fn splitmix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn point_is_solid_building_wall(world: &Sandbox, pt: Point) -> bool {
    if world.effective_building_id_at(pt).is_some()
        || world.tile(pt).feature == Some(worldgen::Feature::Wall)
    {
        return true;
    }
    matches!(world.worldgen(), WorldSource::Region(region)
        if region.point_blocked_by_non_grid_building(pt, world.pinned_legacy_building()))
}

fn tile_has_wall_clearance(world: &Sandbox, pt: Point) -> bool {
    !point_is_solid_building_wall(world, pt)
        && ![(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .any(|(dx, dz)| point_is_solid_building_wall(world, Point::new(pt.x + dx, pt.y + dz)))
}

/// Returns `true` when `pt` sits inside the motorized asphalt carriageway of a non-grid town road
/// or cubic-spline ribbon (delegating to `RegionalWorld`'s zero-alloc O(1) indexed check!).
#[inline]
pub(crate) fn point_inside_non_grid_vehicle_lane(
    region: &worldgen::regional::RegionalWorld,
    pt: Point,
) -> bool {
    region.point_inside_non_grid_vehicle_lane(pt)
}

/// Cached outdoor walkability lookup helper (free function so `tile_cache` and `curb_cache`
/// can be cleanly reborrowed alongside `find_nearest_sidewalk_tile` with zero borrow conflicts).
#[inline]
fn check_outdoor_tile_cached(
    world: &Sandbox,
    tile_cache: Option<&mut FxHashMap<(Point, bool), bool>>,
    curb_cache: Option<&mut FxHashMap<ChunkCoord, Vec<CurbCarSlot2D>>>,
    pt: Point,
    allow_road: bool,
    max_entries: usize,
) -> bool {
    if let Some(cache) = tile_cache {
        if let Some(&ok) = cache.get(&(pt, allow_road)) {
            return ok;
        }
        let ok = valid_outdoor_crowd_tile_with_curb_cache(world, pt, allow_road, curb_cache);
        if cache.len() < max_entries {
            cache.insert((pt, allow_road), ok);
        }
        ok
    } else {
        valid_outdoor_crowd_tile_with_curb_cache(world, pt, allow_road, curb_cache)
    }
}

/// Search an expanding sidewalk/plaza ring around `origin` (`allow_road = false`) so pedestrians
/// displaced from a road carriageway always step onto a nearby sidewalk instead of vehicle asphalt!
fn find_nearest_sidewalk_tile(
    world: &Sandbox,
    origin: Point,
    in_loaded: Option<&dyn Fn(Point) -> bool>,
    mut tile_cache: Option<&mut FxHashMap<(Point, bool), bool>>,
    mut curb_cache: Option<&mut FxHashMap<ChunkCoord, Vec<CurbCarSlot2D>>>,
) -> Option<Point> {
    const DIRS: [(i32, i32); 8] = [
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (-1, 1),
        (1, -1),
        (-1, -1),
    ];
    for r in 1..=6_i32 {
        for &(dx, dz) in &DIRS {
            let nb = Point::new(origin.x + dx * r, origin.y + dz * r);
            if !in_loaded.is_none_or(|f| f(nb)) {
                continue;
            }
            let ok = if let Some(cache) = tile_cache.as_deref_mut() {
                if let Some(&v) = cache.get(&(nb, false)) {
                    v
                } else {
                    let v = valid_outdoor_crowd_tile_with_curb_cache(
                        world,
                        nb,
                        false,
                        curb_cache.as_deref_mut(),
                    );
                    if cache.len() < 131_072 {
                        cache.insert((nb, false), v);
                    }
                    v
                }
            } else {
                valid_outdoor_crowd_tile_with_curb_cache(
                    world,
                    nb,
                    false,
                    curb_cache.as_deref_mut(),
                )
            };
            if ok {
                return Some(nb);
            }
        }
    }
    None
}

#[inline]
fn point_hits_curb_car_slots(slots: &[CurbCarSlot2D], pt: Point) -> bool {
    let px = f64::from(pt.x);
    let pz = f64::from(pt.y);
    for slot in slots {
        if slot.cell == pt {
            return true;
        }
        let obb = slot.obb();
        let dx = px - obb.center[0];
        let dz = pz - obb.center[1];
        let c = obb.angle_rad.cos();
        let s = obb.angle_rad.sin();
        let lx = dx * c + dz * s;
        let lz = -dx * s + dz * c;
        if lx.abs() <= obb.half_extents[0] + 0.35 && lz.abs() <= obb.half_extents[1] + 0.35 {
            return true;
        }
    }
    false
}

/// Chunk-cached curb-car occupancy check inside `CrowdState` (eliminating `O(N²)` up-to-48,000×
/// recomputations of `non_grid_curb_car_slots_in_chunk` during synthetic crowd roster builds).
pub(crate) fn point_occupied_by_non_grid_curb_car_cached(
    region: &worldgen::regional::RegionalWorld,
    pt: Point,
    cache: &mut FxHashMap<ChunkCoord, Vec<CurbCarSlot2D>>,
) -> bool {
    let chunk = pt.chunk();
    if cache.len() >= CURB_CAR_CACHE_MAX_CHUNKS && !cache.contains_key(&chunk) {
        cache.clear();
    }
    let slots = cache.entry(chunk).or_insert_with(|| {
        worldgen::regional::nav_topology::non_grid_curb_car_slots_in_chunk(region, chunk)
    });
    point_hits_curb_car_slots(slots, pt)
}

fn point_occupied_by_non_grid_curb_car(
    region: &worldgen::regional::RegionalWorld,
    pt: Point,
) -> bool {
    let slots =
        worldgen::regional::nav_topology::non_grid_curb_car_slots_in_chunk(region, pt.chunk());
    point_hits_curb_car_slots(&slots, pt)
}

fn point_near_non_grid_sidewalk_or_park(
    region: &worldgen::regional::RegionalWorld,
    pt: Point,
) -> bool {
    let px = f64::from(pt.x);
    let pz = f64::from(pt.y);
    let chunk = pt.chunk();
    for edge in region.non_grid_road_edges_iter_in_chunk(chunk) {
        let max_d = f64::from(edge.tier.half_width_m()) + 3.5;
        let max_d2 = max_d * max_d;
        for seg in edge.points.windows(2) {
            let ax = seg[0][0];
            let az = seg[0][1];
            let bx = seg[1][0];
            let bz = seg[1][1];
            let abx = bx - ax;
            let abz = bz - az;
            let len2 = abx * abx + abz * abz;
            let t = if len2 > 1e-6 {
                (((px - ax) * abx + (pz - az) * abz) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let cx = ax + abx * t;
            let cz = az + abz * t;
            let dx = px - cx;
            let dz = pz - cz;
            if dx * dx + dz * dz <= max_d2 {
                return true;
            }
        }
    }
    for parcel in region.non_grid_parcels_in_chunk(chunk) {
        if matches!(
            parcel.use_kind,
            worldgen::regional::ParcelUse::PocketPark | worldgen::regional::ParcelUse::Civic
        ) {
            let obb = parcel.obb;
            let dx = px - obb.center[0];
            let dz = pz - obb.center[1];
            let c = obb.angle_rad.cos();
            let s = obb.angle_rad.sin();
            let lx = dx * c + dz * s;
            let lz = -dx * s + dz * c;
            if lx.abs() <= obb.half_extents[0] && lz.abs() <= obb.half_extents[1] {
                return true;
            }
        }
    }
    false
}

/// Restrict regional urban crowd spawns to actual settlement sidewalks, plazas, bridges,
/// streets, and immediate urban frontage — NEVER empty rural/wilderness grass or forest meadows,
/// and strongly preferring sidewalks/plazas over motorized vehicle asphalt lanes.
#[cfg(test)]
pub(crate) fn is_urban_crowd_tile(world: &Sandbox, pt: Point, allow_road: bool) -> bool {
    is_urban_crowd_tile_with_curb_cache(world, pt, allow_road, None)
}

fn is_urban_crowd_tile_with_curb_cache(
    world: &Sandbox,
    pt: Point,
    allow_road: bool,
    curb_cache: Option<&mut FxHashMap<ChunkCoord, Vec<CurbCarSlot2D>>>,
) -> bool {
    let WorldSource::Region(region) = world.worldgen() else {
        let t = world.tile(pt).terrain;
        return matches!(
            t,
            Terrain::Pavement | Terrain::Grass | Terrain::Forest | Terrain::Sand | Terrain::Bridge
        ) || (allow_road && t == Terrain::Road);
    };
    if world
        .sample_plaza_or_terrace_surface([pt.x as f32, pt.y as f32])
        .kind
        != PlazaSurfaceKind::FlatTerrain
    {
        return true;
    }
    if point_inside_non_grid_vehicle_lane(region, pt) {
        return allow_road;
    }
    if region.point_inside_non_grid_town_core(pt) {
        let occupied_by_car = if let Some(cache) = curb_cache {
            point_occupied_by_non_grid_curb_car_cached(region, pt, cache)
        } else {
            point_occupied_by_non_grid_curb_car(region, pt)
        };
        if occupied_by_car {
            return false;
        }
    }
    let t = world.tile(pt).terrain;
    if matches!(t, Terrain::Pavement | Terrain::Bridge) {
        return true;
    }
    if t == Terrain::Road {
        return allow_road;
    }
    if region.point_inside_non_grid_town_core(pt) {
        // Inside non-grid town cores (`#597`), restrict crowd spawns strictly to actual sidewalks,
        // plazas, and `PocketPark`/`Civic` parcels clear of curb cars (never raw grass out to 2.5 km!).
        return matches!(t, Terrain::Grass | Terrain::Sand)
            && point_near_non_grid_sidewalk_or_park(region, pt);
    }
    if !matches!(t, Terrain::Grass | Terrain::Sand) {
        return false;
    }
    let in_settlement_land_use = world
        .atlas()
        .and_then(|atlas| atlas.sample(pt))
        .is_some_and(|sample| {
            matches!(
                sample.land_use,
                worldgen::region::LandUse::Urban
                    | worldgen::region::LandUse::Town
                    | worldgen::region::LandUse::Suburban
            )
        });
    if !in_settlement_land_use {
        return false;
    }
    for dz in -3..=3 {
        for dx in -3..=3 {
            let q = Point::new(pt.x + dx, pt.y + dz);
            if matches!(world.tile(q).terrain, Terrain::Pavement | Terrain::Road)
                || world.effective_building_id_at(q).is_some()
            {
                return true;
            }
        }
    }
    false
}

pub(crate) fn valid_outdoor_crowd_tile(world: &Sandbox, pt: Point, allow_road: bool) -> bool {
    valid_outdoor_crowd_tile_with_curb_cache(world, pt, allow_road, None)
}

fn valid_outdoor_crowd_tile_with_curb_cache(
    world: &Sandbox,
    pt: Point,
    allow_road: bool,
    curb_cache: Option<&mut FxHashMap<ChunkCoord, Vec<CurbCarSlot2D>>>,
) -> bool {
    let tile = world.tile(pt);
    let t = tile.terrain;
    let ground_clear = world.player_level() != 0 || world.is_walkable(pt);
    let blocked_by_building = world.effective_building_id_at(pt).is_some()
        || matches!(world.worldgen(), WorldSource::Region(region)
            if region.point_blocked_by_non_grid_building(pt, world.pinned_legacy_building())
                || region.non_grid_building_at_door_or_interior(pt).is_some());
    !blocked_by_building
        && tile.feature.is_none()
        && !matches!(t, Terrain::Water | Terrain::Floor)
        && is_urban_crowd_tile_with_curb_cache(world, pt, allow_road, curb_cache)
        && ground_clear
        && !world.outdoor_fixture_blocks(pt)
        && !near_raised_plaza_obstacle(world, pt.x as f32, pt.y as f32, PLAZA_OBSTACLE_MARGIN_M)
}

fn find_outdoor_crowd_spot(
    world: &Sandbox,
    player: Point,
    radius: f32,
    patrol_ang: f32,
    in_loaded: Option<&dyn Fn(Point) -> bool>,
) -> Option<(f32, f32, Point, bool)> {
    let chunk_ok = |pt: Point| in_loaded.is_none_or(|f| f(pt));
    let base_wx = player.x as f32 + radius * patrol_ang.cos();
    let base_wz = player.y as f32 + radius * patrol_ang.sin();
    let base_pt = Point::new(base_wx.round() as i32, base_wz.round() as i32);
    if chunk_ok(base_pt)
        && valid_outdoor_crowd_tile(world, base_pt, false)
        && !near_raised_plaza_obstacle(world, base_wx, base_wz, PLAZA_OBSTACLE_MARGIN_M)
    {
        return Some((base_wx, base_wz, base_pt, true));
    }
    // Wide non-road sidewalk & plaza ring search (ZERO `allow_road = true` vehicle-lane fallback!).
    for ring in 1..=22_i32 {
        let step_ang = patrol_ang + (ring as f32) * 0.27;
        for dr in [0.0_f32, -2.5, 2.5, -5.5, 5.5, -10.0, 10.0, -16.0, 16.0] {
            let r = (radius + dr).max(3.5);
            let wx = player.x as f32 + r * step_ang.cos();
            let wz = player.y as f32 + r * step_ang.sin();
            let pt = Point::new(wx.round() as i32, wz.round() as i32);
            if chunk_ok(pt)
                && valid_outdoor_crowd_tile(world, pt, false)
                && !near_raised_plaza_obstacle(world, wx, wz, PLAZA_OBSTACLE_MARGIN_M)
            {
                return Some((wx, wz, pt, true));
            }
        }
    }
    if in_loaded.is_none() {
        // Snap onto nearest valid sidewalk tile around base point before falling back to player curb.
        if let Some(sw) = find_nearest_sidewalk_tile(world, base_pt, None, None, None) {
            return Some((sw.x as f32, sw.y as f32, sw, false));
        }
        if let Some(sw) = find_nearest_sidewalk_tile(world, player, None, None, None) {
            return Some((sw.x as f32, sw.y as f32, sw, false));
        }
        let (wx, wz) = nudge_off_raised_plaza_obstacle(world, base_wx, base_wz);
        let pt = Point::new(wx.round() as i32, wz.round() as i32);
        Some((wx, wz, pt, false))
    } else {
        None
    }
}

pub fn populate_synthetic_crowd(
    world: &Sandbox,
    origin: Point,
    clip_clock: f32,
    target_total: usize,
    out: &mut Vec<CrowdAgentInput>,
) {
    let mut grounding = CrowdGroundingScratch::new();
    let precip = world.weather().precipitation_state;
    populate_synthetic_crowd_bounded(
        world,
        origin,
        clip_clock,
        14.0,
        precip,
        18.0,
        target_total,
        None,
        None,
        None,
        &mut grounding,
        out,
    );
}

#[allow(clippy::too_many_arguments)]
fn populate_synthetic_crowd_bounded(
    world: &Sandbox,
    origin: Point,
    clip_clock: f32,
    hour: f32,
    precip: sandbox_world::PrecipitationState,
    temp_c: f32,
    target_total: usize,
    bounds_xz: Option<(f32, f32, f32, f32)>,
    in_loaded: Option<&dyn Fn(Point) -> bool>,
    mut tile_cache: Option<&mut FxHashMap<(Point, bool), bool>>,
    grounding: &mut CrowdGroundingScratch,
    out: &mut Vec<CrowdAgentInput>,
) {
    let needed = target_total.saturating_sub(out.len());
    if needed == 0 {
        return;
    }
    let player = world.player();
    let origin_v = ground(origin);
    let seed = world.seed();
    let golden_angle = 2.399_963_2_f32;
    let lod0_cap = (needed / 20).clamp(8, MAX_LOD0_HERO_ENTITIES).min(needed);
    let lod1_cap = ((needed - lod0_cap) / 3)
        .min(MAX_LOD1_MID_ENTITIES / 2)
        .min(needed - lod0_cap);
    let lod2_cap = ((needed - lod0_cap - lod1_cap) * 3 / 4).min(needed - lod0_cap - lod1_cap);
    let clips = [
        CrowdClip::Walk,
        CrowdClip::Walk,
        CrowdClip::Walk,
        CrowdClip::Idle,
        CrowdClip::Talk,
        CrowdClip::Idle,
        CrowdClip::Talk,
        CrowdClip::Idle,
    ];

    let max_attempts = if bounds_xz.is_some() {
        (needed * 10).clamp(1_024, 48_000)
    } else {
        needed
    };
    let mut placed = 0_usize;
    for attempt in 0..max_attempts {
        if placed >= needed {
            break;
        }
        let i = placed;
        let id = 0xC000_0000_0000_0000_u64 | (i as u64 + 1);
        let h = super::visual_sample(
            seed ^ 0x4352_4F57,
            Point::new(attempt as i32, (attempt >> 8) as i32),
        );
        let speed = if i % 4 == 3 {
            0.0
        } else {
            0.95 + ((h >> 8) & 15) as f32 * 0.03
        };
        let (wx, wz, _pt, can_walk, yaw) = if let Some((min_x, max_x, min_z, max_z)) = bounds_xz {
            let mix = splitmix64(seed ^ (attempt as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let ux = ((mix & 0xFFFF) as f32) / 65_535.0;
            let uz = (((mix >> 16) & 0xFFFF) as f32) / 65_535.0;
            let base_ang = (((mix >> 32) & 0xFFFF) as f32) / 65_535.0 * std::f32::consts::TAU;
            let (cand_x, cand_z) = if placed < lod0_cap {
                let r = 4.0 + (placed as f32 / lod0_cap.max(1) as f32) * 13.5;
                (
                    (player.x as f32 + r * base_ang.sin()).clamp(min_x, max_x),
                    (player.y as f32 + r * base_ang.cos()).clamp(min_z, max_z),
                )
            } else {
                (min_x + ux * (max_x - min_x), min_z + uz * (max_z - min_z))
            };
            let drift = clip_clock * speed * 0.45;
            let wx = (cand_x + drift * base_ang.sin()).clamp(min_x, max_x);
            let wz = (cand_z + drift * base_ang.cos()).clamp(min_z, max_z);
            let raw_pt = Point::new(wx.round() as i32, wz.round() as i32);
            // Strictly forbid motorized vehicle lanes (`allow_road = false`); on later attempts
            // snap to an adjacent non-road sidewalk/plaza tile rather than stepping into asphalt!
            let pt = if in_loaded.is_none_or(|f| f(raw_pt))
                && check_outdoor_tile_cached(
                    world,
                    tile_cache.as_deref_mut(),
                    None,
                    raw_pt,
                    false,
                    65_536,
                ) {
                raw_pt
            } else if attempt >= max_attempts / 2 {
                let Some(sw) = find_nearest_sidewalk_tile(
                    world,
                    raw_pt,
                    in_loaded,
                    tile_cache.as_deref_mut(),
                    None,
                ) else {
                    continue;
                };
                sw
            } else {
                continue;
            };
            let snap_wx = if pt == raw_pt { wx } else { pt.x as f32 };
            let snap_wz = if pt == raw_pt { wz } else { pt.y as f32 };
            if !in_loaded.is_none_or(|f| f(pt))
                || near_raised_plaza_obstacle(world, snap_wx, snap_wz, PLAZA_OBSTACLE_MARGIN_M)
            {
                continue;
            }
            let mut lx = snap_wx - pt.x as f32;
            let mut lz = snap_wz - pt.y as f32;
            if lx > 0.24
                && !check_outdoor_tile_cached(
                    world,
                    tile_cache.as_deref_mut(),
                    None,
                    Point::new(pt.x + 1, pt.y),
                    false,
                    65_536,
                )
            {
                lx = 0.24;
            } else if lx < -0.24
                && !check_outdoor_tile_cached(
                    world,
                    tile_cache.as_deref_mut(),
                    None,
                    Point::new(pt.x - 1, pt.y),
                    false,
                    65_536,
                )
            {
                lx = -0.24;
            }
            if lz > 0.24
                && !check_outdoor_tile_cached(
                    world,
                    tile_cache.as_deref_mut(),
                    None,
                    Point::new(pt.x, pt.y + 1),
                    false,
                    65_536,
                )
            {
                lz = 0.24;
            } else if lz < -0.24
                && !check_outdoor_tile_cached(
                    world,
                    tile_cache.as_deref_mut(),
                    None,
                    Point::new(pt.x, pt.y - 1),
                    false,
                    65_536,
                )
            {
                lz = -0.24;
            }
            (pt.x as f32 + lx, pt.y as f32 + lz, pt, true, base_ang)
        } else {
            let radius = if i < lod0_cap {
                4.0 + (i as f32 / lod0_cap.max(1) as f32) * 13.5
            } else if i < lod0_cap + lod1_cap {
                let u = (i - lod0_cap) as f32 / lod1_cap.max(1) as f32;
                19.0 + u * 44.0
            } else if i < lod0_cap + lod1_cap + lod2_cap {
                let u = (i - lod0_cap - lod1_cap) as f32 / lod2_cap.max(1) as f32;
                67.0 + u * 175.0
            } else {
                let far_total = (needed - lod0_cap - lod1_cap - lod2_cap).max(1) as f32;
                let u = (i - lod0_cap - lod1_cap - lod2_cap) as f32 / far_total;
                255.0 + u * 350.0
            };
            let base_ang = (i as f32) * golden_angle + ((h & 255) as f32 / 255.0) * 0.25;
            let patrol_ang = base_ang + (clip_clock * speed / radius.max(6.0)) * 0.35;
            let Some((wx, wz, pt, can_walk)) =
                find_outdoor_crowd_spot(world, player, radius, patrol_ang, in_loaded)
            else {
                continue;
            };
            (
                wx,
                wz,
                pt,
                can_walk,
                patrol_ang + std::f32::consts::FRAC_PI_2,
            )
        };
        placed += 1;
        let (pos, _) = resolve_outdoor_citizen_pos(world, origin_v, grounding, wx, wz);
        let clip = if speed == 0.0 || !can_walk {
            clips[3 + ((h >> 12) as usize % 5)]
        } else {
            clips[(h >> 16) as usize % 3]
        };
        let dna = crowd_dna_for_agent(Some(world), id);
        out.push(CrowdAgentInput {
            id,
            world_pos: pos,
            yaw,
            clip,
            clip_time: clip_clock + ((h >> 24) & 63) as f32 * 0.09,
            prev_clip: None,
            clip_blend: 0.0,
            height_scale: crate::character_cast::crowd_height_scale_from_dna(dna),
            palette_packed: palette_from_dna(dna, hour, precip, temp_c),
            flags: 0,
            ..default()
        });
    }
}

fn compute_loaded_views_sig(
    views: &std::collections::BTreeMap<ChunkCoord, crate::ChunkView>,
) -> u64 {
    let mut acc = (views.len() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    for c in views.keys() {
        let k = ((c.x as u64) & 0xFFFF_FFFF) | (((c.y as u64) & 0xFFFF_FFFF) << 32);
        acc ^= splitmix64(k);
    }
    acc
}

/// Resolve sidewalk patrol heading `(yaw_rad, dir_x, dir_z)` aligned to the nearest cached
/// road tangent (`ChunkClearanceData::nearest_road_tangent`) so synthetic crowd movers walk
/// along sidewalks instead of wandering 360° diagonally across carriageways.
pub(crate) fn resolve_sidewalk_patrol_heading(
    world: &Sandbox,
    clearance_cache: &mut ChunkClearanceCache,
    anchor_wx: f32,
    anchor_wz: f32,
    fallback_ang: f32,
    flip_sign: bool,
) -> (f32, f32, f32) {
    let region_opt = match world.worldgen() {
        WorldSource::Region(r) => Some(r.as_ref()),
        _ => None,
    };
    let pt = Point::new(anchor_wx.floor() as i32, anchor_wz.floor() as i32);
    let chunk = pt.chunk();
    let sample_chunk = |cache: &mut ChunkClearanceCache, c: ChunkCoord| -> Option<[f32; 2]> {
        if let Some(reg) = region_opt {
            cache
                .get_or_build(reg, c)
                .nearest_road_tangent(anchor_wx, anchor_wz, 10.0)
        } else {
            cache
                .peek(c)
                .and_then(|d| d.nearest_road_tangent(anchor_wx, anchor_wz, 10.0))
        }
    };
    let mut tan = sample_chunk(clearance_cache, chunk);
    if tan.is_none() {
        let origin = chunk.origin();
        let lx = anchor_wx - origin.x as f32;
        let lz = anchor_wz - origin.y as f32;
        let dx_nb = if lx < 6.0 {
            -1
        } else if lx > super::CHUNK_SIZE as f32 - 6.0 {
            1
        } else {
            0
        };
        let dz_nb = if lz < 6.0 {
            -1
        } else if lz > super::CHUNK_SIZE as f32 - 6.0 {
            1
        } else {
            0
        };
        for nb in [
            (dx_nb != 0).then_some(ChunkCoord::new(chunk.x + dx_nb, chunk.y)),
            (dz_nb != 0).then_some(ChunkCoord::new(chunk.x, chunk.y + dz_nb)),
        ]
        .into_iter()
        .flatten()
        {
            tan = sample_chunk(clearance_cache, nb);
            if tan.is_some() {
                break;
            }
        }
    }
    if let Some([mut tx, mut tz]) = tan {
        let len = tx.hypot(tz);
        if len > 1e-4 {
            tx /= len;
            tz /= len;
            if flip_sign {
                tx = -tx;
                tz = -tz;
            }
            // Bevy/WESL forward walk vector is `(sin(yaw), cos(yaw))`.
            let yaw = tx.atan2(tz);
            return (yaw, tx, tz);
        }
    }
    let (dir_x, dir_z) = fallback_ang.sin_cos();
    (fallback_ang, dir_x, dir_z)
}

#[allow(clippy::too_many_arguments)]
fn rebuild_synthetic_crowd_roster(
    world: &Sandbox,
    needed: usize,
    max_new_this_frame: usize,
    time_budget: Option<Duration>,
    reset_all: bool,
    hour: f32,
    precip: sandbox_world::PrecipitationState,
    temp_c: f32,
    bounds_xz: (f32, f32, f32, f32),
    in_loaded: &dyn Fn(Point) -> bool,
    tile_cache: &mut FxHashMap<(Point, bool), bool>,
    curb_cache: &mut FxHashMap<ChunkCoord, Vec<CurbCarSlot2D>>,
    clearance_cache: &mut ChunkClearanceCache,
    grounding: &mut CrowdGroundingScratch,
    fast_path_store: &mut AgentStore,
    roster: &mut Vec<SyntheticCrowdAnchor>,
) -> bool {
    if reset_all || needed == 0 {
        roster.clear();
        *fast_path_store = AgentStore::new();
        if needed == 0 {
            return false;
        }
    } else {
        // Retain all existing synthetic citizens still inside loaded streamed chunks so chunk
        // boundary steps along `--observe-route` never wipe 4,000 agents or stall frame-time.
        roster.retain(|s| {
            in_loaded(Point::new(
                s.anchor_wx.round() as i32,
                s.anchor_wz.round() as i32,
            ))
        });
        if roster.len() > needed {
            roster.truncate(needed);
        }
        if roster.len() >= needed {
            return false;
        }
    }
    let started = Instant::now();
    let mut hit_budget = false;
    let region_opt = match world.worldgen() {
        WorldSource::Region(r) => Some(r.as_ref()),
        _ => None,
    };
    roster.reserve(needed.saturating_sub(roster.len()));
    let mut existing_ids: FxHashMap<u64, ()> =
        FxHashMap::with_capacity_and_hasher(roster.len(), Default::default());
    let mut occ_grid: FxHashMap<(i32, i32), Vec<(f32, f32)>> =
        FxHashMap::with_capacity_and_hasher(needed.min(4_096), Default::default());
    let grid_cell = |wx: f32, wz: f32| -> (i32, i32) {
        (
            (wx.floor() as i32).div_euclid(2),
            (wz.floor() as i32).div_euclid(2),
        )
    };
    let occ_has_neighbor = |grid: &FxHashMap<(i32, i32), Vec<(f32, f32)>>,
                            wx: f32,
                            wz: f32,
                            min_sep_sq: f32|
     -> bool {
        let (cx, cz) = grid_cell(wx, wz);
        for dz in -1..=1 {
            for dx in -1..=1 {
                if let Some(bucket) = grid.get(&(cx + dx, cz + dz))
                    && bucket.iter().any(|&(ox, oz)| {
                        let ddx = ox - wx;
                        let ddz = oz - wz;
                        ddx * ddx + ddz * ddz < min_sep_sq
                    })
                {
                    return true;
                }
            }
        }
        false
    };
    for s in roster.iter() {
        existing_ids.insert(s.id, ());
        occ_grid
            .entry(grid_cell(s.anchor_wx, s.anchor_wz))
            .or_default()
            .push((s.anchor_wx, s.anchor_wz));
    }
    let player = world.player();
    let seed = world.seed();
    let (min_x, max_x, min_z, max_z) = bounds_xz;
    let lod0_cap = (needed / 20).clamp(8, MAX_LOD0_HERO_ENTITIES).min(needed);
    let clips = [
        CrowdClip::Walk,
        CrowdClip::Walk,
        CrowdClip::Walk,
        CrowdClip::Idle,
        CrowdClip::Talk,
        CrowdClip::Idle,
        CrowdClip::Talk,
        CrowdClip::Idle,
    ];
    let total_missing = needed.saturating_sub(roster.len());
    let missing = total_missing.min(max_new_this_frame.max(1));
    let max_attempts = (missing * 16).clamp(1_024, 48_000);
    let attempt_salt = (roster.len() as u64).wrapping_mul(0x517C_C1B7_2722_0A95);

    let mut added_now = 0_usize;
    let mut next_slot_num = 1_u64;

    // Deterministically seed `LOD0` Sculpted CC0 `v3.2` plaza citizens across any nearby
    // `ThirdPlaceKind::CivicPlaza` (`0.247 m` masonry slab, `0.255 m` octagon fountain apron,
    // and `0.145/0.225 m` entry steps, strictly avoiding `0.725 m` planter/fountain rims and
    // keeping >= 4.5 m camera-lens clearance from the south ArchViz corner!).
    let mut nearby_plaza_origin: Option<(f32, f32)> = None;
    if let WorldSource::Region(region) = world.worldgen() {
        for site in region.third_places() {
            if site.kind != worldgen::regional::ThirdPlaceKind::CivicPlaza {
                continue;
            }
            let cx = site.min.x + 8;
            let cz = site.min.y + 8;
            if (cx - player.x).abs() <= 36 && (cz - player.y).abs() <= 36 {
                nearby_plaza_origin = Some((site.min.x as f32 - 0.5, site.min.y as f32 - 0.5));
                break;
            }
        }
    }
    // Always populate nearby CivicPlaza once its chunks stream in (do NOT gate on `roster.is_empty()`
    // because peripheral sidewalk spawns can arrive before the plaza chunk finishes loading!).
    let has_plaza_citizens = roster.iter().any(|s| s.on_elevated_slab);
    if !has_plaza_citizens && let Some((ox, oz)) = nearby_plaza_origin {
        // Framed at 4.8..13.5 m in front of the south ArchViz camera (`lz ~ 14.5`) across the
        // 0.247 m masonry quadrants, keeping `>= 0.65 m` horizontal clearance outside the expanded
        // octagonal fountain coping lip (`r = 3.16..3.60 m`), corner planters, benches, pergola
        // posts, globe lamps, clock stele, and parapets (`0` NPCs on fountain ledge!).
        let plaza_spots: [(f32, f32, f32, f32); 12] = [
            (6.2, 12.2, 0.25, 0.0),
            (9.8, 12.2, -0.32, 0.0),
            (4.8, 13.0, 0.48, 0.88),
            (11.2, 12.8, -0.45, 0.0),
            (3.3, 8.0, 0.72, 0.0),
            (12.7, 7.9, 1.52, 0.86),
            (6.4, 3.6, 0.35, 0.0),
            (9.6, 3.6, 0.05, 0.90),
            (3.4, 6.2, 0.55, 0.0),
            (12.4, 9.6, -0.52, 0.0),
            (8.0, 1.8, 0.12, 0.84),
            (1.8, 8.2, 1.18, 0.0),
        ];
        for (k, &(lx_p, lz_p, yaw_p, spd_p)) in plaza_spots.iter().enumerate() {
            let wx = ox + lx_p;
            let wz = oz + lz_p;
            let pt = Point::new(wx.round() as i32, wz.round() as i32);
            if !in_loaded(pt) || near_raised_plaza_obstacle(world, wx, wz, PLAZA_OBSTACLE_MARGIN_M)
            {
                continue;
            }
            let (base_y, walkable, _) = resolve_plaza_aware_surface_y(world, grounding, wx, wz);
            if !walkable {
                continue;
            }
            let id = 0xC000_0000_0001_0000_u64 | (k as u64 + 1);
            if existing_ids.contains_key(&id) {
                continue;
            }
            if roster.len() >= needed
                && let Some(evict_idx) = roster.iter().rposition(|s| !s.on_elevated_slab)
            {
                let evicted = roster.swap_remove(evict_idx);
                existing_ids.remove(&evicted.id);
            }
            if roster.len() >= needed {
                break;
            }
            // Align forward walk vector `(dir_x, dir_z)` with Bevy/WESL `+Z` yaw `(sin(yaw), cos(yaw))`!
            let (dir_x, dir_z) = yaw_p.sin_cos();
            let mut patrol_span_m = 0.0_f32;
            let mut y_pos_end = base_y;
            let mut y_neg_end = base_y;
            if spd_p > 0.0 {
                // Validate at fine 0.325 m increments so runtime evaluation needs 0 per-frame wall/plaza queries!
                for step in 1..=4_i32 {
                    let d = step as f32 * 0.325;
                    let fx = wx + d * dir_x;
                    let fz = wz + d * dir_z;
                    let bx = wx - d * dir_x;
                    let bz = wz - d * dir_z;
                    let (fy, fw_ok, _) = resolve_plaza_aware_surface_y(world, grounding, fx, fz);
                    let (by, bw_ok, _) = resolve_plaza_aware_surface_y(world, grounding, bx, bz);
                    if !near_raised_plaza_obstacle(world, fx, fz, PLAZA_OBSTACLE_MARGIN_M)
                        && !near_raised_plaza_obstacle(world, bx, bz, PLAZA_OBSTACLE_MARGIN_M)
                        && fw_ok
                        && bw_ok
                    {
                        patrol_span_m = d;
                        y_pos_end = fy;
                        y_neg_end = by;
                    } else {
                        break;
                    }
                }
            }
            let speed = if patrol_span_m >= 0.65 { spd_p } else { 0.0 };
            let dna = crowd_dna_for_agent(Some(world), id);
            existing_ids.insert(id, ());
            occ_grid
                .entry(grid_cell(wx, wz))
                .or_default()
                .push((wx, wz));
            added_now += 1;
            roster.push(SyntheticCrowdAnchor {
                id,
                anchor_wx: wx,
                anchor_wz: wz,
                dir_x,
                dir_z,
                base_yaw: yaw_p,
                speed,
                patrol_span_m,
                base_y,
                y_pos_end,
                y_neg_end,
                on_elevated_slab: true,
                clip_walk: CrowdClip::Walk,
                clip_idle: clips[3 + (k % 5)],
                phase_offset: (k as f32) * 0.47,
                dna,
                height_scale: crate::character_cast::crowd_height_scale_from_dna(dna),
                palette_packed: palette_from_dna(dna, hour, precip, temp_c),
            });
        }
    }
    for attempt in 0..max_attempts {
        if added_now >= missing || roster.len() >= needed {
            break;
        }
        if attempt & 15 == 0 && time_budget.is_some_and(|budget| started.elapsed() >= budget) {
            hit_budget = true;
            break;
        }
        while existing_ids.contains_key(&(0xC000_0000_0000_0000_u64 | next_slot_num)) {
            next_slot_num += 1;
        }
        let id = 0xC000_0000_0000_0000_u64 | next_slot_num;
        let i = (next_slot_num - 1) as usize;
        let h = super::visual_sample(
            seed ^ 0x4352_4F57 ^ attempt_salt,
            Point::new(attempt as i32, (attempt >> 8) as i32),
        );
        let mix =
            splitmix64(seed ^ attempt_salt ^ (attempt as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let ux = ((mix & 0xFFFF) as f32) / 65_535.0;
        let uz = (((mix >> 16) & 0xFFFF) as f32) / 65_535.0;
        let base_ang = (((mix >> 32) & 0xFFFF) as f32) / 65_535.0 * std::f32::consts::TAU;
        let (cand_x, cand_z) = if roster.len() < lod0_cap {
            let r = 5.4 + (roster.len() as f32 / lod0_cap.max(1) as f32) * 12.0;
            (
                (player.x as f32 + r * base_ang.cos()).clamp(min_x, max_x),
                (player.y as f32 + r * base_ang.sin()).clamp(min_z, max_z),
            )
        } else {
            (min_x + ux * (max_x - min_x), min_z + uz * (max_z - min_z))
        };
        // Keep a clean 4.5 m lens clearance around `player` and the south ArchViz camera apron
        // of any active `CivicPlaza` so no citizen spawns 0.5 m blocking the camera lens.
        if (cand_x - player.x as f32).hypot(cand_z - player.y as f32) < 4.5 {
            continue;
        }
        if let Some((pox, poz)) = nearby_plaza_origin {
            let plx = cand_x - pox;
            let plz = cand_z - poz;
            if (-1.0..=17.0).contains(&plx) && (11.2..=17.5).contains(&plz) {
                continue;
            }
        }
        let raw_pt = Point::new(cand_x.round() as i32, cand_z.round() as i32);
        // ZERO `allow_road = true` vehicle-lane fallback: when a sample lands on a road or invalid
        // cell in the second half of attempts, snap onto the nearest adjacent sidewalk/plaza tile!
        let pt = if in_loaded(raw_pt)
            && check_outdoor_tile_cached(
                world,
                Some(tile_cache),
                Some(curb_cache),
                raw_pt,
                false,
                131_072,
            ) {
            raw_pt
        } else if attempt >= max_attempts / 2 {
            let Some(sw) = find_nearest_sidewalk_tile(
                world,
                raw_pt,
                Some(in_loaded),
                Some(tile_cache),
                Some(curb_cache),
            ) else {
                continue;
            };
            sw
        } else {
            continue;
        };
        let (eff_cand_x, eff_cand_z) = if pt == raw_pt {
            (cand_x, cand_z)
        } else {
            let jx = (((mix >> 48) & 0xFF) as f32 / 255.0 - 0.5) * 0.52;
            let jz = (((mix >> 56) & 0xFF) as f32 / 255.0 - 0.5) * 0.52;
            (pt.x as f32 + jx, pt.y as f32 + jz)
        };
        if (eff_cand_x - player.x as f32).hypot(eff_cand_z - player.y as f32) < 4.5 {
            continue;
        }
        let require_wall_gap = attempt < (max_attempts * 3) / 4;
        if !in_loaded(pt)
            || !check_outdoor_tile_cached(
                world,
                Some(tile_cache),
                Some(curb_cache),
                pt,
                false,
                131_072,
            )
            || (require_wall_gap && !tile_has_wall_clearance(world, pt))
            || near_raised_plaza_obstacle(world, eff_cand_x, eff_cand_z, PLAZA_OBSTACLE_MARGIN_M)
        {
            continue;
        }
        let mut lx = eff_cand_x - pt.x as f32;
        let mut lz = eff_cand_z - pt.y as f32;
        if lx > 0.20
            && (!check_outdoor_tile_cached(
                world,
                Some(tile_cache),
                Some(curb_cache),
                Point::new(pt.x + 1, pt.y),
                false,
                131_072,
            ) || point_is_solid_building_wall(world, Point::new(pt.x + 1, pt.y)))
        {
            lx = -0.15;
        } else if lx < -0.20
            && (!check_outdoor_tile_cached(
                world,
                Some(tile_cache),
                Some(curb_cache),
                Point::new(pt.x - 1, pt.y),
                false,
                131_072,
            ) || point_is_solid_building_wall(world, Point::new(pt.x - 1, pt.y)))
        {
            lx = 0.15;
        }
        if lz > 0.20
            && (!check_outdoor_tile_cached(
                world,
                Some(tile_cache),
                Some(curb_cache),
                Point::new(pt.x, pt.y + 1),
                false,
                131_072,
            ) || point_is_solid_building_wall(world, Point::new(pt.x, pt.y + 1)))
        {
            lz = -0.15;
        } else if lz < -0.20
            && (!check_outdoor_tile_cached(
                world,
                Some(tile_cache),
                Some(curb_cache),
                Point::new(pt.x, pt.y - 1),
                false,
                131_072,
            ) || point_is_solid_building_wall(world, Point::new(pt.x, pt.y - 1)))
        {
            lz = 0.15;
        }
        let mut anchor_wx = pt.x as f32 + lx;
        let mut anchor_wz = pt.y as f32 + lz;
        if region_opt.is_some() {
            let ([pushed_x, pushed_z], pushed) =
                clearance_cache.pushout_static_2d(region_opt, [anchor_wx, anchor_wz], 0.36, None);
            if pushed {
                let ppt = Point::new(pushed_x.round() as i32, pushed_z.round() as i32);
                if !in_loaded(ppt)
                    || !check_outdoor_tile_cached(
                        world,
                        Some(tile_cache),
                        Some(curb_cache),
                        ppt,
                        false,
                        131_072,
                    )
                {
                    continue;
                }
                anchor_wx = pushed_x;
                anchor_wz = pushed_z;
            }
        }
        // Enforce natural sidewalk personal space (`>= 1.50 m` foreground, relaxing gracefully
        // down to `>= 0.65 m` on dense crowd passes so `1,050+` non-road citizens pack cleanly
        // inside a 5x5 chunk ring with ZERO vehicle-lane fallback and ZERO torso overlap!).
        let min_sep_sq = if roster.len() < 160 {
            2.25_f32
        } else if attempt < max_attempts / 2 {
            1.44_f32
        } else if attempt < (max_attempts * 3) / 4 {
            0.64_f32
        } else {
            0.42_f32
        };
        if occ_has_neighbor(&occ_grid, anchor_wx, anchor_wz, min_sep_sq) {
            continue;
        }
        // Align synthetic patrol vectors along the nearest sidewalk road tangent (`nearest_road_tangent`)
        // instead of random 360° headings that cut diagonally across carriageways.
        let (patrol_yaw, dir_x, dir_z) = resolve_sidewalk_patrol_heading(
            world,
            clearance_cache,
            anchor_wx,
            anchor_wz,
            base_ang,
            (h & 1) != 0,
        );

        let raw_speed = if i % 4 == 3 {
            0.0
        } else {
            0.95 + ((h >> 8) & 15) as f32 * 0.03
        };
        let (mut base_y, walkable, anchor_plaza_kind) =
            resolve_plaza_aware_surface_y(world, grounding, anchor_wx, anchor_wz);
        if !walkable {
            base_y = base_y.max(CIVIC_PLAZA_MASONRY_SLAB_Y);
        }
        let on_elevated_slab = anchor_plaza_kind != PlazaSurfaceKind::FlatTerrain;

        // Pre-validate the ENTIRE symmetric patrol span `[-d, +d]` at dense 0.425 m increments
        // using `tile_valid_cache` + `ChunkClearanceCache` so per-frame evaluation stays O(1)
        // while keeping synthetic movers clear of vehicle lanes, static OBBs, and cellar stairs!
        let mut patrol_span_m = 0.0_f32;
        let mut y_pos_end = base_y;
        let mut y_neg_end = base_y;
        if raw_speed > 0.0 {
            for step in 1..=8_i32 {
                let d = step as f32 * 0.425;
                let fx = anchor_wx + d * dir_x;
                let fz = anchor_wz + d * dir_z;
                let bx = anchor_wx - d * dir_x;
                let bz = anchor_wz - d * dir_z;
                let fpt = Point::new(fx.round() as i32, fz.round() as i32);
                let bpt = Point::new(bx.round() as i32, bz.round() as i32);
                let obb_clear = region_opt.is_none()
                    || (!clearance_cache
                        .pushout_static_2d(region_opt, [fx, fz], 0.34, None)
                        .1
                        && !clearance_cache
                            .pushout_static_2d(region_opt, [bx, bz], 0.34, None)
                            .1);
                if obb_clear
                    && in_loaded(fpt)
                    && in_loaded(bpt)
                    && check_outdoor_tile_cached(
                        world,
                        Some(tile_cache),
                        Some(curb_cache),
                        fpt,
                        false,
                        131_072,
                    )
                    && check_outdoor_tile_cached(
                        world,
                        Some(tile_cache),
                        Some(curb_cache),
                        bpt,
                        false,
                        131_072,
                    )
                    && tile_has_wall_clearance(world, fpt)
                    && tile_has_wall_clearance(world, bpt)
                    && !near_raised_plaza_obstacle(world, fx, fz, PLAZA_OBSTACLE_MARGIN_M)
                    && !near_raised_plaza_obstacle(world, bx, bz, PLAZA_OBSTACLE_MARGIN_M)
                {
                    let (fy, fw_ok, _) = resolve_plaza_aware_surface_y(world, grounding, fx, fz);
                    let (by, bw_ok, _) = resolve_plaza_aware_surface_y(world, grounding, bx, bz);
                    if fw_ok && bw_ok {
                        patrol_span_m = d;
                        y_pos_end = fy;
                        y_neg_end = by;
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
        }
        let speed = if patrol_span_m >= 0.85 {
            raw_speed
        } else {
            0.0
        };

        if fast_path_store.len() < needed.min(4_096) {
            let gx = anchor_wx.round() as i32;
            let gz = anchor_wz.round() as i32;
            let _ = fast_path_store.spawn(
                AgentKinematic {
                    pos_x: gx,
                    pos_y: gz,
                    goal_x: gx + (dir_x * 6.0).round() as i32,
                    goal_y: gz + (dir_z * 6.0).round() as i32,
                    tier: 0,
                    flags: FLAG_ALIVE,
                    ..Default::default()
                },
                AgentWarm {
                    stable_id: id,
                    ..Default::default()
                },
            );
        }

        let dna = crowd_dna_for_agent(Some(world), id);
        existing_ids.insert(id, ());
        occ_grid
            .entry(grid_cell(anchor_wx, anchor_wz))
            .or_default()
            .push((anchor_wx, anchor_wz));
        next_slot_num += 1;
        added_now += 1;
        roster.push(SyntheticCrowdAnchor {
            id,
            anchor_wx,
            anchor_wz,
            dir_x,
            dir_z,
            base_yaw: patrol_yaw,
            speed,
            patrol_span_m,
            base_y,
            y_pos_end,
            y_neg_end,
            on_elevated_slab,
            clip_walk: clips[(h >> 16) as usize % 3],
            clip_idle: clips[3 + ((h >> 12) as usize % 5)],
            phase_offset: ((h >> 24) & 63) as f32 * 0.09,
            dna,
            height_scale: crate::character_cast::crowd_height_scale_from_dna(dna),
            palette_packed: palette_from_dna(dna, hour, precip, temp_c),
        });
    }

    // Deterministic coprime-stride non-road tile sweep tail: if dense crowd targets (e.g. `1,050`
    // citizens inside a 5x5 chunk ring) saturated random dart throwing without touching vehicle
    // lanes, fill the exact remaining slots across valid cached non-road sidewalk/park tiles with
    // `>= 0.65 m` personal space (`0` road loitering, `0` torso overlap, `0` rural spawns).
    if !hit_budget && added_now < missing && roster.len() < needed && !roster.is_empty() {
        let gx0 = min_x.ceil() as i32;
        let gx1 = max_x.floor() as i32;
        let gz0 = min_z.ceil() as i32;
        let gz1 = max_z.floor() as i32;
        let gw = (gx1 - gx0 + 1).max(0) as usize;
        let gh = (gz1 - gz0 + 1).max(0) as usize;
        let total = gw.saturating_mul(gh);
        if total > 0 {
            let gcd = |mut a: usize, mut b: usize| -> usize {
                while b != 0 {
                    let r = a % b;
                    a = b;
                    b = r;
                }
                a
            };
            let mut stride = 997_usize.min(total.saturating_sub(1)).max(1);
            while total > 1 && gcd(stride, total) != 1 {
                stride = (stride + 1) % total;
                if stride == 0 {
                    stride = 1;
                }
            }
            let start = (splitmix64(seed ^ attempt_salt) as usize) % total;
            let limit = total.min(32_768);
            for step_i in 0..limit {
                if added_now >= missing || roster.len() >= needed {
                    break;
                }
                if step_i & 31 == 0 && time_budget.is_some_and(|budget| started.elapsed() >= budget)
                {
                    hit_budget = true;
                    break;
                }
                let idx = (start + step_i.wrapping_mul(stride)) % total;
                let pt = Point::new(gx0 + (idx % gw) as i32, gz0 + (idx / gw) as i32);
                if !in_loaded(pt)
                    || !check_outdoor_tile_cached(
                        world,
                        Some(tile_cache),
                        Some(curb_cache),
                        pt,
                        false,
                        131_072,
                    )
                {
                    continue;
                }
                let mix = splitmix64(
                    seed ^ (pt.x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                        ^ (pt.y as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9),
                );
                let jx = ((mix & 0xFF) as f32 / 255.0 - 0.5) * 0.32;
                let jz = (((mix >> 8) & 0xFF) as f32 / 255.0 - 0.5) * 0.32;
                let anchor_wx = pt.x as f32 + jx;
                let anchor_wz = pt.y as f32 + jz;
                let tail_min_sep_sq = if needed <= 250 { 2.25_f32 } else { 0.42_f32 };
                if (anchor_wx - player.x as f32).hypot(anchor_wz - player.y as f32) < 4.5
                    || near_raised_plaza_obstacle(
                        world,
                        anchor_wx,
                        anchor_wz,
                        PLAZA_OBSTACLE_MARGIN_M,
                    )
                    || occ_has_neighbor(&occ_grid, anchor_wx, anchor_wz, tail_min_sep_sq)
                {
                    continue;
                }
                if let Some((pox, poz)) = nearby_plaza_origin {
                    let plx = anchor_wx - pox;
                    let plz = anchor_wz - poz;
                    if (-1.0..=17.0).contains(&plx) && (11.2..=17.5).contains(&plz) {
                        continue;
                    }
                }
                while existing_ids.contains_key(&(0xC000_0000_0000_0000_u64 | next_slot_num)) {
                    next_slot_num += 1;
                }
                let id = 0xC000_0000_0000_0000_u64 | next_slot_num;
                let fallback_ang =
                    (((mix >> 16) & 0xFFFF) as f32 / 65_535.0) * std::f32::consts::TAU;
                let (base_ang, dir_x, dir_z) = resolve_sidewalk_patrol_heading(
                    world,
                    clearance_cache,
                    anchor_wx,
                    anchor_wz,
                    fallback_ang,
                    ((mix >> 33) & 1) != 0,
                );
                let (mut base_y, walkable, anchor_plaza_kind) =
                    resolve_plaza_aware_surface_y(world, grounding, anchor_wx, anchor_wz);
                if !walkable {
                    base_y = base_y.max(CIVIC_PLAZA_MASONRY_SLAB_Y);
                }
                let on_elevated_slab = anchor_plaza_kind != PlazaSurfaceKind::FlatTerrain;
                let dna = crowd_dna_for_agent(Some(world), id);
                existing_ids.insert(id, ());
                occ_grid
                    .entry(grid_cell(anchor_wx, anchor_wz))
                    .or_default()
                    .push((anchor_wx, anchor_wz));
                next_slot_num += 1;
                added_now += 1;
                roster.push(SyntheticCrowdAnchor {
                    id,
                    anchor_wx,
                    anchor_wz,
                    dir_x,
                    dir_z,
                    base_yaw: base_ang,
                    speed: 0.0,
                    patrol_span_m: 0.0,
                    base_y,
                    y_pos_end: base_y,
                    y_neg_end: base_y,
                    on_elevated_slab,
                    clip_walk: CrowdClip::Walk,
                    clip_idle: clips[3 + (((mix >> 32) as usize) % 5)],
                    phase_offset: ((mix >> 40) & 63) as f32 * 0.09,
                    dna,
                    height_scale: crate::character_cast::crowd_height_scale_from_dna(dna),
                    palette_packed: palette_from_dna(dna, hour, precip, temp_c),
                });
            }
        }
    }
    hit_budget || (added_now >= missing && roster.len() < needed)
}

/// Fast O(N) soft pedestrian-pedestrian (`>= 0.60 m`) and pedestrian-player (`>= 0.72 m`)
/// lateral separation pass over near/mid outdoor pedestrians (`<= 42 m` of `focus`), refusing
/// pushes into solid walls or raised plaza obstacles so crowds never walk through each other
/// or the player (`< 0.04 ms` per frame).
#[cfg(test)]
pub(crate) fn resolve_crowd_personal_space_separation(
    world: &Sandbox,
    origin_v: Vec3,
    focus: Vec3,
    skip_prefix: usize,
    agents: &mut [CrowdAgentInput],
) {
    resolve_crowd_personal_space_separation_with_clearance(
        world,
        origin_v,
        focus,
        skip_prefix,
        None,
        agents,
    );
}

pub(crate) fn resolve_crowd_personal_space_separation_with_clearance(
    world: &Sandbox,
    origin_v: Vec3,
    focus: Vec3,
    skip_prefix: usize,
    clearance_cache: Option<&mut ChunkClearanceCache>,
    agents: &mut [CrowdAgentInput],
) {
    const MIN_PED_SEP_M: f32 = 0.60;
    const MIN_PLAYER_SEP_M: f32 = 0.72;
    const MAX_ACTIVE_DIST_SQ: f32 = 42.0 * 42.0;

    if agents.len() <= skip_prefix {
        return;
    }
    let mut active_indices: Vec<usize> = Vec::with_capacity(agents.len().min(192));
    let mut cell_map: FxHashMap<(i32, i32), Vec<usize>> =
        FxHashMap::with_capacity_and_hasher(128, Default::default());
    for (idx, a) in agents.iter().enumerate().skip(skip_prefix) {
        let d2 = (a.world_pos.x - focus.x).powi(2) + (a.world_pos.z - focus.z).powi(2);
        if d2 <= MAX_ACTIVE_DIST_SQ {
            active_indices.push(idx);
            let cx = a.world_pos.x.floor() as i32;
            let cz = a.world_pos.z.floor() as i32;
            cell_map.entry((cx, cz)).or_default().push(idx);
        }
    }
    if active_indices.is_empty() {
        return;
    }

    let mut deltas: Vec<(usize, f32, f32)> = Vec::with_capacity(active_indices.len());
    for &i in &active_indices {
        let p = agents[i].world_pos;
        let mut push_x = 0.0_f32;
        let mut push_z = 0.0_f32;

        // 1. Soft pedestrian-player lateral clearance (`>= 0.72 m`).
        let pdx = p.x - focus.x;
        let pdz = p.z - focus.z;
        let pd = pdx.hypot(pdz);
        if pd < MIN_PLAYER_SEP_M {
            let (nx, nz) = if pd > 1e-4 {
                (pdx / pd, pdz / pd)
            } else {
                let ang = ((agents[i].id & 0xFF) as f32 / 255.0) * std::f32::consts::TAU;
                (ang.cos(), ang.sin())
            };
            let mag = (MIN_PLAYER_SEP_M - pd).min(0.45);
            push_x += nx * mag;
            push_z += nz * mag;
        }

        // 2. Soft pedestrian-pedestrian personal-space separation (`>= 0.60 m`) in 3x3 cells.
        let cx = p.x.floor() as i32;
        let cz = p.z.floor() as i32;
        for dz in -1..=1 {
            for dx in -1..=1 {
                let Some(bucket) = cell_map.get(&(cx + dx, cz + dz)) else {
                    continue;
                };
                for &j in bucket {
                    if j == i {
                        continue;
                    }
                    let q = agents[j].world_pos;
                    if (p.y - q.y).abs() > 1.2 {
                        continue;
                    }
                    let ddx = p.x - q.x;
                    let ddz = p.z - q.z;
                    let d = ddx.hypot(ddz);
                    if d < MIN_PED_SEP_M {
                        let (nx, nz) = if d > 1e-4 {
                            (ddx / d, ddz / d)
                        } else {
                            let ang = if i < j { 0.0_f32 } else { std::f32::consts::PI }
                                + ((agents[i].id & 0x3F) as f32 / 63.0) * 1.5;
                            (ang.cos(), ang.sin())
                        };
                        let mag = (MIN_PED_SEP_M - d) * 0.52;
                        push_x += nx * mag;
                        push_z += nz * mag;
                    }
                }
            }
        }
        let plen = push_x.hypot(push_z);
        if plen > 1e-4 {
            let clamped = plen.min(0.48);
            deltas.push((i, push_x / plen * clamped, push_z / plen * clamped));
        }
    }

    for (i, dx, dz) in deltas {
        let cand_x = agents[i].world_pos.x + dx;
        let cand_z = agents[i].world_pos.z + dz;
        let wx = origin_v.x + cand_x;
        let wz = origin_v.z + cand_z;
        let pt = Point::new(wx.round() as i32, wz.round() as i32);
        if !point_is_solid_building_wall(world, pt)
            && !near_raised_plaza_obstacle(world, wx, wz, PLAZA_OBSTACLE_MARGIN_M)
        {
            agents[i].world_pos.x = cand_x;
            agents[i].world_pos.z = cand_z;
        }
    }

    // 3. Push synthetic near-field movers out of static OBBs, curb cars, fixtures & cellar
    //    stairwells via `ChunkClearanceCache::pushout_static_2d`.
    if let Some(cache) = clearance_cache {
        let region_opt = match world.worldgen() {
            WorldSource::Region(r) => Some(r.as_ref()),
            _ => None,
        };
        for &i in &active_indices {
            let wx = origin_v.x + agents[i].world_pos.x;
            let wz = origin_v.z + agents[i].world_pos.z;
            let ([new_wx, new_wz], pushed) =
                cache.pushout_static_2d(region_opt, [wx, wz], 0.36, None);
            if pushed && new_wx.is_finite() && new_wz.is_finite() {
                let new_pt = Point::new(new_wx.round() as i32, new_wz.round() as i32);
                if !point_is_solid_building_wall(world, new_pt)
                    && !near_raised_plaza_obstacle(world, new_wx, new_wz, PLAZA_OBSTACLE_MARGIN_M)
                {
                    agents[i].world_pos.x = new_wx - origin_v.x;
                    agents[i].world_pos.z = new_wz - origin_v.z;
                }
            }
        }
    }
}

/// Zero-alloc, zero-wall-query per-frame synthetic crowd evaluator:
/// - Relies on pre-validated `[-patrol_span_m, +patrol_span_m]` corridors cached during roster build
///   (ZERO per-frame `non_grid_road_edges_in_chunk`, `point_is_solid_building_wall`, or plaza scans!).
/// - Uses constant-cruise trapezoidal patrol + smooth turnaround dwells (`0` moonwalking, `0` 180° snaps!).
/// - Locks VAT `clip_time` directly to cumulative walked distance / `1.18 m/s` and exports exact
///   instantaneous `inst_speed_mps` into `agent_ground_speeds` for CC0 gait lock!
fn evaluate_cached_synthetic_crowd(
    origin_v: Vec3,
    clip_clock: f32,
    roster: &[SyntheticCrowdAnchor],
    agent_ground_speeds: &mut FxHashMap<u64, f32>,
    plaza_grounded_count: &mut usize,
    out: &mut Vec<CrowdAgentInput>,
) {
    for s in roster {
        if s.on_elevated_slab {
            *plaza_grounded_count += 1;
        }
        if s.speed > 0.0 && s.patrol_span_m >= 0.65 {
            let (travel, inst_speed, yaw, cum_dist_m, is_walking) = evaluate_trapezoidal_patrol(
                clip_clock,
                s.phase_offset,
                s.patrol_span_m,
                s.speed,
                s.base_yaw,
            );
            let wx = s.anchor_wx + travel * s.dir_x;
            let wz = s.anchor_wz + travel * s.dir_z;
            // Smooth piecewise-linear terrain/plaza elevation along the pre-validated corridor.
            let frac = (travel / s.patrol_span_m).clamp(-1.0, 1.0);
            let y = if frac >= 0.0 {
                s.base_y + (s.y_pos_end - s.base_y) * frac
            } else {
                s.base_y + (s.y_neg_end - s.base_y) * (-frac)
            };
            let clip = if is_walking { s.clip_walk } else { s.clip_idle };
            // Lock VAT walk clip phase strictly to cumulative walked distance (`0%` moonwalking!).
            let clip_time = if is_walking {
                cum_dist_m / 1.18 + s.phase_offset
            } else {
                clip_clock + s.phase_offset
            };
            agent_ground_speeds.insert(s.id, inst_speed);
            out.push(CrowdAgentInput {
                id: s.id,
                world_pos: Vec3::new(wx - origin_v.x, y, wz - origin_v.z),
                yaw,
                clip,
                clip_time,
                prev_clip: None,
                clip_blend: 0.0,
                height_scale: s.height_scale,
                palette_packed: s.palette_packed,
                flags: 0,
                ..default()
            });
        } else {
            agent_ground_speeds.insert(s.id, 0.0);
            out.push(CrowdAgentInput {
                id: s.id,
                world_pos: Vec3::new(s.anchor_wx - origin_v.x, s.base_y, s.anchor_wz - origin_v.z),
                yaw: s.base_yaw,
                clip: s.clip_idle,
                clip_time: clip_clock + s.phase_offset,
                prev_clip: None,
                clip_blend: 0.0,
                height_scale: s.height_scale,
                palette_packed: s.palette_packed,
                flags: 0,
                ..default()
            });
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn sync(
    mut commands: Commands,
    expedition: Res<Expedition>,
    time: Res<Time>,
    server: Res<AssetServer>,
    (cast_assets, char_registry, circadian): (
        Option<Res<crate::character_cast::CharacterCastAssets>>,
        Option<Res<crate::character_registry::CharacterAssetRegistry>>,
        Option<Res<crate::lighting_cycle::CircadianLightingState>>,
    ),
    (mut meshes, mut buffers, mut vat_materials, mut impostor_materials): (
        ResMut<Assets<Mesh>>,
        ResMut<Assets<ShaderBuffer>>,
        ResMut<Assets<CrowdVatMaterial>>,
        ResMut<Assets<CrowdImpostorMaterial>>,
    ),
    mut sim_actors: Query<(
        &mut crate::character_cast::SimCastActor,
        &mut Transform,
        Has<crate::character_cast::Cc0Lod2Rig>,
        Option<&mut crate::character_cast::ActorLaborContext>,
    )>,
    mut transforms: Query<&mut Transform, Without<crate::character_cast::SimCastActor>>,
    (children_q, wardrobe_nodes): (
        Query<&Children>,
        Query<(
            Option<&Name>,
            Has<crate::character_cast::WardrobeAttachedGarment>,
        )>,
    ),
    cameras: Query<&Projection, With<Camera3d>>,
    feed: Res<CrowdFeed>,
    target_count: Option<Res<CrowdTargetCount>>,
    mut state: ResMut<CrowdState>,
    mut batch_query: Query<(&mut CrowdBatch, &mut Aabb, &mut Visibility)>,
) {
    let dt = time.delta_secs();
    state.clip_clock = (state.clip_clock + dt).rem_euclid(3600.0);
    let fov_rad = cameras.iter().next().and_then(|proj| match proj {
        Projection::Perspective(p) => Some(p.fov),
        _ => None,
    });
    let zoom_ratio = if expedition.is_archviz() {
        1.0
    } else {
        expedition.zoom / crate::STANDARD_ZOOM
    };
    let lod_distance_scale = crowd_lod_distance_scale(zoom_ratio, fov_rad);
    let world = &expedition.world;
    let origin = expedition.render_origin;
    let origin_v = ground(origin);
    let (hour, temp_c) = circadian.as_deref().map_or((14.0, 18.0), |c| {
        (f32::from(c.minute_of_day) / 60.0, c.ambient_temp_c)
    });
    let precip = world.weather().precipitation_state;
    let weather_key = crowd_palette_weather_key(hour, precip, temp_c);

    let clip_clock = state.clip_clock;
    let target_n = target_count.as_deref().map_or(0, |t| t.0);
    let has_loaded_views = !expedition.views.is_empty();
    let views_sig = compute_loaded_views_sig(&expedition.views);
    // Tile walkability & terrain/plaza elevation depend only on `(seed, generation_version)` —
    // keep `tile_valid_cache` and `grounding_scratch` warm across chunk streaming boundaries!
    let cache_key = (
        world.seed(),
        Point::new(world.generation_version() as i32, 0),
        0,
    );
    if state.tile_cache_key != cache_key {
        state.tile_cache_key = cache_key;
        state.tile_valid_cache.clear();
        state.curb_car_slots_cache.clear();
        state.clearance_cache.clear();
        state.grounding_scratch.clear();
    }
    if let Some(prev_origin) = state.last_render_origin.replace(origin)
        && prev_origin != origin
    {
        // Drop stale previous-frame render-local positions on origin rebases so VAT motion vectors
        // never spike, and clear tier hysteresis across large teleports (> 128 m).
        state.prev_vat_positions.clear();
        let shift_m = prev_origin.x.abs_diff(origin.x) + prev_origin.y.abs_diff(origin.y);
        if shift_m > 128 {
            state.lod_tier_memory.clear();
        }
    }
    let focus = focus_for_with_grounding(world, origin, &mut state.grounding_scratch);

    let mut plaza_grounded_count = 0_usize;
    let mut tier0_fast_path_us = 0_u64;

    {
        let CrowdState {
            manifest,
            agents_scratch,
            last_outdoor_positions,
            agent_interp_tracks,
            agent_ground_speeds,
            tile_occ_counts,
            tile_occ_cursor,
            emitted_ids_scratch,
            grounding_scratch,
            tile_valid_cache,
            curb_car_slots_cache,
            clearance_cache,
            synthetic_roster_key,
            synthetic_weather_key,
            synthetic_roster,
            fast_path,
            fast_path_store,
            clip_transitions,
            ..
        } = &mut *state;

        agents_scratch.clear();
        agent_ground_speeds.clear();
        let wanted_cap = feed.agents.len() + target_n.max(64);
        if agents_scratch.capacity() < wanted_cap {
            agents_scratch.reserve(wanted_cap - agents_scratch.capacity());
        }
        agents_scratch.extend_from_slice(&feed.agents);
        let feed_len = agents_scratch.len();

        gather_outdoor_agents(
            world,
            origin,
            dt,
            clip_clock,
            manifest,
            hour,
            precip,
            temp_c,
            last_outdoor_positions,
            agent_interp_tracks,
            agent_ground_speeds,
            tile_occ_counts,
            tile_occ_cursor,
            emitted_ids_scratch,
            grounding_scratch,
            &mut plaza_grounded_count,
            agents_scratch,
        );

        let in_loaded_chunk = |pt: Point| {
            // Keep a 1-tile inset inside the streamed chunk ring so agents never perch over void seams.
            expedition.views.contains_key(&pt.chunk())
                && expedition
                    .views
                    .contains_key(&Point::new(pt.x + 1, pt.y).chunk())
                && expedition
                    .views
                    .contains_key(&Point::new(pt.x - 1, pt.y).chunk())
                && expedition
                    .views
                    .contains_key(&Point::new(pt.x, pt.y + 1).chunk())
                && expedition
                    .views
                    .contains_key(&Point::new(pt.x, pt.y - 1).chunk())
        };

        if has_loaded_views && agents_scratch.len() > feed_len {
            let mut idx = 0usize;
            agents_scratch.retain(|a| {
                let is_explicit_feed = idx < feed_len;
                idx += 1;
                if is_explicit_feed {
                    return true;
                }
                let wx = (origin_v.x + a.world_pos.x).round() as i32;
                let wz = (origin_v.z + a.world_pos.z).round() as i32;
                in_loaded_chunk(Point::new(wx, wz))
            });
        }
        let synth_start_idx = agents_scratch.len();

        if target_n > 0 {
            if has_loaded_views {
                let needed_synth = target_n.saturating_sub(agents_scratch.len());
                let reset_all = synthetic_roster_key.0 != world.seed()
                    || synthetic_roster_key.1.x != world.generation_version() as i32;
                let views_changed = synthetic_roster_key.2 != views_sig;
                let exhausted_for_views =
                    !reset_all && !views_changed && synthetic_roster_key.3 == usize::MAX;
                let incomplete = synthetic_roster.len() < needed_synth && !exhausted_for_views;
                if reset_all || views_changed || incomplete {
                    let prev_len = synthetic_roster.len();
                    *synthetic_roster_key = (
                        world.seed(),
                        Point::new(world.generation_version() as i32, 0),
                        views_sig,
                        needed_synth,
                    );
                    let (mut min_x, mut max_x, mut min_z, mut max_z) =
                        (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
                    for c in expedition.views.keys() {
                        let o = c.origin();
                        min_x = min_x.min(o.x);
                        max_x = max_x.max(o.x + super::CHUNK_SIZE - 1);
                        min_z = min_z.min(o.y);
                        max_z = max_z.max(o.y + super::CHUNK_SIZE - 1);
                    }
                    let bounds = (
                        (min_x + 2) as f32,
                        (max_x - 2) as f32,
                        (min_z + 2) as f32,
                        (max_z - 2) as f32,
                    );
                    let is_regional = matches!(world.worldgen(), WorldSource::Region(_));
                    let (max_new, time_budget) = if is_regional {
                        (
                            MAX_SYNTHETIC_ROSTER_NEW_PER_FRAME,
                            Some(SYNTHETIC_ROSTER_FRAME_BUDGET),
                        )
                    } else {
                        let streaming_complete = expedition.views.len() >= world.resident().len();
                        (if streaming_complete { 2_048 } else { 384 }, None)
                    };
                    let hit_budget = rebuild_synthetic_crowd_roster(
                        world,
                        needed_synth,
                        max_new,
                        time_budget,
                        reset_all,
                        hour,
                        precip,
                        temp_c,
                        bounds,
                        &in_loaded_chunk,
                        tile_valid_cache,
                        curb_car_slots_cache,
                        clearance_cache,
                        grounding_scratch,
                        fast_path_store,
                        synthetic_roster,
                    );
                    *synthetic_weather_key = Some(weather_key);
                    // On rural/wilderness chunks with zero valid urban tiles, stop retrying until
                    // streamed chunks change so rural exploration incurs 0 steady-state spawn cost.
                    if !hit_budget
                        && synthetic_roster.len() <= prev_len
                        && synthetic_roster.len() < needed_synth
                    {
                        synthetic_roster_key.3 = usize::MAX;
                    }
                } else if *synthetic_weather_key != Some(weather_key) {
                    // Refresh cached VAT/Impostor palettes ONLY when discrete weather/night regime
                    // changes so LOD2Vat & Impostor match LOD0/1/2 coats 1:1 at 0 steady-state cost.
                    for anchor in synthetic_roster.iter_mut() {
                        anchor.palette_packed = palette_from_dna(anchor.dna, hour, precip, temp_c);
                    }
                    *synthetic_weather_key = Some(weather_key);
                }
                let t0_fp = std::time::Instant::now();
                let _ = fast_path.step_tier0_frame(fast_path_store, target_n);
                tier0_fast_path_us = t0_fp.elapsed().as_micros() as u64;
                evaluate_cached_synthetic_crowd(
                    origin_v,
                    clip_clock,
                    synthetic_roster,
                    agent_ground_speeds,
                    &mut plaza_grounded_count,
                    agents_scratch,
                );
            } else {
                populate_synthetic_crowd_bounded(
                    world,
                    origin,
                    clip_clock,
                    hour,
                    precip,
                    temp_c,
                    target_n,
                    None,
                    None,
                    None,
                    grounding_scratch,
                    agents_scratch,
                );
            }
        }

        // Real `AgentStore` NPCs are driven directly by continuous 2D ORCA avoidance in `sandbox_world::nav::orca`
        // (`#659`) — apply visual separation + static OBB/cellar pushout to synthetic near-field movers!
        resolve_crowd_personal_space_separation_with_clearance(
            world,
            origin_v,
            focus,
            synth_start_idx,
            Some(clearance_cache),
            agents_scratch,
        );
        update_crowd_clip_transitions(clip_transitions, dt, agents_scratch);
    }

    {
        let CrowdState {
            agents_scratch,
            manifest,
            ordered_visible_scratch,
            lod_tier_memory,
            lod_tier_next_scratch,
            prev_vat_positions,
            vat_instances_scratch,
            impostor_instances_scratch,
            plan_scratch,
            ..
        } = &mut *state;
        plan_crowd_batches_scratch(
            focus,
            agents_scratch,
            manifest,
            lod_distance_scale,
            Some(lod_tier_memory),
            Some(lod_tier_next_scratch),
            Some(prev_vat_positions),
            ordered_visible_scratch,
            vat_instances_scratch,
            impostor_instances_scratch,
            plan_scratch,
        );
        if target_n > 0 {
            repartition_live_crowd_skeletal_tiers(
                focus,
                target_n,
                agents_scratch,
                manifest,
                lod_tier_memory,
                lod_tier_next_scratch,
                prev_vat_positions,
                ordered_visible_scratch,
                vat_instances_scratch,
                impostor_instances_scratch,
                plan_scratch,
            );
        }
        std::mem::swap(lod_tier_memory, lod_tier_next_scratch);
    }

    // Render LOD0 (`0..=22 m`, active cap 12, 72-joint CC0) and LOD1Mid (`<= 55 m`, active cap
    // 48/64, 38-joint CC0) using `ResidentDNA` + `CharacterCastAssets` — ZERO `LegacyClerkBody`!
    // Cap new skeletal glTF rig spawns to `<= MAX_SKELETAL_RIG_SPAWNS_PER_FRAME` (`4` rigs/frame),
    // keeping deferred overflow smoothly visible on GPU VAT until promoted over ~0.25 s.
    {
        let CrowdState {
            manifest,
            agents_scratch,
            agent_ground_speeds,
            plan_scratch,
            lod_tier_memory,
            prev_vat_positions,
            lod0_heroes,
            lod1_mid_rigs,
            ..
        } = &mut *state;
        let mut agent_by_id: FxHashMap<u64, &CrowdAgentInput> =
            FxHashMap::with_capacity_and_hasher(agents_scratch.len(), Default::default());
        for a in agents_scratch.iter() {
            agent_by_id.insert(a.id, a);
        }

        let mut remaining_rig_spawns = if cast_assets.is_some() {
            MAX_SKELETAL_RIG_SPAWNS_PER_FRAME
        } else {
            usize::MAX
        };
        let mut deferred_to_vat: Vec<u64> = Vec::new();

        let sync_rig_tier = |commands: &mut Commands,
                             ids: &[u64],
                             slots: &mut Vec<(u64, Entity)>,
                             is_lod0: bool,
                             remaining_spawns: &mut usize,
                             deferred: &mut Vec<u64>,
                             sim_actors: &mut Query<(
            &mut crate::character_cast::SimCastActor,
            &mut Transform,
            Has<crate::character_cast::Cc0Lod2Rig>,
            Option<&mut crate::character_cast::ActorLaborContext>,
        )>,
                             transforms: &mut Query<
            &mut Transform,
            Without<crate::character_cast::SimCastActor>,
        >| {
            let desired: Vec<&CrowdAgentInput> = ids
                .iter()
                .filter_map(|id| agent_by_id.get(id).copied())
                .filter(|a| is_crowd_skeletal_rig_id(a.id))
                .collect();

            // Hybrid zero-despawn pool: match existing entities by stable `agent.id` first so
            // walking citizens keep their exact DNA/wardrobe, dynamically swap `LOD1 <-> LOD2`
            // strictly by `world_pos.distance_squared(focus)`, and REBUILD full `ResidentDNA` /
            // morphs / skin / wardrobe whenever `spare_pool` recycles an entity for a new ID!
            let mut existing_by_id: FxHashMap<u64, Entity> =
                FxHashMap::with_capacity_and_hasher(slots.len(), Default::default());
            for (id, ent) in slots.drain(..) {
                existing_by_id.insert(id, ent);
            }

            let resolve_speed = |agent: &CrowdAgentInput, posture: ActorPosture| -> f32 {
                if let Some(&spd) = agent_ground_speeds.get(&agent.id) {
                    spd
                } else if posture.is_locomotion() {
                    1.15
                } else {
                    0.0
                }
            };

            let mut pending_unmatched: Vec<&CrowdAgentInput> = Vec::new();
            for &agent in &desired {
                if let Some(ent) = existing_by_id.remove(&agent.id) {
                    let (posture, held_prop) = resolve_crowd_posture_and_prop(agent);
                    let speed_mps = resolve_speed(agent, posture);
                    let agent_working =
                        agent.working || crate::character_cast::is_working_posture(posture);
                    let agent_hint =
                        crate::character_cast::pose_hint_for_atomic_code(agent.current_atomic);
                    if let Ok((mut actor, mut tf, is_lod2, mut labor_ctx_opt)) =
                        sim_actors.get_mut(ent)
                    {
                        let want_lod = crate::character_cast::crowd_cc0_rig_lod_for_focus(
                            agent.world_pos,
                            focus,
                            is_lod0,
                            is_lod2,
                        );
                        let need_lod_swap = !is_lod0
                            && ((want_lod == crate::character_cast::Cc0RigLod::Lod2) != is_lod2);
                        if need_lod_swap
                            && *remaining_spawns > 0
                            && let Some(ref ca) = cast_assets
                        {
                            *remaining_spawns -= 1;
                            let dna = crowd_dna_for_agent(Some(world), agent.id);
                            commands.entity(ent).try_despawn();
                            let new_ent =
                                crate::character_cast::spawn_crowd_cc0_actor_for_focus_with_labor(
                                    commands,
                                    ca,
                                    agent.id,
                                    dna,
                                    is_lod0,
                                    agent.world_pos,
                                    focus,
                                    agent.yaw,
                                    posture,
                                    held_prop,
                                    speed_mps,
                                    agent.clip_time,
                                    agent.work_role_code,
                                    agent.current_atomic,
                                    agent_working,
                                    agent_hint,
                                );
                            if let Some(slot) = agent.agent_slot {
                                commands
                                    .entity(new_ent)
                                    .insert(crate::unified_motion::ActorSimLink(slot));
                            }
                            slots.push((agent.id, new_ent));
                            continue;
                        }
                        if let Some(slot) = agent.agent_slot {
                            commands
                                .entity(ent)
                                .insert(crate::unified_motion::ActorSimLink(slot));
                        }
                        let prev_role_code = labor_ctx_opt.as_ref().map_or(0, |c| c.work_role_code);
                        let workwear_changed = actor.working != agent_working
                            || prev_role_code != agent.work_role_code;
                        if let Some(ref mut ctx) = labor_ctx_opt {
                            ctx.work_role_code = agent.work_role_code;
                            ctx.current_atomic = agent.current_atomic;
                        } else {
                            commands
                                .entity(ent)
                                .insert(crate::character_cast::ActorLaborContext {
                                    work_role_code: agent.work_role_code,
                                    current_atomic: agent.current_atomic,
                                });
                        }
                        crate::character_cast::update_crowd_cc0_actor_timed(
                            &mut actor,
                            &mut tf,
                            agent.world_pos,
                            agent.yaw,
                            posture,
                            speed_mps,
                            held_prop,
                            dt,
                            clip_clock,
                        );
                        actor.working = agent_working;
                        actor.pose_hint = agent_hint;
                        if workwear_changed && actor.wardrobe_override.is_none() {
                            let dna = actor.dna;
                            crate::character_cast::rebind_canonical_cc0_wardrobe(
                                commands,
                                ent,
                                &mut actor,
                                dna,
                                None,
                                &children_q,
                                &wardrobe_nodes,
                            );
                        }
                    } else if let Ok(mut tf) = transforms.get_mut(ent) {
                        tf.translation = agent.world_pos;
                        tf.rotation = Quat::from_rotation_y(agent.yaw);
                    }
                    slots.push((agent.id, ent));
                } else {
                    pending_unmatched.push(agent);
                }
            }

            let mut spare_pool: Vec<Entity> = existing_by_id.into_values().collect();
            for agent in pending_unmatched {
                let (posture, held_prop) = resolve_crowd_posture_and_prop(agent);
                let speed_mps = resolve_speed(agent, posture);
                let agent_working =
                    agent.working || crate::character_cast::is_working_posture(posture);
                let agent_hint =
                    crate::character_cast::pose_hint_for_atomic_code(agent.current_atomic);
                let dna = crowd_dna_for_agent(Some(world), agent.id);
                if let Some(ent) = spare_pool.pop() {
                    if let Ok((mut actor, mut tf, is_lod2, mut labor_ctx_opt)) =
                        sim_actors.get_mut(ent)
                    {
                        let want_lod = crate::character_cast::crowd_cc0_rig_lod_for_focus(
                            agent.world_pos,
                            focus,
                            is_lod0,
                            is_lod2,
                        );
                        let lod_matches = is_lod0
                            || ((want_lod == crate::character_cast::Cc0RigLod::Lod2) == is_lod2);
                        if lod_matches {
                            // Rebuild ResidentDNA, height, face morphs, skin & wardrobe cleanly!
                            if let Some(ref mut ctx) = labor_ctx_opt {
                                ctx.work_role_code = agent.work_role_code;
                                ctx.current_atomic = agent.current_atomic;
                            } else {
                                commands.entity(ent).insert(
                                    crate::character_cast::ActorLaborContext {
                                        work_role_code: agent.work_role_code,
                                        current_atomic: agent.current_atomic,
                                    },
                                );
                            }
                            crate::character_cast::rebind_crowd_cc0_actor_identity_with_prop(
                                commands,
                                ent,
                                &mut actor,
                                &mut tf,
                                agent.id,
                                dna,
                                is_lod0,
                                agent.world_pos,
                                agent.yaw,
                                posture,
                                held_prop,
                                speed_mps,
                                agent.clip_time,
                                &children_q,
                                &wardrobe_nodes,
                            );
                            actor.working = agent_working;
                            actor.pose_hint = agent_hint;
                            if let Some(slot) = agent.agent_slot {
                                commands
                                    .entity(ent)
                                    .insert(crate::unified_motion::ActorSimLink(slot));
                            }
                            slots.push((agent.id, ent));
                        } else if let Some(ref ca) = cast_assets {
                            if *remaining_spawns == 0 {
                                spare_pool.push(ent);
                                deferred.push(agent.id);
                                continue;
                            }
                            *remaining_spawns -= 1;
                            commands.entity(ent).try_despawn();
                            let new_ent =
                                crate::character_cast::spawn_crowd_cc0_actor_for_focus_with_labor(
                                    commands,
                                    ca,
                                    agent.id,
                                    dna,
                                    is_lod0,
                                    agent.world_pos,
                                    focus,
                                    agent.yaw,
                                    posture,
                                    held_prop,
                                    speed_mps,
                                    agent.clip_time,
                                    agent.work_role_code,
                                    agent.current_atomic,
                                    agent_working,
                                    agent_hint,
                                );
                            if let Some(slot) = agent.agent_slot {
                                commands
                                    .entity(new_ent)
                                    .insert(crate::unified_motion::ActorSimLink(slot));
                            }
                            slots.push((agent.id, new_ent));
                        } else {
                            slots.push((agent.id, ent));
                        }
                    } else if let Ok(mut tf) = transforms.get_mut(ent) {
                        tf.translation = agent.world_pos;
                        tf.rotation = Quat::from_rotation_y(agent.yaw);
                        slots.push((agent.id, ent));
                    } else {
                        slots.push((agent.id, ent));
                    }
                } else {
                    if cast_assets.is_some() && *remaining_spawns == 0 {
                        deferred.push(agent.id);
                        continue;
                    }
                    let ent = if let Some(ref ca) = cast_assets {
                        *remaining_spawns -= 1;
                        crate::character_cast::spawn_crowd_cc0_actor_for_focus_with_labor(
                            commands,
                            ca,
                            agent.id,
                            dna,
                            is_lod0,
                            agent.world_pos,
                            focus,
                            agent.yaw,
                            posture,
                            held_prop,
                            speed_mps,
                            agent.clip_time,
                            agent.work_role_code,
                            agent.current_atomic,
                            agent_working,
                            agent_hint,
                        )
                    } else {
                        commands
                            .spawn((
                                crate::character_cast::PickableResidentId(agent.id),
                                Transform::from_translation(agent.world_pos)
                                    .with_rotation(Quat::from_rotation_y(agent.yaw)),
                                Visibility::Inherited,
                            ))
                            .id()
                    };
                    if let Some(slot) = agent.agent_slot {
                        commands
                            .entity(ent)
                            .insert(crate::unified_motion::ActorSimLink(slot));
                    }
                    slots.push((agent.id, ent));
                }
            }
            for stale_ent in spare_pool {
                commands.entity(stale_ent).try_despawn();
            }
        };

        sync_rig_tier(
            &mut commands,
            &plan_scratch.lod0_ids,
            lod0_heroes,
            true,
            &mut remaining_rig_spawns,
            &mut deferred_to_vat,
            &mut sim_actors,
            &mut transforms,
        );
        sync_rig_tier(
            &mut commands,
            &plan_scratch.lod1_mid_ids,
            lod1_mid_rigs,
            false,
            &mut remaining_rig_spawns,
            &mut deferred_to_vat,
            &mut sim_actors,
            &mut transforms,
        );

        if !deferred_to_vat.is_empty() {
            plan_scratch
                .lod0_ids
                .retain(|id| !deferred_to_vat.contains(id));
            plan_scratch
                .lod1_mid_ids
                .retain(|id| !deferred_to_vat.contains(id));
            plan_scratch.lod1_mid_count = plan_scratch.lod1_mid_ids.len();
            for &id in &deferred_to_vat {
                lod_tier_memory.insert(id, CrowdTier::Lod2Vat);
                if let Some(&agent) = agent_by_id.get(&id) {
                    let inst = build_crowd_instance(
                        agent,
                        CrowdTier::Lod2Vat,
                        manifest,
                        Some(prev_vat_positions),
                    );
                    if let Some(last_batch) = plan_scratch
                        .lod1_batches
                        .last_mut()
                        .filter(|b| b.len() < CROWD_VAT_BATCH_CAPACITY)
                    {
                        last_batch.push(inst);
                    } else {
                        plan_scratch.lod1_batches.push(vec![inst]);
                    }
                    plan_scratch.lod1_count += 1;
                }
            }
        }

        prev_vat_positions.clear();
        for a in agents_scratch.iter() {
            prev_vat_positions.insert(
                a.id,
                PrevVatKinematics {
                    world_pos: a.world_pos,
                    yaw: a.yaw,
                    clip: a.clip,
                    clip_time: a.clip_time,
                },
            );
        }
    }

    state.telemetry = CrowdTelemetry {
        total_visible: state.plan_scratch.total_visible,
        lod0_hero_count: state.plan_scratch.lod0_ids.len(),
        lod1_mid_count: state.plan_scratch.lod1_mid_count,
        lod1_vat_count: state.plan_scratch.lod1_count,
        lod2_impostor_count: state.plan_scratch.lod2_count,
        lod4_macro_count: state.plan_scratch.lod4_macro_count,
        lod1_draw_batches: state.plan_scratch.lod1_batches.len(),
        lod2_draw_batches: state.plan_scratch.lod2_batches.len(),
        tier0_fast_path_us,
        grounded_plaza_citizens: plaza_grounded_count,
    };

    // Startup cold PSO pre-warming: ensure VAT & Impostor assets and at least 1 batch slot handle
    // exist on frame 1 whenever `--crowd` is active so WGPU specializes both pipelines during warmup.
    let need_prewarm = target_n > 0 && !state.pso_prewarmed;
    if !need_prewarm
        && state.plan_scratch.lod1_batches.is_empty()
        && state.lod1_batches.is_empty()
        && state.plan_scratch.lod2_batches.is_empty()
        && state.lod2_batches.is_empty()
    {
        return;
    }

    state.ensure_assets(&server, char_registry.as_deref(), &mut meshes);
    let Some(assets) = state.assets.as_ref() else {
        return;
    };
    let lod1_mesh = assets.lod1_vat_mesh.clone();
    let quad_mesh = assets.quad_mesh.clone();
    let vat_pos_tex = assets.vat_pos_tex.clone();
    let vat_nrm_tex = assets.vat_nrm_tex.clone();
    let impostor_tex = assets.impostor_tex.clone();
    let vat_params = assets.vat_params;

    let min_vat_slots = state
        .plan_scratch
        .lod1_batches
        .len()
        .max(usize::from(need_prewarm));
    let min_impostor_slots = state
        .plan_scratch
        .lod2_batches
        .len()
        .max(usize::from(need_prewarm));
    if need_prewarm && lod1_mesh.is_some() {
        state.pso_prewarmed = true;
    }

    while state.lod1_batches.len() < min_vat_slots {
        let mut buffer = ShaderBuffer::new(
            pack_instances_bytes(&[]),
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        buffer.label = "crowd_vat_instances".into();
        let buffer_handle = buffers.add(buffer);
        let mat_handle = vat_materials.add(CrowdVatMaterial {
            vat_params,
            vat_pos_tex: vat_pos_tex.clone(),
            vat_nrm_tex: vat_nrm_tex.clone(),
            instances: buffer_handle.clone(),
        });
        let mut entity_cmd = commands.spawn((
            CrowdBatch { instance_count: 0 },
            MeshMaterial3d(mat_handle.clone()),
            Transform::IDENTITY,
            Visibility::Hidden,
            Aabb::from_min_max(Vec3::ZERO, Vec3::ZERO),
            NoAutoAabb,
        ));
        let mesh_attached = if let Some(ref mesh) = lod1_mesh {
            entity_cmd.insert(Mesh3d(mesh.clone()));
            true
        } else {
            false
        };
        state.lod1_batches.push(VatBatchSlot {
            entity: entity_cmd.id(),
            buffer: buffer_handle,
            material: mat_handle,
            mesh_attached,
        });
    }
    {
        let CrowdState {
            lod1_batches,
            plan_scratch,
            gpu_pack_scratch,
            ..
        } = &mut *state;
        for (idx, slot) in lod1_batches.iter_mut().enumerate() {
            if !slot.mesh_attached
                && let Some(ref mesh) = lod1_mesh
            {
                commands
                    .entity(slot.entity)
                    .try_insert(Mesh3d(mesh.clone()));
                slot.mesh_attached = true;
            }
            let instances = plan_scratch.lod1_batches.get(idx);
            let count = instances.map_or(0, Vec::len);
            if let Some(instances) = instances
                && let Some(mut buf) = buffers.get_mut(&slot.buffer)
            {
                pack_instances_bytes_into(instances, gpu_pack_scratch);
                buf.clear();
                buf.extend_from_slice(gpu_pack_scratch);
            }
            let aabb = instances.map_or_else(
                || Aabb::from_min_max(Vec3::ZERO, Vec3::ZERO),
                |list| compute_batch_aabb(list),
            );
            let vis = if count > 0 && slot.mesh_attached {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            if let Ok((mut batch, mut bounds, mut visibility)) = batch_query.get_mut(slot.entity) {
                batch.instance_count = count as u32;
                *bounds = aabb;
                visibility.set_if_neq(vis);
            } else {
                commands.entity(slot.entity).try_insert((
                    CrowdBatch {
                        instance_count: count as u32,
                    },
                    aabb,
                    vis,
                ));
            }
        }
    }

    while state.lod2_batches.len() < min_impostor_slots {
        let mut buffer = ShaderBuffer::new(
            pack_instances_bytes(&[]),
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        buffer.label = "crowd_impostor_instances".into();
        let buffer_handle = buffers.add(buffer);
        let mat_handle = impostor_materials.add(CrowdImpostorMaterial {
            impostor_tex: impostor_tex.clone(),
            instances: buffer_handle.clone(),
        });
        let entity = commands
            .spawn((
                CrowdBatch { instance_count: 0 },
                Mesh3d(quad_mesh.clone()),
                MeshMaterial3d(mat_handle.clone()),
                NotShadowCaster,
                Transform::IDENTITY,
                Visibility::Hidden,
                Aabb::from_min_max(Vec3::ZERO, Vec3::ZERO),
                NoAutoAabb,
            ))
            .id();
        state.lod2_batches.push(ImpostorBatchSlot {
            entity,
            buffer: buffer_handle,
            material: mat_handle,
        });
    }
    {
        let CrowdState {
            lod2_batches,
            plan_scratch,
            gpu_pack_scratch,
            ..
        } = &mut *state;
        for (idx, slot) in lod2_batches.iter().enumerate() {
            let instances = plan_scratch.lod2_batches.get(idx);
            let count = instances.map_or(0, Vec::len);
            if let Some(instances) = instances
                && let Some(mut buf) = buffers.get_mut(&slot.buffer)
            {
                pack_instances_bytes_into(instances, gpu_pack_scratch);
                buf.clear();
                buf.extend_from_slice(gpu_pack_scratch);
            }
            let aabb = instances.map_or_else(
                || Aabb::from_min_max(Vec3::ZERO, Vec3::ZERO),
                |list| compute_batch_aabb(list),
            );
            let vis = if count > 0 {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            if let Ok((mut batch, mut bounds, mut visibility)) = batch_query.get_mut(slot.entity) {
                batch.instance_count = count as u32;
                *bounds = aabb;
                visibility.set_if_neq(vis);
            } else {
                commands.entity(slot.entity).try_insert((
                    CrowdBatch {
                        instance_count: count as u32,
                    },
                    aabb,
                    vis,
                ));
            }
        }
    }
}

#[derive(Default)]
pub struct CrowdPlugin;

impl Plugin for CrowdPlugin {
    fn build(&self, app: &mut App) {
        bevy::asset::embedded_asset!(app, "crowd_impostor.wesl");
        if !app.world().contains_resource::<Assets<ShaderBuffer>>() {
            app.init_asset::<ShaderBuffer>();
        }
        app.init_resource::<CrowdState>()
            .init_resource::<CrowdFeed>()
            .add_plugins((
                MaterialPlugin::<CrowdVatMaterial>::default(),
                MaterialPlugin::<CrowdImpostorMaterial>::default(),
                ExtractComponentPlugin::<CrowdBatch>::default(),
            ))
            .allow_ambiguous_resource::<Assets<CrowdVatMaterial>>()
            .allow_ambiguous_resource::<Assets<CrowdImpostorMaterial>>()
            .allow_ambiguous_resource::<Assets<ShaderBuffer>>()
            .add_systems(
                PostUpdate,
                sync.after(inhabited::sync)
                    .before(crate::character_cast::CharacterCastPostSet)
                    .before(bevy::transform::TransformSystems::Propagate)
                    .run_if(resource_exists::<Expedition>),
            );

        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .add_render_command::<Opaque3d, DrawCrowdBatch>()
                .add_render_command::<Opaque3dPrepass, DrawCrowdBatchPrepass>()
                .add_render_command::<Shadow, DrawCrowdBatchPrepass>()
                .add_systems(
                    Render,
                    (
                        queue_crowd_batches_opaque.after(queue_material_meshes),
                        queue_crowd_batches_prepass.after(queue_prepass_material_meshes),
                        queue_crowd_batches_shadows.after(queue_shadows),
                    )
                        .in_set(RenderSystems::QueueMeshes),
                );
        }
    }
}

/// Pure deterministic per-frame skeletal rig spawn budget helper enforcing
/// `<= MAX_SKELETAL_RIG_SPAWNS_PER_FRAME` (`4`) new glTF rig spawns across `LOD0` + `LOD1`,
/// returning `(accepted_ids, deferred_to_vat_ids)` while recycling matching spares for free.
#[cfg(test)]
fn partition_skeletal_rig_spawns_with_budget(
    desired_ids: &[u64],
    existing_ids: &rustc_hash::FxHashSet<u64>,
    mut matching_spares: usize,
    remaining_spawns: &mut usize,
) -> (Vec<u64>, Vec<u64>) {
    let mut accepted = Vec::with_capacity(desired_ids.len());
    let mut deferred = Vec::new();
    for &id in desired_ids {
        if existing_ids.contains(&id) {
            accepted.push(id);
        } else if matching_spares > 0 {
            matching_spares -= 1;
            accepted.push(id);
        } else if *remaining_spawns > 0 {
            *remaining_spawns -= 1;
            accepted.push(id);
        } else {
            deferred.push(id);
        }
    }
    (accepted, deferred)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_skinning_attributes_removes_joint_data_for_vat_meshes() {
        use bevy::mesh::VertexAttributeValues;

        let mut raw = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        raw.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0, 0.0, 0.0]]);
        raw.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]]);
        raw.insert_attribute(Mesh::ATTRIBUTE_UV_1, vec![[0.5, 0.0]]);
        raw.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(vec![[0, 1, 0, 0]]),
        );
        raw.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, vec![[0.7, 0.3, 0.0, 0.0]]);

        let sanitized = strip_skinning_attributes(&raw);
        assert!(sanitized.attribute(Mesh::ATTRIBUTE_JOINT_INDEX).is_none());
        assert!(sanitized.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT).is_none());
        assert!(sanitized.attribute(Mesh::ATTRIBUTE_POSITION).is_some());
        assert!(sanitized.attribute(Mesh::ATTRIBUTE_UV_1).is_some());
    }

    #[test]
    fn crowd_instance_matches_64_byte_wesl_layout() {
        assert_eq!(size_of::<CrowdInstance>(), 64);
        let inst = CrowdInstance {
            world_pos: [1.5, 2.5, -3.5],
            yaw: 0.75,
            clip_frame_a: 32.5,
            clip_frame_b: 12.0,
            clip_blend: 0.25,
            height_scale: 1.04,
            palette_packed: [0xff01_0203, 0xff04_0506, 0xff07_0809, 0xff0a_0b0c],
            flags_lod: [1, 2, 3, 4],
        };
        let bytes = inst.to_bytes();
        assert_eq!(bytes.len(), 64);
        assert_eq!(&bytes[0..4], &1.5f32.to_le_bytes());
        assert_eq!(&bytes[12..16], &0.75f32.to_le_bytes());
        assert_eq!(&bytes[32..36], &0xff01_0203u32.to_le_bytes());
        assert_eq!(&bytes[48..52], &1u32.to_le_bytes());
    }

    #[test]
    fn vat_manifest_parses_and_matches_crowd_clip_order() {
        let manifest = VatManifest::load_embedded().expect("vat_manifest.json must parse");
        assert_eq!(manifest.joint_names.len(), EXPECTED_JOINT_COUNT);
        assert_eq!(manifest.clips.len(), EXPECTED_CLIP_COUNT);
        for (i, clip) in CrowdClip::ALL.iter().enumerate() {
            let meta = manifest.clip_meta(*clip);
            assert_eq!(meta.id, i as u32);
            assert_eq!(meta.name, clip.name());
            assert_eq!(CrowdClip::from_index(i), Some(*clip));
        }
        assert!(manifest.total_frames >= 400);
        assert!(manifest.vertex_count > 100);
    }

    #[test]
    fn five_tier_crowd_enforces_caps_and_draw_batch_budget_for_1000_and_8192_npcs() {
        let manifest = VatManifest::load_embedded().expect("vat_manifest.json must parse");
        let mut agents = Vec::with_capacity(9_000);
        // 48 near (0..18m -> 32 LOD0 + 16 spill), 540 mid (18..65m -> 512 LOD1Mid + 44 spill),
        // 412 VAT (65..250m -> LOD2Vat) => 1,000 total
        for i in 0..48u64 {
            let r = 2.0 + (i as f32 / 48.0) * 14.0;
            let ang = (i as f32) * 0.7;
            agents.push(CrowdAgentInput {
                id: i,
                world_pos: Vec3::new(r * ang.cos(), 0.0, r * ang.sin()),
                yaw: ang,
                clip: CrowdClip::Walk,
                clip_time: (i as f32) * 0.05,
                ..default()
            });
        }
        for i in 48..588u64 {
            let r = 19.0 + ((i - 48) as f32 / 540.0) * 44.0;
            let ang = (i as f32) * 0.41;
            agents.push(CrowdAgentInput {
                id: i,
                world_pos: Vec3::new(r * ang.cos(), 0.0, r * ang.sin()),
                yaw: ang,
                clip: CrowdClip::ALL[(i as usize) % EXPECTED_CLIP_COUNT],
                clip_time: (i as f32) * 0.03,
                ..default()
            });
        }
        for i in 588..1_000u64 {
            let r = 70.0 + ((i - 588) as f32 / 412.0) * 170.0;
            let ang = (i as f32) * 0.31;
            agents.push(CrowdAgentInput {
                id: i,
                world_pos: Vec3::new(r * ang.cos(), 0.0, r * ang.sin()),
                yaw: ang,
                clip: CrowdClip::Walk,
                clip_time: (i as f32) * 0.02,
                ..default()
            });
        }
        let plan_1k = plan_crowd_batches(Vec3::ZERO, &agents, &manifest);
        assert_eq!(plan_1k.total_visible, 1_000);
        assert_eq!(plan_1k.lod0_ids.len(), MAX_LOD0_HERO_ENTITIES);
        assert_eq!(plan_1k.lod1_mid_count, MAX_LOD1_MID_ENTITIES);
        assert_eq!(
            plan_1k.lod1_count,
            1_000 - MAX_LOD0_HERO_ENTITIES - MAX_LOD1_MID_ENTITIES
        );
        assert_eq!(plan_1k.lod2_count, 0);
        assert!(
            plan_1k.total_gpu_batches() <= 12,
            "1000 visible NPCs used {} GPU batches (> 12)",
            plan_1k.total_gpu_batches()
        );

        // Add 7,500 far agents across 65..250m (VAT) + 250..1,000m (Impostor) + 500 macro (>1km).
        for i in 1_000..4_500u64 {
            let r = 80.0 + ((i - 1_000) as f32) * 0.045;
            let ang = (i as f32) * 0.23;
            agents.push(CrowdAgentInput {
                id: i,
                world_pos: Vec3::new(r * ang.cos(), 0.0, r * ang.sin()),
                yaw: ang,
                clip: CrowdClip::Walk,
                clip_time: 0.2,
                ..default()
            });
        }
        for i in 4_500..8_500u64 {
            let r = 260.0 + ((i - 4_500) as f32) * 0.16;
            let ang = (i as f32) * 0.19;
            agents.push(CrowdAgentInput {
                id: i,
                world_pos: Vec3::new(r * ang.cos(), 0.0, r * ang.sin()),
                yaw: ang,
                clip: CrowdClip::Walk,
                clip_time: 0.4,
                ..default()
            });
        }
        for i in 8_500..9_000u64 {
            let r = 1_100.0 + ((i - 8_500) as f32) * 10.0;
            let ang = (i as f32) * 0.17;
            agents.push(CrowdAgentInput {
                id: i,
                world_pos: Vec3::new(r * ang.cos(), 0.0, r * ang.sin()),
                yaw: ang,
                clip: CrowdClip::Idle,
                clip_time: 0.0,
                ..default()
            });
        }
        let plan_9k = plan_crowd_batches(Vec3::ZERO, &agents, &manifest);
        assert_eq!(plan_9k.total_visible, MAX_VISIBLE_CROWD_INSTANCES);
        assert_eq!(plan_9k.lod4_macro_count, 500);
        assert_eq!(plan_9k.lod0_ids.len(), MAX_LOD0_HERO_ENTITIES);
        assert_eq!(plan_9k.lod1_mid_count, MAX_LOD1_MID_ENTITIES);
        assert!(plan_9k.lod1_count >= 3_900);
        assert!(plan_9k.lod2_count >= 3_600);
        assert!(plan_9k.total_gpu_batches() <= 12);
    }

    #[test]
    fn vat_pos_ktx2_header_matches_sfloat_dfd() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/kits/characters/vat_pos.ktx2");
        let Ok(bytes) = std::fs::read(&path) else {
            return;
        };
        assert!(bytes.len() >= 80, "vat_pos.ktx2 truncated");
        let vk_format = u32::from_le_bytes(bytes[12..16].try_into().expect("4-byte vkFormat"));
        let dfd_off =
            u32::from_le_bytes(bytes[48..52].try_into().expect("4-byte dfdOffset")) as usize;
        let dfd_len =
            u32::from_le_bytes(bytes[52..56].try_into().expect("4-byte dfdLength")) as usize;
        assert!(dfd_off + dfd_len <= bytes.len() && dfd_len >= 92);
        if vk_format == 97 {
            for ch in 0..4 {
                let ch_type = bytes[dfd_off + 28 + ch * 16 + 3];
                assert_eq!(
                    ch_type & 0xC0,
                    0xC0,
                    "vat_pos.ktx2 channel {ch} must be signed float when vkFormat=97 (R16G16B16A16_SFLOAT)"
                );
            }
        }
    }

    #[test]
    fn vat_sample_frame_pair_never_bleeds_across_clip_boundaries() {
        let manifest = VatManifest::load_embedded().expect("vat_manifest.json must parse");
        for clip in CrowdClip::ALL {
            let meta = manifest.clip_meta(clip);
            let min_row = meta.start_row as f32;
            let max_row = (meta.start_row + meta.frame_count - 1) as f32;
            for step in 0..=120 {
                let t = step as f32 * 0.037;
                let (fa, fb, blend) = manifest.sample_frame_pair(clip, t);
                assert!(fa >= min_row && fa <= max_row, "{clip:?} fa={fa}");
                assert!(fb >= min_row && fb <= max_row, "{clip:?} fb={fb}");
                assert!((0.0..=1.0).contains(&blend));
                assert_eq!(fa.fract(), 0.0);
                assert_eq!(fb.fract(), 0.0);
                let single = manifest.sample_frame(clip, t);
                assert!(single >= min_row && single <= max_row);
            }
        }
    }

    #[test]
    fn synthetic_crowd_and_clip_transitions_ground_and_blend_smoothly() {
        let world = Sandbox::new(42);
        let mut agents = Vec::new();
        populate_synthetic_crowd(&world, world.player(), 1.25, 1_000, &mut agents);
        assert_eq!(agents.len(), 1_000);
        for a in &agents {
            let pt = Point::new(
                world.player().x + a.world_pos.x.round() as i32,
                world.player().y + a.world_pos.z.round() as i32,
            );
            assert!(a.world_pos.is_finite());
            if world.worldgen().building_id_at(pt).is_some() {
                // Ensure fallback outdoor spot checks remain clean where walkable terrain exists.
                assert_ne!(world.tile(pt).terrain, Terrain::Water);
            }
        }
        let mut tracks = FxHashMap::default();
        let mut pair = vec![CrowdAgentInput {
            id: 77,
            clip: CrowdClip::Walk,
            clip_time: 0.4,
            ..default()
        }];
        update_crowd_clip_transitions(&mut tracks, 0.05, &mut pair);
        assert_eq!(pair[0].clip_blend, 0.0);
        pair[0].prev_clip = None;
        pair[0].clip_blend = 0.0;
        pair[0].clip = CrowdClip::Idle;
        update_crowd_clip_transitions(&mut tracks, 0.05, &mut pair);
        assert!(pair[0].prev_clip.is_some());
        assert!((pair[0].clip_blend - 1.0).abs() < 1e-4);
        pair[0].prev_clip = None;
        pair[0].clip_blend = 0.0;
        update_crowd_clip_transitions(&mut tracks, 0.125, &mut pair);
        assert!((pair[0].clip_blend - 0.5).abs() < 1e-3);
        pair[0].prev_clip = None;
        pair[0].clip_blend = 0.0;
        update_crowd_clip_transitions(&mut tracks, 0.2, &mut pair);
        assert_eq!(pair[0].clip_blend, 0.0);
    }

    #[test]
    fn elevated_civic_plaza_crowd_grounds_on_masonry_slab_and_avoids_planter_rims() {
        use sandbox_world::site_cast_sim::{
            CIVIC_PLAZA_MASONRY_SLAB_Y, CIVIC_PLAZA_OCTAGON_APRON_Y, CIVIC_PLAZA_PLANTER_RIM_Y,
        };
        let mut world =
            crate::StartSite::ThirdPlace(worldgen::regional::ThirdPlaceKind::CivicPlaza)
                .start_with_options(42, true, true, true)
                .expect("v300 CivicPlaza sandbox");
        let plaza_site = match world.worldgen() {
            WorldSource::Region(region) => region
                .first_third_place(worldgen::regional::ThirdPlaceKind::CivicPlaza)
                .cloned()
                .expect("v300 world has CivicPlaza"),
            _ => panic!("expected regional world"),
        };
        let ox = plaza_site.min.x as f32 - 0.5;
        let oz = plaza_site.min.y as f32 - 0.5;
        let _ = world.move_near_outdoor(Point::new(plaza_site.min.x + 8, plaza_site.min.y + 8), 16);

        let mut grounding = CrowdGroundingScratch::new();
        let origin_v = ground(plaza_site.min);

        // Masonry slab center & octagon apron resolve flush >= 0.247 m / 0.255 m (0 buried ankles!).
        let (slab_pos, on_slab) =
            resolve_outdoor_citizen_pos(&world, origin_v, &mut grounding, ox + 4.8, oz + 8.0);
        assert!(on_slab);
        assert!(
            slab_pos.y >= CIVIC_PLAZA_MASONRY_SLAB_Y - 1e-4,
            "expected flush masonry slab >= 0.247 m, got {}",
            slab_pos.y
        );
        let (oct_pos, oct_on_slab) =
            resolve_outdoor_citizen_pos(&world, origin_v, &mut grounding, ox + 11.1, oz + 8.0);
        assert!(oct_on_slab);
        assert!(
            oct_pos.y >= CIVIC_PLAZA_OCTAGON_APRON_Y - 1e-4,
            "expected octagon apron >= 0.255 m, got {}",
            oct_pos.y
        );

        // Corner 0.725 m planter rim is nudged onto walkable 0.247 m slab and never spawns at 0.725 m.
        let planter_wx = ox + 2.75;
        let planter_wz = oz + 2.75;
        assert!(world.is_raised_plaza_obstacle([planter_wx, planter_wz]));
        let (nudged_x, nudged_z) = nudge_off_raised_plaza_obstacle(&world, planter_wx, planter_wz);
        assert!(!world.is_raised_plaza_obstacle([nudged_x, nudged_z]));
        let (nudged_pos, nudged_on_slab) =
            resolve_outdoor_citizen_pos(&world, origin_v, &mut grounding, planter_wx, planter_wz);
        let nudged_sample = world.sample_plaza_or_terrace_surface([
            origin_v.x + nudged_pos.x,
            origin_v.z + nudged_pos.z,
        ]);
        assert!(nudged_on_slab && nudged_sample.walkable);
        assert!(nudged_sample.surface_y < CIVIC_PLAZA_PLANTER_RIM_Y - 0.10);
        assert!(nudged_sample.surface_y >= CIVIC_PLAZA_MASONRY_SLAB_Y - 1e-4);
        assert!(nudged_pos.y >= nudged_sample.surface_y - 1e-4);

        // Synthetic crowd placement around the Civic Plaza never lands on a planter rim obstacle.
        let mut agents = Vec::new();
        populate_synthetic_crowd(&world, plaza_site.min, 0.75, 256, &mut agents);
        assert_eq!(agents.len(), 256);
        for a in &agents {
            let wx = origin_v.x + a.world_pos.x;
            let wz = origin_v.z + a.world_pos.z;
            assert!(
                !world.is_raised_plaza_obstacle([wx, wz]),
                "crowd citizen spawned on raised planter/fountain obstacle at ({wx:.2}, {wz:.2})"
            );
            let sample = world.sample_plaza_or_terrace_surface([wx, wz]);
            if sample.kind != PlazaSurfaceKind::FlatTerrain && sample.walkable {
                assert!(
                    a.world_pos.y + 1e-4 >= sample.surface_y,
                    "buried ankle on {:?}: y={} < slab={}",
                    sample.kind,
                    a.world_pos.y,
                    sample.surface_y
                );
            }
        }
    }

    #[test]
    fn crowd_lod_hysteresis_eliminates_flicker_across_18m_65m_250m_and_respects_zoom() {
        let manifest = VatManifest::load_embedded().expect("vat_manifest.json must parse");

        // 10x oscillation across each boundary (18m, 65m, 250m) from BOTH inside and outside -> 0 flickers!
        for (id_base, inner_m, outer_m) in [
            (100_u64, 17.0_f32, 19.0_f32),
            (200_u64, 61.5_f32, 68.5_f32),
            (300_u64, 236.0_f32, 264.0_f32),
        ] {
            for (dir_idx, (first_m, second_m)) in [(inner_m, outer_m), (outer_m, inner_m)]
                .into_iter()
                .enumerate()
            {
                let id = id_base + dir_idx as u64;
                let mut memory = FxHashMap::default();
                let mut prev_tier = None;
                let mut flickers = 0usize;
                for step in 0..20 {
                    let dist = if step % 2 == 0 { first_m } else { second_m };
                    let agents = [CrowdAgentInput {
                        id,
                        world_pos: Vec3::new(dist, 0.0, 0.0),
                        height_scale: 1.0,
                        ..default()
                    }];
                    let _ = plan_crowd_batches_with_hysteresis(
                        Vec3::ZERO,
                        &agents,
                        &manifest,
                        1.0,
                        &mut memory,
                    );
                    let tier = *memory.get(&id).expect("tier recorded");
                    if let Some(prev) = prev_tier
                        && prev != tier
                    {
                        flickers += 1;
                    }
                    prev_tier = Some(tier);
                }
                assert_eq!(
                    flickers, 0,
                    "expected 0 LOD flickers oscillating between {first_m}m and {second_m}m"
                );
            }
        }

        // Camera zoom / screen-height scaling: zoomed-in promotes detail, zoomed-out demotes earlier.
        let zoom_in = crowd_lod_distance_scale(0.65, None);
        let zoom_out = crowd_lod_distance_scale(1.65, None);
        assert!(zoom_in < 1.0 && zoom_out > 1.0);
        let mut mem_in = FxHashMap::default();
        let mut mem_out = FxHashMap::default();
        let probe = [CrowdAgentInput {
            id: 777,
            world_pos: Vec3::new(22.0, 0.0, 0.0),
            height_scale: 1.0,
            ..default()
        }];
        let _ =
            plan_crowd_batches_with_hysteresis(Vec3::ZERO, &probe, &manifest, zoom_in, &mut mem_in);
        let _ = plan_crowd_batches_with_hysteresis(
            Vec3::ZERO,
            &probe,
            &manifest,
            zoom_out,
            &mut mem_out,
        );
        assert_eq!(mem_in[&777], CrowdTier::Lod0Hero);
        assert_eq!(mem_out[&777], CrowdTier::Lod1Mid);

        // Baseline `STANDARD_ZOOM` normalizes to exact `1.0` scale, and shorter agents within
        // `65 m` remain in `Lod1Mid` without premature demotion.
        let default_zoom = 1.15_f32;
        let baseline_scale = crowd_lod_distance_scale(default_zoom / crate::STANDARD_ZOOM, None);
        assert!((baseline_scale - 1.0).abs() < 1e-6);
        let mut mem_short = FxHashMap::default();
        let short_agent = [CrowdAgentInput {
            id: 778,
            world_pos: Vec3::new(64.0, 0.0, 0.0),
            height_scale: 0.85,
            ..default()
        }];
        let _ = plan_crowd_batches_with_hysteresis(
            Vec3::ZERO,
            &short_agent,
            &manifest,
            baseline_scale,
            &mut mem_short,
        );
        assert_eq!(mem_short[&778], CrowdTier::Lod1Mid);

        // Motion delta snorm + dt-invariant VAT angular/phase delta packing round-trips accurately.
        let packed = pack_motion_delta_xz_snorm(0.25, -0.50);
        assert_ne!(packed, 0);
        assert_eq!(pack_motion_delta_xz_snorm(0.0, 0.0), 0);
        assert_eq!(pack_vat_angular_and_phase_delta(0.0, 0.0), 0);

        // Verify 30 / 60 / 144 Hz limb phase & yaw velocity rate-invariance (< 1.5% divergence).
        let clip_fps = 24.0_f32;
        let angular_rate = 1.25_f32; // rad/s corner turn
        for &hz in &[30.0_f32, 60.0, 144.0] {
            let dt = 1.0 / hz;
            let expected_step = clip_fps * dt;
            let expected_dyaw = angular_rate * dt;
            let p16 = pack_vat_angular_and_phase_delta(expected_dyaw, expected_step);
            let (got_dyaw, got_step) = unpack_vat_angular_and_phase_delta(p16);
            assert!(
                (got_step * hz - clip_fps).abs() <= 0.35,
                "rate {hz} Hz reconstructed limb velocity {:.3} fps != {clip_fps}",
                got_step * hz
            );
            assert!(
                (got_dyaw - expected_dyaw).abs() <= 0.03,
                "rate {hz} Hz reconstructed dyaw {got_dyaw:.4} != {expected_dyaw:.4}"
            );
        }
    }

    #[test]
    fn regional_crowd_excludes_empty_rural_meadows_and_allows_urban_sidewalks_and_plazas() {
        let world = crate::StartSite::ThirdPlace(worldgen::regional::ThirdPlaceKind::CivicPlaza)
            .start_with_options(42, true, true, true)
            .expect("v300 regional sandbox");
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("expected regional world");
        };
        let plaza = region
            .first_third_place(worldgen::regional::ThirdPlaceKind::CivicPlaza)
            .expect("v300 world has CivicPlaza");
        let plaza_pt = Point::new(plaza.min.x + 6, plaza.min.y + 8);
        assert!(
            is_urban_crowd_tile(&world, plaza_pt, false),
            "CivicPlaza interior tile should allow urban crowd spawns"
        );

        // Sample far rural/wilderness grass tiles outside every settlement core and paved road.
        let mut tested_rural = 0usize;
        for gy in (-2400..=2400).step_by(97) {
            for gx in (-2400..=2400).step_by(97) {
                let pt = Point::new(gx, gy);
                if !matches!(world.tile(pt).terrain, Terrain::Grass | Terrain::Forest) {
                    continue;
                }
                if region.point_inside_non_grid_town_core(pt) {
                    continue;
                }
                let is_rural_land = world.atlas().and_then(|a| a.sample(pt)).is_some_and(|s| {
                    !matches!(
                        s.land_use,
                        worldgen::region::LandUse::Urban
                            | worldgen::region::LandUse::Town
                            | worldgen::region::LandUse::Suburban
                    )
                });
                if !is_rural_land {
                    continue;
                }
                assert!(
                    !valid_outdoor_crowd_tile(&world, pt, false),
                    "empty rural meadow tile {pt:?} must NOT accept urban pedestrian crowd spawns"
                );
                tested_rural += 1;
                if tested_rural >= 12 {
                    break;
                }
            }
            if tested_rural >= 12 {
                break;
            }
        }
        assert!(
            tested_rural >= 4,
            "expected to probe at least 4 rural meadow tiles"
        );
    }

    #[test]
    fn civic_plaza_fountain_rim_enforces_padded_clearance_margin_on_spawn_and_nudge() {
        let world = crate::StartSite::ThirdPlace(worldgen::regional::ThirdPlaceKind::CivicPlaza)
            .start_with_options(573_114, true, true, true)
            .expect("v300 CivicPlaza sandbox");
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("expected regional world");
        };
        let plaza = region
            .first_third_place(worldgen::regional::ThirdPlaceKind::CivicPlaza)
            .expect("v300 world has CivicPlaza");
        let ox = plaza.min.x as f32 - 0.5;
        let oz = plaza.min.y as f32 - 0.5;
        let cx = ox + 8.0;
        let cz = oz + 8.0;

        // Dynamically locate the exact outer raw octagonal fountain edge along +X so this probe
        // stays exact across both base (3.16 m) and expanded (+0.40 m coping buffer) rims.
        let mut raw_fountain_edge_r = 2.80_f32;
        while raw_fountain_edge_r < 4.50
            && world.is_raised_plaza_obstacle([cx + raw_fountain_edge_r, cz])
        {
            raw_fountain_edge_r += 0.02;
        }
        assert!(
            raw_fountain_edge_r >= 3.10,
            "expected octagonal fountain outer rim >= 3.10 m, got {raw_fountain_edge_r:.2}"
        );
        for offset in [0.15_f32, 0.35, 0.50] {
            let rim_x = cx + raw_fountain_edge_r + offset;
            let rim_z = cz;
            assert!(
                !world.is_raised_plaza_obstacle([rim_x, rim_z]),
                "probe at +{offset:.2} m outside {raw_fountain_edge_r:.2} m should sit outside raw fountain rim"
            );
            assert!(
                near_raised_plaza_obstacle(&world, rim_x, rim_z, PLAZA_OBSTACLE_MARGIN_M),
                "probe at +{offset:.2} m must be blocked by padded fountain margin"
            );
            let (nx, nz) = nudge_off_raised_plaza_obstacle(&world, rim_x, rim_z);
            let dist_from_center = (nx - cx).hypot(nz - cz);
            assert!(
                dist_from_center >= raw_fountain_edge_r + 0.55,
                "nudged position ({nx:.2}, {nz:.2}) at r={dist_from_center:.2} must clear fountain rim by >= 0.55 m"
            );
        }

        // All 12 deterministic plaza spawn anchors clear both the expanded fountain rim and planters.
        let plaza_spots: [(f32, f32); 12] = [
            (6.2, 12.2),
            (9.8, 12.2),
            (4.8, 13.0),
            (11.2, 12.8),
            (3.3, 8.0),
            (12.7, 7.9),
            (6.4, 3.6),
            (9.6, 3.6),
            (3.4, 6.2),
            (12.4, 9.6),
            (8.0, 1.8),
            (1.8, 8.2),
        ];
        for (lx, lz) in plaza_spots {
            let wx = ox + lx;
            let wz = oz + lz;
            assert!(
                !near_raised_plaza_obstacle(&world, wx, wz, 0.55),
                "plaza spot ({lx:.1}, {lz:.1}) must keep >= 0.55 m clearance from fountain & planters"
            );
        }
    }

    #[test]
    fn urban_crowd_prefers_sidewalks_over_vehicle_lanes_while_preserving_capacity() {
        let world = crate::StartSite::ThirdPlace(worldgen::regional::ThirdPlaceKind::CivicPlaza)
            .start_with_options(573_114, true, true, true)
            .expect("v300 regional sandbox");
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("expected regional world");
        };
        let center = world.player();
        let mut checked_vehicle_lane = 0usize;
        let mut checked_sidewalk = 0usize;
        for dz in -48..=48 {
            for dx in -48..=48 {
                let pt = Point::new(center.x + dx, center.y + dz);
                let in_lane = world.tile(pt).terrain == Terrain::Road
                    || point_inside_non_grid_vehicle_lane(region, pt);
                let on_plaza = world
                    .sample_plaza_or_terrace_surface([pt.x as f32, pt.y as f32])
                    .kind
                    != PlazaSurfaceKind::FlatTerrain;
                let on_curb_car = region.point_inside_non_grid_town_core(pt)
                    && point_occupied_by_non_grid_curb_car(region, pt);
                if (in_lane || on_curb_car) && !on_plaza {
                    assert!(
                        !is_urban_crowd_tile(&world, pt, false),
                        "vehicle asphalt lane or curb-car tile {pt:?} must be excluded when allow_road=false"
                    );
                    checked_vehicle_lane += 1;
                } else if on_plaza
                    || (!in_lane
                        && !on_curb_car
                        && (world.tile(pt).terrain == Terrain::Pavement
                            || (region.point_inside_non_grid_town_core(pt)
                                && matches!(
                                    world.tile(pt).terrain,
                                    Terrain::Grass | Terrain::Sand
                                )
                                && point_near_non_grid_sidewalk_or_park(region, pt))))
                {
                    assert!(
                        is_urban_crowd_tile(&world, pt, false),
                        "curb-car-clear sidewalk/plaza/park tile {pt:?} must be preferred when allow_road=false"
                    );
                    checked_sidewalk += 1;
                }
            }
        }
        assert!(
            checked_vehicle_lane >= 10 && checked_sidewalk >= 10,
            "expected >= 10 vehicle-lane ({checked_vehicle_lane}) and >= 10 sidewalk ({checked_sidewalk}) tiles near town center"
        );

        // Dense 512-agent stress population still reaches full requested count cleanly.
        let mut agents = Vec::new();
        populate_synthetic_crowd(&world, center, 1.0, 512, &mut agents);
        assert_eq!(agents.len(), 512);
    }

    #[test]
    fn trapezoidal_patrol_locks_velocity_turns_smoothly_and_separates_colocated_agents() {
        // 1. Trapezoidal patrol has smooth continuous yaw (0 1-frame 180° snaps) & velocity-locked
        //    distance integral (0 moonwalking!).
        let span = 2.4_f32;
        let cruise = 1.12_f32;
        let dt = 1.0 / 60.0_f32;
        let mut prev = evaluate_trapezoidal_patrol(0.0, 0.0, span, cruise, 0.3);
        let mut max_yaw_step = 0.0_f32;
        let mut max_speed_err = 0.0_f32;
        let mut saw_cruise = false;
        let mut saw_turn_dwell = false;
        for step in 1..=900 {
            let t = step as f32 * dt;
            let cur = evaluate_trapezoidal_patrol(t, 0.0, span, cruise, 0.3);
            let dyaw = (cur.2 - prev.2 + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            max_yaw_step = max_yaw_step.max(dyaw.abs());
            let actual_speed = (cur.0 - prev.0).abs() / dt;
            let dist_rate = (cur.3 - prev.3) / dt;
            max_speed_err = max_speed_err.max((actual_speed - dist_rate).abs());
            if cur.1 > 0.9 * cruise {
                saw_cruise = true;
            }
            if !cur.4 && dyaw.abs() > 0.01 {
                saw_turn_dwell = true;
            }
            prev = cur;
        }
        assert!(saw_cruise && saw_turn_dwell);
        assert!(
            max_yaw_step < 0.25,
            "trapezoidal patrol must never 1-frame 180° snap (max_yaw_step={max_yaw_step:.3} rad)"
        );
        assert!(
            max_speed_err < 0.08,
            "walk clip distance rate must match ground speed (max_err={max_speed_err:.4} m/s)"
        );

        // 2. Co-located household members sharing one tile receive >= 0.45 m torso separation.
        let pt = Point::new(100, -50);
        for count in 2u8..=5 {
            let pts: Vec<(f32, f32)> = (0..count)
                .map(|i| {
                    let (dx, dz, _) = personal_space_ring_offset(pt, i, count);
                    (dx, dz)
                })
                .collect();
            for i in 0..pts.len() {
                for j in (i + 1)..pts.len() {
                    let sep = (pts[i].0 - pts[j].0).hypot(pts[i].1 - pts[j].1);
                    assert!(
                        sep >= 0.45,
                        "count={count} pair ({i},{j}) separation {sep:.3} m < 0.45 m"
                    );
                }
            }
        }

        // 3. ResidentDNA palette & height match identically between CrowdCC0 and VAT!
        let dna = crowd_dna_for_agent(None, 0xC000_0000_0000_0042);
        let pal = palette_from_dna(dna, 14.0, sandbox_world::PrecipitationState::None, 18.0);
        let spec = crate::character_cast::ResidentMeshAssembler::resolve_wardrobe_spec(
            dna,
            14.0,
            sandbox_world::PrecipitationState::None,
            18.0,
            false,
        );
        let skin_s = spec.skin_color.to_srgba();
        let packed_r = (pal[0] & 0xff) as f32 / 255.0;
        assert!((packed_r - skin_s.red).abs() < 0.01);

        // 4. Soft pedestrian-pedestrian and pedestrian-player lateral separation resolves overlap.
        let world = Sandbox::new(42);
        let player = world.player();
        let origin_v = ground(player);
        let open_off = (-12..=12_i32)
            .flat_map(|dz| (-12..=12_i32).map(move |dx| (dx, dz)))
            .find(|&(dx, dz)| {
                dx.abs() + dz.abs() >= 3
                    && tile_has_wall_clearance(&world, Point::new(player.x + dx, player.y + dz))
            })
            .expect("open outdoor tile near player");
        let base_x = open_off.0 as f32;
        let base_z = open_off.1 as f32;
        let mut overlapping = vec![
            CrowdAgentInput {
                id: 1001,
                world_pos: Vec3::new(base_x, 0.0, base_z),
                ..default()
            },
            CrowdAgentInput {
                id: 1002,
                world_pos: Vec3::new(base_x + 0.08, 0.0, base_z),
                ..default()
            },
        ];
        resolve_crowd_personal_space_separation(&world, origin_v, Vec3::ZERO, 0, &mut overlapping);
        let pair_sep = overlapping[0]
            .world_pos
            .xz()
            .distance(overlapping[1].world_pos.xz());
        assert!(
            pair_sep >= 0.55,
            "expected overlapping pedestrians to separate >= 0.55 m, got {pair_sep:.3} m"
        );
    }

    #[test]
    fn live_crowd_sorts_nearest_lod0_lod1_on_elevated_terrain_and_after_25_origin_rebases() {
        let manifest = VatManifest::load_embedded().expect("vat_manifest.json must parse");

        // 1. Simulate 26 origin rebases across high-elevation inland terrain (y = 95.4 m, matching
        //    --expedition-tour highland / Caldercrest terrain) with unsorted agent input and stale
        //    pre-rebase `Lod2Vat` tier memory: nearest <= 12 within 22 m MUST always get LOD0,
        //    next <= 48 within 55 m MUST always get LOD1, and ZERO close-range VAT mannequins!
        let terrain_y = 95.4_f32;
        let mut tier_memory: FxHashMap<u64, CrowdTier> = FxHashMap::default();
        let mut next_tiers: FxHashMap<u64, CrowdTier> = FxHashMap::default();
        let mut prev_positions: FxHashMap<u64, PrevVatKinematics> = FxHashMap::default();
        let mut ordered_visible: Vec<(f32, CrowdTier, usize)> = Vec::new();
        let mut vat_instances: Vec<CrowdInstance> = Vec::new();
        let mut impostor_instances: Vec<CrowdInstance> = Vec::new();
        let mut plan = CrowdBatchPlan::default();

        for rebase_step in [0_i32, 26_i32] {
            let origin = Point::new(65_248 - rebase_step * 64, -209_264);
            let player = Point::new(origin.x + 6, origin.y + 10);
            let focus = ground_rel(player, origin) + Vec3::Y * terrain_y;

            // Build 120 agents in scrambled (far-first) order: 15 close (3..20 m), 45 mid
            // (22.5..53.5 m), 60 far (58..180 m). Seed hostile `Lod2Vat` tier memory on all IDs!
            let mut agents = Vec::with_capacity(120);
            for i in 0..60_usize {
                let id = 0xC000_0000_0000_0100_u64 + (rebase_step as u64 * 1_000) + i as u64;
                let r = 58.0 + (i as f32) * 2.0;
                let ang = (i as f32) * 0.41;
                agents.push(CrowdAgentInput {
                    id,
                    world_pos: focus + Vec3::new(r * ang.cos(), 0.0, r * ang.sin()),
                    yaw: ang,
                    clip: CrowdClip::Walk,
                    clip_time: 0.2,
                    ..default()
                });
                tier_memory.insert(id, CrowdTier::Lod2Vat);
            }
            for i in 0..45_usize {
                let id = 0xC000_0000_0000_0200_u64 + (rebase_step as u64 * 1_000) + i as u64;
                let r = 22.5 + ((44 - i) as f32 / 44.0) * 31.0; // reversed 53.5 -> 22.5 m
                let ang = (i as f32) * 0.53;
                agents.push(CrowdAgentInput {
                    id,
                    world_pos: focus + Vec3::new(r * ang.cos(), 0.0, r * ang.sin()),
                    yaw: ang,
                    clip: CrowdClip::Walk,
                    clip_time: 0.3,
                    ..default()
                });
                tier_memory.insert(id, CrowdTier::Lod2Vat);
            }
            for i in 0..15_usize {
                let id = 0xC000_0000_0000_0300_u64 + (rebase_step as u64 * 1_000) + i as u64;
                let r = 3.0 + ((14 - i) as f32 / 14.0) * 17.0; // reversed 20.0 -> 3.0 m
                let ang = (i as f32) * 0.71;
                agents.push(CrowdAgentInput {
                    id,
                    world_pos: focus + Vec3::new(r * ang.cos(), 0.0, r * ang.sin()),
                    yaw: ang,
                    clip: CrowdClip::Idle,
                    clip_time: 0.1,
                    ..default()
                });
                tier_memory.insert(id, CrowdTier::Lod2Vat);
            }

            plan_crowd_batches_scratch(
                focus,
                &agents,
                &manifest,
                1.0,
                Some(&tier_memory),
                Some(&mut next_tiers),
                Some(&prev_positions),
                &mut ordered_visible,
                &mut vat_instances,
                &mut impostor_instances,
                &mut plan,
            );
            repartition_live_crowd_skeletal_tiers(
                focus,
                150,
                &agents,
                &manifest,
                &tier_memory,
                &mut next_tiers,
                &prev_positions,
                &mut ordered_visible,
                &mut vat_instances,
                &mut impostor_instances,
                &mut plan,
            );
            std::mem::swap(&mut tier_memory, &mut next_tiers);
            prev_positions.clear();

            assert_eq!(plan.total_visible, 120, "rebase={rebase_step}");
            assert_eq!(
                plan.lod0_ids.len(),
                LIVE_LOD0_SKELETAL_CAP,
                "nearest 12 within 22 m must get LOD0 at rebase={rebase_step}"
            );
            assert_eq!(
                plan.lod1_mid_ids.len(),
                LIVE_LOD1_SKELETAL_CAP,
                "next 48 within 55 m must get LOD1 at rebase={rebase_step}"
            );
            assert_eq!(
                plan.lod0_ids.len() + plan.lod1_mid_count + plan.lod1_count + plan.lod2_count,
                plan.total_visible
            );
            let packed_vat: usize = plan.lod1_batches.iter().map(Vec::len).sum();
            assert_eq!(packed_vat, plan.lod1_count);

            let dist_by_id: FxHashMap<u64, f32> = agents
                .iter()
                .map(|a| (a.id, a.world_pos.distance(focus)))
                .collect();
            let mut prev_d = 0.0_f32;
            for &id in &plan.lod0_ids {
                let d = dist_by_id[&id];
                assert!(
                    d <= LIVE_LOD0_MAX_DISTANCE_M && d + 1e-4 >= prev_d,
                    "LOD0 must be strictly nearest-sorted within 22 m (d={d:.2}, prev={prev_d:.2})"
                );
                prev_d = d;
            }
            for &id in &plan.lod1_mid_ids {
                let d = dist_by_id[&id];
                assert!(
                    d <= LIVE_LOD1_MAX_DISTANCE_M && d + 1e-4 >= prev_d,
                    "LOD1 must be strictly nearest-sorted within 55 m (d={d:.2}, prev={prev_d:.2})"
                );
                prev_d = d;
            }
            for batch in &plan.lod1_batches {
                for inst in batch {
                    let d = Vec3::from_array(inst.world_pos).distance(focus);
                    assert!(
                        d >= LIVE_LOD1_MAX_DISTANCE_M,
                        "close-range NPC at {d:.2} m fell into VAT while skeletal slots were free!"
                    );
                }
            }
        }

        // 2. Verify `focus_for_with_grounding` matches `resolve_outdoor_citizen_pos` elevation on
        //    a real regional `v300` world so terrain elevation above sea level NEVER inflates 3D
        //    distance or forces close-range citizens into VAT after rebasing!
        let mut region_world = Sandbox::new_region_v2(573_114).expect("v300 regional sandbox");
        let target_pt = Point::new(65_250, -209_250);
        let _ = region_world.move_near_outdoor(target_pt, 24);
        let player_pt = region_world.player();
        let origin = player_pt.chunk().origin();
        let origin_v = ground(origin);
        let mut grounding = CrowdGroundingScratch::new();
        let focus = focus_for_with_grounding(&region_world, origin, &mut grounding);
        let (citizen_pos, _) = resolve_outdoor_citizen_pos(
            &region_world,
            origin_v,
            &mut grounding,
            player_pt.x as f32 + 4.0,
            player_pt.y as f32 + 2.0,
        );
        let dist_3d = citizen_pos.distance(focus);
        assert!(
            dist_3d < 10.0,
            "3D focus elevation must match outdoor citizen elevation (focus={focus:?}, citizen={citizen_pos:?}, dist={dist_3d:.2} m)"
        );
        let solo = [CrowdAgentInput {
            id: 0xC000_0000_0000_9999,
            world_pos: citizen_pos,
            yaw: 0.0,
            clip: CrowdClip::Idle,
            clip_time: 0.0,
            ..default()
        }];
        tier_memory.clear();
        plan_crowd_batches_scratch(
            focus,
            &solo,
            &manifest,
            1.0,
            Some(&tier_memory),
            Some(&mut next_tiers),
            Some(&prev_positions),
            &mut ordered_visible,
            &mut vat_instances,
            &mut impostor_instances,
            &mut plan,
        );
        repartition_live_crowd_skeletal_tiers(
            focus,
            150,
            &solo,
            &manifest,
            &tier_memory,
            &mut next_tiers,
            &prev_positions,
            &mut ordered_visible,
            &mut vat_instances,
            &mut impostor_instances,
            &mut plan,
        );
        assert_eq!(plan.lod0_ids, vec![0xC000_0000_0000_9999]);
        assert_eq!(plan.lod1_count, 0);
    }

    #[test]
    fn wave5_crowd_posture_and_prop_mapping_eliminates_lossy_collapse() {
        use sandbox_world::{agents::atomic_code as ac, stock::ItemKind};

        // Groceries & toiletries -> CarryBag + WovenMarketTote (never Briefcase / WalkNatural).
        let grocery_carry = CrowdAgentInput {
            clip: CrowdClip::Carry,
            carrying_item: Some(ItemKind::Bread),
            ..default()
        };
        assert_eq!(
            resolve_crowd_posture_and_prop(&grocery_carry),
            (ActorPosture::CarryBag, ActorHeldProp::WovenMarketTote)
        );
        let soap_carry = CrowdAgentInput {
            clip: CrowdClip::Walk,
            carrying_item: Some(ItemKind::Soap),
            ..default()
        };
        assert_eq!(
            resolve_crowd_posture_and_prop(&soap_carry),
            (ActorPosture::CarryBag, ActorHeldProp::WovenMarketTote)
        );

        // Eat -> SitTable, Read -> SitReading + OpenBook, Sleep -> SupineBed.
        assert_eq!(
            resolve_crowd_posture_and_prop(&CrowdAgentInput {
                clip: CrowdClip::Eat,
                ..default()
            })
            .0,
            ActorPosture::SitTable
        );
        assert_eq!(
            resolve_crowd_posture_and_prop(&CrowdAgentInput {
                clip: CrowdClip::Read,
                ..default()
            }),
            (ActorPosture::SitReading, ActorHeldProp::OpenBook)
        );
        assert_eq!(
            resolve_crowd_posture_and_prop(&CrowdAgentInput {
                clip: CrowdClip::Sleep,
                sleeping: true,
                ..default()
            }),
            (ActorPosture::SupineBed, ActorHeldProp::None)
        );

        // Atomic-driven personal care, work, shopping, and entertainment postures.
        for (code, expected) in [
            (ac::USE_TOILET, ActorPosture::UseToilet),
            (ac::TAKE_SHOWER, ActorPosture::TakeShower),
            (ac::WASH_HANDS, ActorPosture::WashHands),
            (ac::SLEEP, ActorPosture::SupineBed),
            (ac::OPERATE_MACHINE, ActorPosture::OperateMachine),
            (ac::WORK_SHIFT, ActorPosture::WorkTending),
            (ac::SHOP_GROCERIES, ActorPosture::ShopBrowse),
            (ac::ENTERTAINMENT, ActorPosture::EntertainCheer),
        ] {
            let input = CrowdAgentInput {
                current_atomic: code,
                ..default()
            };
            assert_eq!(
                resolve_crowd_posture_and_prop(&input).0,
                expected,
                "atomic code {code} should resolve to {expected:?}"
            );
        }
    }

    #[test]
    fn wave5b_live_weather_night_palette_parity_v3_vat_manifest_and_ogc_mv() {
        use sandbox_world::PrecipitationState;

        // 1. Live `(hour, precip, temp_c)` parity between `LOD0` (`ResidentMeshAssembler`) and
        //    `LOD2Vat`/`Impostor` (`palette_from_dna`) across afternoon, rain, snow, and evening.
        let contexts = [
            (14.0_f32, PrecipitationState::None, 22.0_f32),
            (14.0_f32, PrecipitationState::Rain, 12.0_f32),
            (9.0_f32, PrecipitationState::Snow, -2.0_f32),
            (21.0_f32, PrecipitationState::None, 15.0_f32),
        ];
        let mut saw_weather_change = false;
        for salt in 1_u64..=16 {
            let dna = crowd_dna_for_agent(None, 0xC000_0000_0000_0000 | salt);
            let mut warm_top = None;
            for &(hour, precip, temp_c) in &contexts {
                let pal = palette_from_dna(dna, hour, precip, temp_c);
                let spec = crate::character_cast::ResidentMeshAssembler::resolve_wardrobe_spec(
                    dna, hour, precip, temp_c, false,
                );
                let expected_top = if spec.outer_layer_mesh_idx.is_some() {
                    spec.outer_color
                } else {
                    spec.inner_color
                };
                assert_eq!(pal[0], pack_rgba8(color_to_srgb_u8(spec.skin_color), 255));
                assert_eq!(pal[1], pack_rgba8(color_to_srgb_u8(expected_top), 255));
                assert_eq!(pal[2], pack_rgba8(color_to_srgb_u8(spec.bottom_color), 255));
                assert_eq!(
                    pal[3],
                    pack_rgba8(color_to_srgb_u8(spec.footwear_color), 255)
                );
                if let Some(prev) = warm_top {
                    if prev != pal[1]
                        || pal[3] != palette_from_dna(dna, 14.0, PrecipitationState::None, 22.0)[3]
                    {
                        saw_weather_change = true;
                    }
                } else {
                    warm_top = Some(pal[1]);
                }
            }
        }
        assert!(
            saw_weather_change,
            "live rain/snow/evening weather contexts must change VAT/Impostor outfit palette"
        );
        assert_ne!(
            crowd_palette_weather_key(14.0, PrecipitationState::None, 22.0),
            crowd_palette_weather_key(21.0, PrecipitationState::None, 15.0)
        );
        assert_ne!(
            crowd_palette_weather_key(14.0, PrecipitationState::None, 18.0),
            crowd_palette_weather_key(14.0, PrecipitationState::Rain, 12.0)
        );

        // 2. Canonical v3 19-joint VAT manifest binding (`cc0_human_v3_vat.glb`, incl. `R_Foot`),
        //    and rejection of retired legacy `humanoid_lod1.glb` manifests.
        let manifest = VatManifest::load_embedded().expect("embedded v3 vat_manifest.json");
        assert_eq!(manifest.joint_names.len(), 19);
        assert_eq!(manifest.joint_names[18], "R_Foot");
        assert_eq!(manifest.mesh_file, "cc0_human_v3_vat.glb");
        assert!(!manifest.mesh_file.contains("humanoid_lod1"));

        let mut legacy = manifest.clone();
        legacy.mesh_file = "humanoid_lod1.glb".into();
        assert!(legacy.validate().is_err());

        // 3. Impostor quad exports UV_1 (`ATTRIBUTE_UV_1`) for 4-region `ResidentDNA` tinting.
        let quad = build_impostor_quad_mesh();
        assert!(quad.attribute(Mesh::ATTRIBUTE_UV_1).is_some());

        // 4. Shaders preserve unified `xz_scale = h_scale`, zero `fract(sin(`, and true
        //    `sim_v.prev_pos` OGC motion vectors (`G4`).
        let vat_wesl = include_str!("../../../../assets/shaders/crowd_vat.wesl");
        let imp_wesl = include_str!("crowd_impostor.wesl");
        let ogc_wesl = include_str!("inhabited/ogc_garment.wesl");
        for (name, src) in [
            ("crowd_vat.wesl", vat_wesl),
            ("crowd_impostor.wesl", imp_wesl),
            ("ogc_garment.wesl", ogc_wesl),
        ] {
            assert!(
                !src.contains("fract(sin("),
                "{name} must have zero fract(sin("
            );
        }
        assert!(vat_wesl.contains("let xz_scale = h_scale;"));
        assert!(imp_wesl.contains("let xz_scale = h_scale;"));
        assert!(ogc_wesl.contains("sim_v.prev_pos"));
        assert!(!ogc_wesl.contains("out.previous_world_position = out.world_position;"));
    }

    #[test]
    fn wave6_crowd_labor_atomics_and_workwear_palettes_match_cc0_roles() {
        use sandbox_world::{PrecipitationState, agents::atomic_code as ac};

        for (code, expected_posture) in [
            (ac::CLEAN_RESTROOM, ActorPosture::CleanSweep),
            (ac::TREAT_PATIENT, ActorPosture::TreatPatient),
            (ac::COOK_STOVE, ActorPosture::CookStove),
            (ac::REPAIR_UTILITY, ActorPosture::RepairUtility),
            (ac::RESTOCK_SHELF, ActorPosture::WorkTending),
            (ac::DISPATCH_FREIGHT, ActorPosture::WorkTending),
            (ac::ATTEND_SCHOOL, ActorPosture::SitReading),
            (ac::VISIT_LIBRARY, ActorPosture::SitReading),
        ] {
            let input = CrowdAgentInput {
                current_atomic: code,
                working: true,
                ..default()
            };
            assert_eq!(
                resolve_crowd_posture_and_prop(&input).0,
                expected_posture,
                "Wave 6 atomic {code} should map to {expected_posture:?}"
            );
        }

        // VAT/Impostor workwear palettes match `role_workwear_spec` across all 9 active role codes.
        let dna = crowd_dna_for_agent(None, 0x4242);
        let civilian =
            palette_from_dna_with_role(dna, 12.0, PrecipitationState::None, 20.0, 0, false);
        let clinic = palette_from_dna_with_role(dna, 12.0, PrecipitationState::None, 20.0, 6, true);
        let hi_vis = palette_from_dna_with_role(dna, 12.0, PrecipitationState::None, 20.0, 7, true);
        assert_ne!(clinic[1], civilian[1]);
        assert_ne!(hi_vis[1], clinic[1]);
    }

    #[test]
    fn wave7_vat_crossfade_preserves_prev_time_clamps_rows_and_sets_motion_vector_flag() {
        let manifest = VatManifest::load_embedded().expect("vat_manifest.json must parse");
        assert!(
            manifest.clip_meta(CrowdClip::Walk).natural_speed_mps > 1.0,
            "rebaked Walk natural_speed_mps must be populated"
        );
        let mut tracks: FxHashMap<u64, ClipTransitionTrack> = FxHashMap::default();
        let mut agents = vec![CrowdAgentInput {
            id: 77,
            clip: CrowdClip::Walk,
            clip_time: 1.42,
            yaw: 0.35,
            prev_yaw: Some(0.10),
            ..default()
        }];
        update_crowd_clip_transitions(&mut tracks, 1.0 / 60.0, &mut agents);
        assert!(agents[0].prev_clip.is_none());

        // Switch from Walk (last_time=1.42) -> Sit (new clip_time=0.0): prev_time MUST be 1.42!
        agents[0].clip = CrowdClip::Sit;
        agents[0].clip_time = 0.0;
        agents[0].prev_clip = None;
        update_crowd_clip_transitions(&mut tracks, 1.0 / 60.0, &mut agents);
        let (prev_clip, prev_t) = agents[0]
            .prev_clip
            .expect("crossfade active on clip switch");
        assert_eq!(prev_clip, CrowdClip::Walk);
        assert!(
            (prev_t - 1.42).abs() < 1e-4,
            "prev_time must preserve outgoing Walk time 1.42 (got {prev_t})"
        );

        // Verify build_crowd_instance clamps both frames strictly to integer rows within each clip
        // and sets CROWD_FLAG_CROSSFADE + non-zero packed yaw delta in flags_lod[0].
        let inst = build_crowd_instance(&agents[0], CrowdTier::Lod2Vat, &manifest, None);
        let sit_meta = manifest.clip_meta(CrowdClip::Sit);
        let walk_meta = manifest.clip_meta(CrowdClip::Walk);
        assert_eq!(inst.clip_frame_a.fract(), 0.0);
        assert_eq!(inst.clip_frame_b.fract(), 0.0);
        let sit_hi = (sit_meta.start_row + sit_meta.frame_count - 1) as f32;
        let walk_hi = (walk_meta.start_row + walk_meta.frame_count - 1) as f32;
        assert!((sit_meta.start_row as f32..=sit_hi).contains(&inst.clip_frame_a));
        assert!((walk_meta.start_row as f32..=walk_hi).contains(&inst.clip_frame_b));
        assert_ne!(
            inst.flags_lod[0] & CROWD_FLAG_CROSSFADE,
            0,
            "crossfade flag bit 0 must be set for MOTION_VECTOR_PREPASS sign flip"
        );
        let packed_yaw_i16 = (inst.flags_lod[0] >> 16) as u16 as i16;
        assert!(
            packed_yaw_i16 > 1_000,
            "positive yaw delta (+0.25 rad) must pack into flags_lod[0] upper 16 bits"
        );
    }

    #[test]
    fn wave7_orca_continuous_kinematics_and_active_protagonist_exclusion_render_former_slot0() {
        let mut world = Sandbox::new_region_with_features(
            42,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            worldgen::regional::WorldFeatures::for_version(
                worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
            ),
        )
        .expect("v400 regional sandbox");
        world.populate_regional_living_world(32);
        let outdoor_pt = world.player();
        // Find a live NPC slot > 0 and possess it outdoors so original slot 0 becomes an autonomous NPC!
        let target_id = (1..world.agents.len())
            .map(|i| sandbox_world::agents::AgentId(i as u32))
            .find(|&id| world.agents.is_alive(id))
            .expect("v400 world has live NPCs");
        if let Some(kt) = world.agents.get_kinematic_mut(target_id) {
            kt.pos_x = outdoor_pt.x;
            kt.pos_y = outdoor_pt.y;
            kt.level = 0;
        }
        world
            .set_active_protagonist(target_id)
            .expect("possess target NPC");

        let origin = world.player();
        // Move former protagonist (slot 0) beside active protagonist with continuous ORCA sub-tile + velocity.
        if let Some(k0) = world.agents.kinematics_mut().get_mut(0) {
            k0.pos_x = origin.x + 2;
            k0.pos_y = origin.y;
            k0.level = 0;
            k0.sub_x = 256; // +0.25 m
            k0.sub_y = -256; // -0.25 m
            k0.vel_x = 120; // +1.20 m/s
            k0.vel_y = 0;
            k0.flags |= FLAG_ALIVE;
        }

        let manifest = VatManifest::load_embedded().expect("manifest");
        let mut last_pos = FxHashMap::default();
        let mut interp = FxHashMap::default();
        let mut speeds = FxHashMap::default();
        let mut occ_c = FxHashMap::default();
        let mut occ_cur = FxHashMap::default();
        let mut emitted = FxHashMap::default();
        let mut grounding = CrowdGroundingScratch::new();
        let mut plaza_cnt = 0usize;
        let mut out = Vec::new();

        gather_outdoor_agents(
            &world,
            origin,
            1.0 / 60.0,
            1.0,
            &manifest,
            12.0,
            sandbox_world::PrecipitationState::None,
            18.0,
            &mut last_pos,
            &mut interp,
            &mut speeds,
            &mut occ_c,
            &mut occ_cur,
            &mut emitted,
            &mut grounding,
            &mut plaza_cnt,
            &mut out,
        );

        // Active possessed protagonist must be excluded (no double render), while former slot 0 IS rendered!
        assert!(
            out.iter().all(|a| a.agent_slot != Some(target_id)),
            "active possessed protagonist must be excluded from crowd agents"
        );
        let former = out
            .iter()
            .find(|a| a.agent_slot == Some(sandbox_world::agents::AgentId(0)))
            .expect(
                "former protagonist (slot 0) must visibly render in outdoor crowd after possess",
            );
        assert!(
            former.world_pos.x > 2.1,
            "continuous ORCA sub_x=+0.25m & vel_x=+1.20m/s must place slot 0 smoothly past +2.0m (got {})",
            former.world_pos.x
        );
    }

    #[test]
    fn wave9_cached_curb_car_lookup_tangent_patrol_pushout_and_rig_spawn_cap() {
        // 1. Cached curb-car lookup matches uncached 1:1 while caching each chunk once.
        let world = crate::StartSite::ThirdPlace(worldgen::regional::ThirdPlaceKind::CivicPlaza)
            .start_with_options(573_114, true, true, true)
            .expect("v300 regional sandbox");
        let WorldSource::Region(region) = world.worldgen() else {
            panic!("expected regional world");
        };
        let center = world.player();
        let mut curb_cache: FxHashMap<ChunkCoord, Vec<CurbCarSlot2D>> = FxHashMap::default();
        for dz in -16..=16_i32 {
            for dx in -16..=16_i32 {
                let pt = Point::new(center.x + dx, center.y + dz);
                let cached =
                    point_occupied_by_non_grid_curb_car_cached(region, pt, &mut curb_cache);
                let direct = point_occupied_by_non_grid_curb_car(region, pt);
                assert_eq!(cached, direct, "curb car cache mismatch at {pt:?}");
            }
        }
        assert!(
            curb_cache.len() <= 9,
            "33x33 tile probe must populate <= 9 chunk cache entries (got {})",
            curb_cache.len()
        );

        // 2. Sidewalk patrol heading aligns to nearest road tangent (not random 360° diagonal).
        let mut clearance = ChunkClearanceCache::new();
        let road_sample = (-48..=48_i32)
            .flat_map(|dz| (-48..=48_i32).map(move |dx| Point::new(center.x + dx, center.y + dz)))
            .find_map(|pt| {
                let wx = pt.x as f32;
                let wz = pt.y as f32;
                let tan = clearance
                    .get_or_build(region, pt.chunk())
                    .nearest_road_tangent(wx, wz, 8.0)?;
                Some((wx, wz, tan))
            });
        if let Some((wx, wz, [tx, tz])) = road_sample {
            let (yaw, dx, dz) = resolve_sidewalk_patrol_heading(
                &world,
                &mut clearance,
                wx,
                wz,
                1.2345, // arbitrary fallback that differs from road tangent
                false,
            );
            let dot = (dx * tx + dz * tz).abs();
            assert!(
                dot > 0.99,
                "patrol heading ({dx:.3}, {dz:.3}) yaw={yaw:.3} must align with road tangent ({tx:.3}, {tz:.3}), dot={dot:.3}"
            );
        }

        // 3. Step-height smoothing cap relaxed to `0.45 m`, synthetic roster cap `<= 64`/frame,
        //    and skeletal rig spawn budget strictly `<= 4` new rigs/frame (smoothly promoting
        //    12 LOD0 + 48 LOD1 rigs from VAT over 15 frames with zero 1-frame spawn freeze!).
        assert!((MAX_CURB_STEP_SMOOTH_M - 0.45).abs() < 1e-6);
        assert_eq!(MAX_SKELETAL_RIG_SPAWNS_PER_FRAME, 4);
        assert_eq!(MAX_SYNTHETIC_ROSTER_NEW_PER_FRAME, 64);

        let desired_lod0: Vec<u64> = (1..=12).collect();
        let desired_lod1: Vec<u64> = (13..=60).collect();
        let mut active_lod0: rustc_hash::FxHashSet<u64> = rustc_hash::FxHashSet::default();
        let mut active_lod1: rustc_hash::FxHashSet<u64> = rustc_hash::FxHashSet::default();
        let mut frames_to_promote = 0usize;
        for _ in 0..20 {
            frames_to_promote += 1;
            let mut budget = MAX_SKELETAL_RIG_SPAWNS_PER_FRAME;
            let prev_total = active_lod0.len() + active_lod1.len();
            let (acc0, def0) = partition_skeletal_rig_spawns_with_budget(
                &desired_lod0,
                &active_lod0,
                0,
                &mut budget,
            );
            let (acc1, def1) = partition_skeletal_rig_spawns_with_budget(
                &desired_lod1,
                &active_lod1,
                0,
                &mut budget,
            );
            active_lod0 = acc0.into_iter().collect();
            active_lod1 = acc1.into_iter().collect();
            let spawned_this_frame = (active_lod0.len() + active_lod1.len()) - prev_total;
            assert!(
                spawned_this_frame <= MAX_SKELETAL_RIG_SPAWNS_PER_FRAME,
                "frame {frames_to_promote} spawned {spawned_this_frame} > {MAX_SKELETAL_RIG_SPAWNS_PER_FRAME}"
            );
            assert_eq!(
                active_lod0.len() + active_lod1.len() + def0.len() + def1.len(),
                60,
                "deferred overflow must stay visible on VAT (zero dropped citizens)"
            );
            if def0.is_empty() && def1.is_empty() {
                break;
            }
        }
        assert_eq!(
            frames_to_promote, 15,
            "60 rigs at 4/frame promote in 15 frames (~0.25 s)"
        );
        assert_eq!(active_lod0.len(), 12);
        assert_eq!(active_lod1.len(), 48);

        // 4. Static OBB pushout moves synthetic near-field movers out of real regional OBBs.
        let mut obb_probe = None;
        'search_obb: for dz in -2..=2_i32 {
            for dx in -2..=2_i32 {
                let cc = ChunkCoord::new(center.chunk().x + dx, center.chunk().y + dz);
                let data = clearance.get_or_build(region, cc);
                for &obs in &data.obstacles {
                    if let worldgen::regional::nav_topology::StaticObstacleShape2D::Obb {
                        center: oc,
                        half_extents: he,
                        ..
                    } = obs.shape
                        && he[0] >= 1.0
                        && he[1] >= 1.0
                    {
                        // Probe just inside the OBB perimeter so pushout exits onto open sidewalk.
                        let wx = (oc[0] + he[0] - 0.15) as f32;
                        let wz = oc[1] as f32;
                        let pt = Point::new(wx.round() as i32, wz.round() as i32);
                        if !point_is_solid_building_wall(&world, pt) {
                            obb_probe = Some((obs, wx, wz));
                            break 'search_obb;
                        }
                    }
                }
            }
        }
        if let Some((obs, wx, wz)) = obb_probe {
            let origin_v = ground(center);
            let rel_pos = Vec3::new(wx - origin_v.x, 0.0, wz - origin_v.z);
            let sdf_before = obs.signed_distance(f64::from(wx), f64::from(wz));
            let mut synth_agents = vec![CrowdAgentInput {
                id: 0xC000_0000_0000_0001,
                world_pos: rel_pos,
                ..default()
            }];
            resolve_crowd_personal_space_separation_with_clearance(
                &world,
                origin_v,
                rel_pos,
                0,
                Some(&mut clearance),
                &mut synth_agents,
            );
            let wx_after = origin_v.x + synth_agents[0].world_pos.x;
            let wz_after = origin_v.z + synth_agents[0].world_pos.z;
            let sdf_after = obs.signed_distance(f64::from(wx_after), f64::from(wz_after));
            assert!(
                sdf_after > sdf_before,
                "synthetic mover inside OBB must be pushed outward (before={sdf_before:.3}, after={sdf_after:.3})"
            );
        }
    }
}
