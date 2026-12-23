//! `CharGen-ECS v2.0` Unified 5-Tier Crowd Pyramid (`v48`–`v52`):
//! - `Lod0Hero` (`0..=18 m`, cap `32`): `72`-joint CC0 rig + 42 morphs + WGPU OGC cloth/hair.
//! - `Lod1Mid` (`18..=65 m`, cap `512`): `38`-joint CC0 rig + 6 soma morphs.
//! - `Lod2Vat` (`65..=250 m`, plus LOD0/LOD1 overflow, up to `8,000`): GPU-instanced `crowd_vat.wesl`
//!   over `64 B` `CrowdInstance` `ShaderBuffer` (`18`-joint `humanoid_lod1.glb` + `16` stride-locked clips).
//! - `Lod3Impostor` (`250..=1,000 m`): GPU-instanced 8-angle `billboard_impostor.ktx2` quads.
//! - `Lod4Macro` (`1..=240 km`): zero-render SoA ECS in `sandbox_world::tiers` with seamless promotion/demotion.
//! - Hard visible cap `MAX_VISIBLE_CROWD_INSTANCES = 8_192`, `CROWD_VAT_BATCH_CAPACITY = 4_096`.
#![warn(clippy::unwrap_used)]

use std::mem::size_of;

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
    resident_dna::ResidentDNA,
    site_cast_sim::{
        ActorHeldProp, ActorPosture, CIVIC_PLAZA_MASONRY_SLAB_Y, CrowdGroundingScratch,
        PlazaSurfaceKind,
    },
};
use serde::Deserialize;
use worldgen::{ChunkCoord, Point, Terrain, furnishing::InteriorUse};

use super::{FLOOR, PAVEMENT_HEIGHT, ground, inhabited};
use crate::Expedition;

pub const MAX_LOD0_HERO_ENTITIES: usize = 32;
pub const MAX_LOD1_MID_ENTITIES: usize = 512;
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
pub const EXPECTED_JOINT_COUNT: usize = 18;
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

pub fn palette_from_dna(dna: ResidentDNA) -> [u32; 4] {
    let melanin = f32::from(dna.skin_melanin_red[0]) / 255.0;
    let redness = f32::from(dna.skin_melanin_red[1]) / 255.0;
    let skin = [
        (236.0 - melanin * 145.0 + redness * 12.0).clamp(48.0, 240.0) as u8,
        (194.0 - melanin * 128.0).clamp(36.0, 212.0) as u8,
        (164.0 - melanin * 116.0).clamp(28.0, 188.0) as u8,
    ];
    let pal_rgb = |slot_idx: usize| -> [u8; 3] {
        let idx = dna.fabric_palettes[slot_idx];
        let r = 52 + ((idx.wrapping_mul(53) + 17) % 150);
        let g = 54 + ((idx.wrapping_mul(97) + 29) % 146);
        let b = 58 + ((idx.wrapping_mul(131) + 41) % 146);
        [r, g, b]
    };
    [
        pack_rgba8(skin, 255),
        pack_rgba8(pal_rgb(0), 255),
        pack_rgba8(pal_rgb(1), 255),
        pack_rgba8(pal_rgb(3), 255),
    ]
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
        }
    }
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
) -> (u32, u32) {
    let Some(prev) = prev_kin else {
        return (lod_u32 & 0xff, 0u32);
    };
    let delta = agent.world_pos - prev.world_pos;
    if !delta.is_finite() || delta.length_squared() > 16.0 {
        // Teleport / cut: zero motion vector for this single frame.
        return (lod_u32 & 0xff, 0u32);
    }
    let motion_xz = pack_motion_delta_xz_snorm(delta.x, delta.z);
    let delta_yaw = shortest_yaw_delta_rad(prev.yaw, agent.yaw);
    let clip_step = if prev.clip == agent.clip && agent.prev_clip.is_none() {
        let meta = manifest.clip_meta(agent.clip);
        let dt_clip = (agent.clip_time - prev.clip_time).max(0.0);
        (dt_clip * meta.fps).clamp(0.0, 2.0)
    } else {
        0.0
    };
    let kin16 = u32::from(pack_vat_angular_and_phase_delta(delta_yaw, clip_step));
    ((lod_u32 & 0xff) | (kin16 << 16), motion_xz)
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
        let (frame_a, frame_b, blend) = if let Some((prev_clip, prev_t)) = agent.prev_clip {
            (
                manifest.sample_frame(agent.clip, agent.clip_time),
                manifest.sample_frame(prev_clip, prev_t),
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
        let (lod_and_kin_packed, motion_packed) = encode_prev_vat_motion_words(
            agent,
            lod_u32,
            manifest,
            prev_kinematics.and_then(|m| m.get(&agent.id)),
        );
        let inst = CrowdInstance {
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
                agent.flags,
                lod_and_kin_packed,
                (agent.id & 0xffff_ffff) as u32,
                motion_packed,
            ],
        };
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
    dir_cos: f32,
    dir_sin: f32,
    base_yaw: f32,
    speed: f32,
    patrol_span_m: f32,
    base_y: f32,
    on_elevated_slab: bool,
    clip_walk: CrowdClip,
    clip_idle: CrowdClip,
    phase_offset: f32,
    height_scale: f32,
    palette_packed: [u32; 4],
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
    clip_transitions: FxHashMap<u64, ClipTransitionTrack>,
    tile_cache_key: (u64, Point, u64),
    tile_valid_cache: FxHashMap<(Point, bool), bool>,
    synthetic_roster_key: (u64, Point, u64, usize),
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
            clip_transitions: FxHashMap::default(),
            tile_cache_key: (0, Point::new(i32::MIN, i32::MIN), 0),
            tile_valid_cache: FxHashMap::default(),
            synthetic_roster_key: (0, Point::new(i32::MIN, i32::MIN), 0, 0),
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
            pso_prewarmed: false,
        }
    }
}

impl CrowdState {
    fn ensure_assets(&mut self, server: &AssetServer, meshes: &mut Assets<Mesh>) -> &CrowdAssets {
        if self.assets.is_none() {
            let lod1_raw_mesh = server.load(
                GltfAssetLabel::Primitive {
                    mesh: 0,
                    primitive: 0,
                }
                .from_asset(format!("kits/characters/{}", self.manifest.mesh_file)),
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
            let vat_pos_tex = load_vat_tex(&self.manifest.vat_pos_file, vat_sampler.clone());
            let vat_nrm_tex = load_vat_tex(&self.manifest.vat_nrm_file, vat_sampler);
            let impostor_file = self.manifest.billboard_file.clone();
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
            let quad_mesh = meshes.add(build_impostor_quad_mesh());
            let bmin = self.manifest.bbox_min;
            let bmax = self.manifest.bbox_max;
            let vc = self.manifest.vertex_count as f32;
            let tf = self.manifest.total_frames as f32;
            self.assets = Some(CrowdAssets {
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
            });
        }
        let assets = self.assets.as_mut().expect("crowd assets initialized");
        if assets.lod1_vat_mesh.is_none()
            && let Some(raw) = meshes.get(&assets.lod1_raw_mesh)
        {
            // Strip glTF joint attributes so Bevy specializes `CrowdVatMaterial` with
            // `model_only_mesh_bind_group` rather than `skinned_mesh_layout` (VAT batches
            // deform on the GPU without a `SkinnedMesh` component).
            let sanitized = strip_skinning_attributes(raw);
            assets.lod1_vat_mesh = Some(meshes.add(sanitized));
        }
        self.assets.as_ref().expect("crowd assets initialized")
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
/// (central octagonal fountain coping, corner planters, and border parapets).
pub(crate) const PLAZA_OBSTACLE_MARGIN_M: f32 = 0.60;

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
            prev_clip: agent.clip,
            prev_time: agent.clip_time,
            blend_rem: 0.0,
        });
        if track.current_clip != agent.clip {
            track.prev_clip = track.current_clip;
            track.prev_time = agent.clip_time;
            track.current_clip = agent.clip;
            track.blend_rem = BLEND_DURATION;
        } else if track.blend_rem > 0.0 {
            track.blend_rem = (track.blend_rem - dt).max(0.0);
            track.prev_time += dt;
        }
        if track.blend_rem > 0.0 && agent.prev_clip.is_none() {
            agent.prev_clip = Some((track.prev_clip, track.prev_time));
            agent.clip_blend = (track.blend_rem / BLEND_DURATION).clamp(0.0, 1.0);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn gather_outdoor_agents(
    world: &Sandbox,
    origin: Point,
    clip_clock: f32,
    last_positions: &mut FxHashMap<u64, Vec3>,
    emitted_ids: &mut FxHashMap<u64, ()>,
    grounding: &mut CrowdGroundingScratch,
    plaza_grounded_count: &mut usize,
    out: &mut Vec<CrowdAgentInput>,
) {
    let WorldSource::Region(region) = world.worldgen() else {
        return;
    };
    let origin_v = ground(origin);
    let focus_v = ground(world.player()) - origin_v;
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
            let yaw = (-commuter.forward[0]).atan2(-commuter.forward[1]);
            let clip = match commuter.activity {
                sandbox_world::BusCommuterActivity::Walking => CrowdClip::Walk,
                _ => CrowdClip::Idle,
            };
            last_positions.insert(commuter.id, pos);
            out.push(CrowdAgentInput {
                id: commuter.id,
                world_pos: pos,
                yaw,
                clip,
                clip_time: clip_clock + (commuter.id & 31) as f32 * 0.13,
                prev_clip: None,
                clip_blend: 0.0,
                height_scale: 0.94 + ((commuter.id >> 20) & 15) as f32 * 0.006,
                palette_packed: palette_from_appearance(commuter.id, InteriorUse::Domestic),
                flags: 0,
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
            let yaw = (-traveler.forward[0]).atan2(-traveler.forward[1]);
            let clip = match traveler.activity {
                sandbox_world::AirportLinkTravelerActivity::Aboard => CrowdClip::Sit,
                sandbox_world::AirportLinkTravelerActivity::Walking
                | sandbox_world::AirportLinkTravelerActivity::Boarding
                | sandbox_world::AirportLinkTravelerActivity::Alighting => CrowdClip::Walk,
                _ => CrowdClip::Idle,
            };
            last_positions.insert(traveler.id, pos);
            out.push(CrowdAgentInput {
                id: traveler.id,
                world_pos: pos,
                yaw,
                clip,
                clip_time: clip_clock + (traveler.id & 31) as f32 * 0.13,
                prev_clip: None,
                clip_blend: 0.0,
                height_scale: 0.94 + ((traveler.id >> 20) & 15) as f32 * 0.006,
                palette_packed: palette_from_appearance(traveler.id, InteriorUse::Domestic),
                flags: 0,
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
                    emitted_ids.insert(npc.id, ());
                    out.push(CrowdAgentInput {
                        id: npc.id,
                        world_pos: pos,
                        yaw,
                        clip,
                        clip_time: clip_clock + (npc.appearance & 31) as f32 * 0.11,
                        prev_clip: None,
                        clip_blend: 0.0,
                        height_scale: 0.94 + ((npc.appearance >> 20) & 15) as f32 * 0.006,
                        palette_packed: palette_from_appearance(npc.appearance, npc.interior_use),
                        flags: 0,
                    });
                }
            }
        }
    }

    // Zero-alloc SoA AgentStore bridge for distant outdoor/tier-1/tier-2 agents (`LOD1..LOD4`).
    if !world.agents.is_empty() {
        let player = world.player();
        let lod0_dist_sq = i64::from(LOD0_MAX_DISTANCE_M as i32).pow(2);
        let max_dist_i64 = i64::from((LOD3_MAX_DISTANCE_M as i32) + 32).pow(2);
        for (slot_idx, (k, w)) in world
            .agents
            .kinematics()
            .iter()
            .zip(world.agents.warm().iter())
            .enumerate()
            .skip(1)
        {
            if (k.flags & sandbox_world::agents::FLAG_ALIVE) == 0 || k.level != 0 {
                continue;
            }
            if w.stable_id == 0 || emitted_ids.contains_key(&w.stable_id) {
                continue;
            }
            let dx = i64::from(k.pos_x) - i64::from(player.x);
            let dy = i64::from(k.pos_y) - i64::from(player.y);
            let d2 = dx * dx + dy * dy;
            if (d2 <= lod0_dist_sq && active_building.is_some()) || d2 > max_dist_i64 {
                continue;
            }
            let pt = Point::new(k.pos_x, k.pos_y);
            let pos = if world.tile(pt).terrain == Terrain::Floor {
                let local = ground(pt) - origin_v;
                Vec3::new(local.x, FLOOR, local.z)
            } else {
                let w_pt = ground(pt);
                let (p, on_slab) =
                    resolve_outdoor_citizen_pos(world, origin_v, grounding, w_pt.x, w_pt.z);
                if on_slab {
                    *plaza_grounded_count += 1;
                }
                p
            };
            let yaw = std::f32::consts::PI - std::f32::consts::FRAC_PI_2 * f32::from(k.facing);
            let seated = (k.flags & sandbox_world::agents::FLAG_SEATED) != 0;
            let carrying = w.carrying != sandbox_world::agents::AgentWarm::CARRY_NONE;
            let activity = match k.activity {
                0 => Activity::Walking,
                1 => Activity::Working,
                2 => Activity::Eating,
                3 => Activity::Resting,
                4 => Activity::Waiting,
                _ => Activity::Browsing,
            };
            let clip = CrowdClip::from_activity(activity, carrying, seated);
            let dna = world
                .agents
                .dna_or_derive(sandbox_world::agents::AgentId(slot_idx as u32))
                .unwrap_or_else(|| {
                    ResidentDNA::from_stable_id(
                        w.stable_id,
                        w.age_years,
                        sandbox_world::inhabitants::Temperament::Steady,
                    )
                });
            out.push(CrowdAgentInput {
                id: w.stable_id,
                world_pos: pos,
                yaw,
                clip,
                clip_time: clip_clock + (w.stable_id & 31) as f32 * 0.11,
                prev_clip: None,
                clip_blend: 0.0,
                height_scale: (dna.height_meters() / 1.718).clamp(0.75, 1.15),
                palette_packed: palette_from_dna(dna),
                flags: 0,
            });
        }
    }
}

pub fn focus_for(expedition: &Expedition) -> Vec3 {
    ground(expedition.world.player()) - ground(expedition.render_origin)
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

#[inline]
fn point_to_segment_dist_sq_2d(px: f64, pz: f64, ax: f64, az: f64, bx: f64, bz: f64) -> f64 {
    let vx = bx - ax;
    let vz = bz - az;
    let l2 = vx * vx + vz * vz;
    let t = if l2 > 1e-6 {
        (((px - ax) * vx + (pz - az) * vz) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = px - (ax + vx * t);
    let dz = pz - (az + vz * t);
    dx * dx + dz * dz
}

/// Returns `true` when `pt` sits inside the motorized asphalt carriageway of a non-grid town road
/// or cubic-spline ribbon (excluding pedestrian `RoadTier::Alley` and the outer sidewalk bands
/// beyond `half_width_m()`).
pub(crate) fn point_inside_non_grid_vehicle_lane(
    region: &worldgen::regional::RegionalWorld,
    pt: Point,
) -> bool {
    let rf = region.features();
    if !rf.non_grid_towns && !rf.pcg_v2 {
        return false;
    }
    let px = f64::from(pt.x);
    let pz = f64::from(pt.y);
    let coord = pt.chunk();
    if rf.non_grid_towns {
        for edge in region.non_grid_road_edges_in_chunk(coord) {
            if edge.tier == worldgen::regional::RoadTier::Alley {
                continue;
            }
            let hw = f64::from(edge.tier.half_width_m());
            let lim2 = hw * hw;
            if edge.points.windows(2).any(|seg| {
                point_to_segment_dist_sq_2d(px, pz, seg[0][0], seg[0][1], seg[1][0], seg[1][1])
                    < lim2
            }) {
                return true;
            }
        }
    }
    if rf.pcg_v2 {
        for ribbon in region.spline_road_ribbons_in_chunk(coord) {
            if ribbon.tier == worldgen::regional::RoadTier::Alley {
                continue;
            }
            if ribbon.samples.windows(2).any(|w| {
                let hw = f64::from(w[0].half_width_m.max(w[1].half_width_m));
                point_to_segment_dist_sq_2d(
                    px,
                    pz,
                    w[0].pos[0],
                    w[0].pos[2],
                    w[1].pos[0],
                    w[1].pos[2],
                ) < hw * hw
            }) {
                return true;
            }
        }
    }
    false
}

fn road_tile_is_curb_adjacent(world: &Sandbox, pt: Point) -> bool {
    [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .into_iter()
        .any(|(dx, dz)| {
            let nb = Point::new(pt.x + dx, pt.y + dz);
            matches!(world.tile(nb).terrain, Terrain::Pavement | Terrain::Bridge)
                || world
                    .sample_plaza_or_terrace_surface([nb.x as f32, nb.y as f32])
                    .kind
                    != PlazaSurfaceKind::FlatTerrain
        })
}

/// Restrict regional urban crowd spawns to actual settlement sidewalks, plazas, bridges,
/// streets, and immediate urban frontage — NEVER empty rural/wilderness grass or forest meadows,
/// and strongly preferring sidewalks/plazas over motorized vehicle asphalt lanes.
pub(crate) fn is_urban_crowd_tile(world: &Sandbox, pt: Point, allow_road: bool) -> bool {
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
    let t = world.tile(pt).terrain;
    if matches!(t, Terrain::Pavement | Terrain::Bridge) {
        return true;
    }
    if t == Terrain::Road {
        return allow_road;
    }
    if region.point_inside_non_grid_town_core(pt) {
        return matches!(
            t,
            Terrain::Grass | Terrain::Sand | Terrain::Pavement | Terrain::Bridge
        );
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
    let tile = world.tile(pt);
    let t = tile.terrain;
    let ground_clear = world.player_level() != 0 || world.is_walkable(pt);
    let blocked_by_building = world.effective_building_id_at(pt).is_some()
        || matches!(world.worldgen(), WorldSource::Region(region)
            if region.point_blocked_by_non_grid_building(pt, world.pinned_legacy_building()));
    !blocked_by_building
        && tile.feature.is_none()
        && !matches!(t, Terrain::Water | Terrain::Floor)
        && is_urban_crowd_tile(world, pt, allow_road)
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
    for allow_road in [false, true] {
        for ring in 1..=10_i32 {
            let step_ang = patrol_ang + (ring as f32) * 0.27;
            for dr in [0.0_f32, -2.5, 2.5, -5.5, 5.5] {
                let r = (radius + dr).max(3.5);
                let wx = player.x as f32 + r * step_ang.cos();
                let wz = player.y as f32 + r * step_ang.sin();
                let pt = Point::new(wx.round() as i32, wz.round() as i32);
                if chunk_ok(pt)
                    && valid_outdoor_crowd_tile(world, pt, allow_road)
                    && !near_raised_plaza_obstacle(world, wx, wz, PLAZA_OBSTACLE_MARGIN_M)
                {
                    return Some((wx, wz, pt, !allow_road));
                }
            }
        }
    }
    if in_loaded.is_none() {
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
    populate_synthetic_crowd_bounded(
        world,
        origin,
        clip_clock,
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
        CrowdClip::Wave,
    ];

    let max_attempts = if bounds_xz.is_some() {
        (needed * 10).clamp(1_024, 48_000)
    } else {
        needed
    };
    let mut is_valid = |pt: Point, allow_road: bool| -> bool {
        if let Some(cache) = tile_cache.as_deref_mut() {
            if let Some(&ok) = cache.get(&(pt, allow_road)) {
                return ok;
            }
            let ok = valid_outdoor_crowd_tile(world, pt, allow_road);
            if cache.len() < 65_536 {
                cache.insert((pt, allow_road), ok);
            }
            ok
        } else {
            valid_outdoor_crowd_tile(world, pt, allow_road)
        }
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
                    (player.x as f32 + r * base_ang.cos()).clamp(min_x, max_x),
                    (player.y as f32 + r * base_ang.sin()).clamp(min_z, max_z),
                )
            } else {
                (min_x + ux * (max_x - min_x), min_z + uz * (max_z - min_z))
            };
            let drift = clip_clock * speed * 0.45;
            let wx = (cand_x + drift * base_ang.cos()).clamp(min_x, max_x);
            let wz = (cand_z + drift * base_ang.sin()).clamp(min_z, max_z);
            let pt = Point::new(wx.round() as i32, wz.round() as i32);
            let allow_road = attempt >= (max_attempts * 82) / 100;
            let road_curb_ok = attempt >= (max_attempts * 93) / 100
                || world.tile(pt).terrain != Terrain::Road
                || road_tile_is_curb_adjacent(world, pt);
            if !in_loaded.is_none_or(|f| f(pt))
                || !is_valid(pt, allow_road)
                || !road_curb_ok
                || near_raised_plaza_obstacle(world, wx, wz, PLAZA_OBSTACLE_MARGIN_M)
            {
                continue;
            }
            let mut lx = wx - pt.x as f32;
            let mut lz = wz - pt.y as f32;
            if lx > 0.24 && !is_valid(Point::new(pt.x + 1, pt.y), allow_road) {
                lx = 0.24;
            } else if lx < -0.24 && !is_valid(Point::new(pt.x - 1, pt.y), allow_road) {
                lx = -0.24;
            }
            if lz > 0.24 && !is_valid(Point::new(pt.x, pt.y + 1), allow_road) {
                lz = 0.24;
            } else if lz < -0.24 && !is_valid(Point::new(pt.x, pt.y - 1), allow_road) {
                lz = -0.24;
            }
            (
                pt.x as f32 + lx,
                pt.y as f32 + lz,
                pt,
                !allow_road,
                base_ang,
            )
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
        out.push(CrowdAgentInput {
            id,
            world_pos: pos,
            yaw,
            clip,
            clip_time: clip_clock + ((h >> 24) & 63) as f32 * 0.09,
            prev_clip: None,
            clip_blend: 0.0,
            height_scale: 0.93 + ((h >> 20) & 15) as f32 * 0.008,
            palette_packed: palette_from_appearance(h ^ id, InteriorUse::Domestic),
            flags: 0,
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

#[allow(clippy::too_many_arguments)]
fn rebuild_synthetic_crowd_roster(
    world: &Sandbox,
    needed: usize,
    max_new_this_frame: usize,
    reset_all: bool,
    bounds_xz: (f32, f32, f32, f32),
    in_loaded: &dyn Fn(Point) -> bool,
    tile_cache: &mut FxHashMap<(Point, bool), bool>,
    grounding: &mut CrowdGroundingScratch,
    fast_path_store: &mut AgentStore,
    roster: &mut Vec<SyntheticCrowdAnchor>,
) {
    if reset_all || needed == 0 {
        roster.clear();
        *fast_path_store = AgentStore::new();
        if needed == 0 {
            return;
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
            return;
        }
    }
    roster.reserve(needed.saturating_sub(roster.len()));
    let mut existing_ids: FxHashMap<u64, ()> =
        FxHashMap::with_capacity_and_hasher(roster.len(), Default::default());
    for s in roster.iter() {
        existing_ids.insert(s.id, ());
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
        CrowdClip::Wave,
    ];
    let missing = (needed - roster.len()).min(max_new_this_frame.max(1));
    let max_attempts = (missing * 10).clamp(1_024, 36_000);
    let attempt_salt = (roster.len() as u64).wrapping_mul(0x517C_C1B7_2722_0A95);
    let mut is_valid = |pt: Point, allow_road: bool| -> bool {
        if let Some(&ok) = tile_cache.get(&(pt, allow_road)) {
            return ok;
        }
        let ok = valid_outdoor_crowd_tile(world, pt, allow_road);
        if tile_cache.len() < 131_072 {
            tile_cache.insert((pt, allow_road), ok);
        }
        ok
    };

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
        // 0.247 m masonry quadrants, 0.255 m octagonal fountain apron, and 0.145/0.225 m steps,
        // keeping `>= 0.78 m` horizontal clearance outside the `r = 2.86 m` fountain rim and
        // `>= 0.87 m` outside every corner planter and perimeter parapet.
        let plaza_spots: [(f32, f32, f32, f32); 12] = [
            (6.1, 11.2, 0.25, 0.0),
            (9.9, 11.1, -0.32, 0.0),
            (5.0, 10.2, 0.48, 0.88),
            (11.0, 10.1, -0.45, 0.0),
            (4.3, 8.0, 0.72, 0.0),
            (11.7, 7.9, 1.52, 0.86),
            (6.0, 4.8, 0.35, 0.0),
            (10.0, 4.7, 0.05, 0.90),
            (5.1, 5.6, 0.55, 0.0),
            (10.9, 5.7, -0.52, 0.0),
            (8.0, 1.8, 0.12, 0.84),
            (1.6, 8.2, 1.18, 0.0),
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
            let (dir_sin, dir_cos) = yaw_p.sin_cos();
            let mut patrol_span_m = 0.0_f32;
            if spd_p > 0.0 {
                for step in 1..=2_i32 {
                    let d = step as f32 * 0.65;
                    let fx = wx + d * dir_cos;
                    let fz = wz + d * dir_sin;
                    let bx = wx - d * dir_cos;
                    let bz = wz - d * dir_sin;
                    if !near_raised_plaza_obstacle(world, fx, fz, PLAZA_OBSTACLE_MARGIN_M)
                        && !near_raised_plaza_obstacle(world, bx, bz, PLAZA_OBSTACLE_MARGIN_M)
                        && world.sample_plaza_or_terrace_surface([fx, fz]).walkable
                        && world.sample_plaza_or_terrace_surface([bx, bz]).walkable
                    {
                        patrol_span_m = d;
                    } else {
                        break;
                    }
                }
            }
            let speed = if patrol_span_m >= 0.65 { spd_p } else { 0.0 };
            let h = splitmix64(seed ^ ((k as u64 + 17) * 0x9E37_79B9_7F4A_7C15));
            existing_ids.insert(id, ());
            added_now += 1;
            roster.push(SyntheticCrowdAnchor {
                id,
                anchor_wx: wx,
                anchor_wz: wz,
                dir_cos,
                dir_sin,
                base_yaw: yaw_p,
                speed,
                patrol_span_m,
                base_y,
                on_elevated_slab: true,
                clip_walk: CrowdClip::Walk,
                clip_idle: clips[3 + (k % 5)],
                phase_offset: (k as f32) * 0.47,
                height_scale: 0.95 + (k % 5) as f32 * 0.014,
                palette_packed: palette_from_appearance(h ^ id, InteriorUse::Domestic),
            });
        }
    }
    for attempt in 0..max_attempts {
        if added_now >= missing || roster.len() >= needed {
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
        let pt = Point::new(cand_x.round() as i32, cand_z.round() as i32);
        let allow_road = attempt >= (max_attempts * 82) / 100;
        let road_curb_ok = attempt >= (max_attempts * 93) / 100
            || world.tile(pt).terrain != Terrain::Road
            || road_tile_is_curb_adjacent(world, pt);
        let require_wall_gap = attempt < (max_attempts * 3) / 4;
        if !in_loaded(pt)
            || !is_valid(pt, allow_road)
            || !road_curb_ok
            || (require_wall_gap && !tile_has_wall_clearance(world, pt))
            || near_raised_plaza_obstacle(world, cand_x, cand_z, PLAZA_OBSTACLE_MARGIN_M)
        {
            continue;
        }
        let mut lx = cand_x - pt.x as f32;
        let mut lz = cand_z - pt.y as f32;
        if lx > 0.20
            && (!is_valid(Point::new(pt.x + 1, pt.y), allow_road)
                || point_is_solid_building_wall(world, Point::new(pt.x + 1, pt.y)))
        {
            lx = -0.15;
        } else if lx < -0.20
            && (!is_valid(Point::new(pt.x - 1, pt.y), allow_road)
                || point_is_solid_building_wall(world, Point::new(pt.x - 1, pt.y)))
        {
            lx = 0.15;
        }
        if lz > 0.20
            && (!is_valid(Point::new(pt.x, pt.y + 1), allow_road)
                || point_is_solid_building_wall(world, Point::new(pt.x, pt.y + 1)))
        {
            lz = -0.15;
        } else if lz < -0.20
            && (!is_valid(Point::new(pt.x, pt.y - 1), allow_road)
                || point_is_solid_building_wall(world, Point::new(pt.x, pt.y - 1)))
        {
            lz = 0.15;
        }
        let anchor_wx = pt.x as f32 + lx;
        let anchor_wz = pt.y as f32 + lz;
        // Enforce natural sidewalk personal space (>= 1.50 m near buildings/foreground) so
        // pedestrians spread cleanly down streets instead of mobbing against shop exterior walls.
        let min_sep_sq = if roster.len() < 160 {
            2.25_f32
        } else {
            1.44_f32
        };
        if roster.iter().any(|other| {
            let dx = other.anchor_wx - anchor_wx;
            let dz = other.anchor_wz - anchor_wz;
            dx * dx + dz * dz < min_sep_sq
        }) {
            continue;
        }
        let (dir_sin, dir_cos) = base_ang.sin_cos();

        let can_walk = !allow_road;
        let raw_speed = if i % 4 == 3 || !can_walk {
            0.0
        } else {
            0.95 + ((h >> 8) & 15) as f32 * 0.03
        };
        let mut patrol_span_m = 0.0_f32;
        if raw_speed > 0.0 {
            for step in 1..=4_i32 {
                let d = step as f32 * 0.85;
                let fx = anchor_wx + d * dir_cos;
                let fz = anchor_wz + d * dir_sin;
                let bx = anchor_wx - d * dir_cos;
                let bz = anchor_wz - d * dir_sin;
                let fpt = Point::new(fx.round() as i32, fz.round() as i32);
                let bpt = Point::new(bx.round() as i32, bz.round() as i32);
                if in_loaded(fpt)
                    && in_loaded(bpt)
                    && is_valid(fpt, false)
                    && is_valid(bpt, false)
                    && tile_has_wall_clearance(world, fpt)
                    && tile_has_wall_clearance(world, bpt)
                    && !near_raised_plaza_obstacle(world, fx, fz, PLAZA_OBSTACLE_MARGIN_M)
                    && !near_raised_plaza_obstacle(world, bx, bz, PLAZA_OBSTACLE_MARGIN_M)
                {
                    patrol_span_m = d;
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
        let (mut base_y, walkable, anchor_plaza_kind) =
            resolve_plaza_aware_surface_y(world, grounding, anchor_wx, anchor_wz);
        if !walkable {
            base_y = base_y.max(CIVIC_PLAZA_MASONRY_SLAB_Y);
        }
        let on_elevated_slab = anchor_plaza_kind != PlazaSurfaceKind::FlatTerrain;

        if fast_path_store.len() < needed.min(4_096) {
            let gx = anchor_wx.round() as i32;
            let gz = anchor_wz.round() as i32;
            let _ = fast_path_store.spawn(
                AgentKinematic {
                    pos_x: gx,
                    pos_y: gz,
                    goal_x: gx + (dir_cos * 6.0).round() as i32,
                    goal_y: gz + (dir_sin * 6.0).round() as i32,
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

        existing_ids.insert(id, ());
        next_slot_num += 1;
        added_now += 1;
        roster.push(SyntheticCrowdAnchor {
            id,
            anchor_wx,
            anchor_wz,
            dir_cos,
            dir_sin,
            base_yaw: base_ang,
            speed,
            patrol_span_m,
            base_y,
            on_elevated_slab,
            clip_walk: clips[(h >> 16) as usize % 3],
            clip_idle: clips[3 + ((h >> 12) as usize % 5)],
            phase_offset: ((h >> 24) & 63) as f32 * 0.09,
            height_scale: 0.93 + ((h >> 20) & 15) as f32 * 0.008,
            palette_packed: palette_from_appearance(h ^ id, InteriorUse::Domestic),
        });
    }
}

fn evaluate_cached_synthetic_crowd(
    world: &Sandbox,
    origin_v: Vec3,
    clip_clock: f32,
    roster: &[SyntheticCrowdAnchor],
    grounding: &mut CrowdGroundingScratch,
    plaza_grounded_count: &mut usize,
    out: &mut Vec<CrowdAgentInput>,
) {
    let has_plazas_or_relief = matches!(
        world.worldgen(),
        WorldSource::Region(r)
            if r.features().pcg_v2
                || r.features().urban_planning_v1
                || r.features().modular_variants_v1
    );
    for s in roster {
        if s.speed > 0.0 && s.patrol_span_m >= 0.65 {
            let phase = (clip_clock * s.speed * 0.45 / s.patrol_span_m) + s.phase_offset;
            let (sin_p, cos_p) = phase.sin_cos();
            let travel = sin_p * s.patrol_span_m;
            let mut wx = s.anchor_wx + travel * s.dir_cos;
            let mut wz = s.anchor_wz + travel * s.dir_sin;
            let cur_pt = Point::new(wx.round() as i32, wz.round() as i32);
            if point_is_solid_building_wall(world, cur_pt)
                || near_raised_plaza_obstacle(world, wx, wz, PLAZA_OBSTACLE_MARGIN_M)
                || (!s.on_elevated_slab && !is_urban_crowd_tile(world, cur_pt, false))
            {
                wx = s.anchor_wx;
                wz = s.anchor_wz;
            }
            let y = if !has_plazas_or_relief {
                s.base_y
            } else {
                let plaza = world.sample_plaza_or_terrace_surface([wx, wz]);
                if !plaza.walkable {
                    wx = s.anchor_wx;
                    wz = s.anchor_wz;
                    s.base_y
                } else if plaza.kind != PlazaSurfaceKind::FlatTerrain {
                    *plaza_grounded_count += 1;
                    let ty = grounding.sample_cached_terrain_y(world, wx, wz);
                    (ty + PAVEMENT_HEIGHT).max(plaza.surface_y)
                } else {
                    let ty = grounding.sample_cached_terrain_y(world, wx, wz);
                    ty + PAVEMENT_HEIGHT
                }
            };
            let yaw = if cos_p >= 0.0 {
                s.base_yaw
            } else {
                s.base_yaw + std::f32::consts::PI
            };
            let clip = if cos_p.abs() < 0.12 {
                s.clip_idle
            } else {
                s.clip_walk
            };
            out.push(CrowdAgentInput {
                id: s.id,
                world_pos: Vec3::new(wx - origin_v.x, y, wz - origin_v.z),
                yaw,
                clip,
                clip_time: clip_clock + s.phase_offset,
                prev_clip: None,
                clip_blend: 0.0,
                height_scale: s.height_scale,
                palette_packed: s.palette_packed,
                flags: 0,
            });
        } else {
            if s.on_elevated_slab {
                *plaza_grounded_count += 1;
            }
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
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sync(
    mut commands: Commands,
    expedition: Res<Expedition>,
    time: Res<Time>,
    server: Res<AssetServer>,
    cast_assets: Option<Res<crate::character_cast::CharacterCastAssets>>,
    (mut meshes, mut buffers, mut vat_materials, mut impostor_materials): (
        ResMut<Assets<Mesh>>,
        ResMut<Assets<ShaderBuffer>>,
        ResMut<Assets<CrowdVatMaterial>>,
        ResMut<Assets<CrowdImpostorMaterial>>,
    ),
    mut sim_actors: Query<(&mut crate::character_cast::SimCastActor, &mut Transform)>,
    mut transforms: Query<&mut Transform, Without<crate::character_cast::SimCastActor>>,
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
    let lod_distance_scale =
        crowd_lod_distance_scale(expedition.zoom / crate::STANDARD_ZOOM, fov_rad);
    let world = &expedition.world;
    let origin = expedition.render_origin;
    let origin_v = ground(origin);
    let focus = ground(world.player()) - origin_v;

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
        state.grounding_scratch.clear();
    }

    let mut plaza_grounded_count = 0_usize;
    let mut tier0_fast_path_us = 0_u64;

    {
        let CrowdState {
            agents_scratch,
            last_outdoor_positions,
            emitted_ids_scratch,
            grounding_scratch,
            tile_valid_cache,
            synthetic_roster_key,
            synthetic_roster,
            fast_path,
            fast_path_store,
            clip_transitions,
            ..
        } = &mut *state;

        agents_scratch.clear();
        let wanted_cap = feed.agents.len() + target_n.max(64);
        if agents_scratch.capacity() < wanted_cap {
            agents_scratch.reserve(wanted_cap - agents_scratch.capacity());
        }
        agents_scratch.extend_from_slice(&feed.agents);
        let feed_len = agents_scratch.len();

        gather_outdoor_agents(
            world,
            origin,
            clip_clock,
            last_outdoor_positions,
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
                    let streaming_complete = expedition.views.len() >= world.resident().len();
                    let max_new = if streaming_complete { 2_048 } else { 384 };
                    rebuild_synthetic_crowd_roster(
                        world,
                        needed_synth,
                        max_new,
                        reset_all,
                        bounds,
                        &in_loaded_chunk,
                        tile_valid_cache,
                        grounding_scratch,
                        fast_path_store,
                        synthetic_roster,
                    );
                    // On rural/wilderness chunks with zero valid urban tiles, stop retrying until
                    // streamed chunks change so rural exploration incurs 0 steady-state spawn cost.
                    if synthetic_roster.len() <= prev_len && synthetic_roster.len() < needed_synth {
                        synthetic_roster_key.3 = usize::MAX;
                    }
                }
                let t0_fp = std::time::Instant::now();
                let _ = fast_path.step_tier0_frame(fast_path_store, target_n);
                tier0_fast_path_us = t0_fp.elapsed().as_micros() as u64;
                evaluate_cached_synthetic_crowd(
                    world,
                    origin_v,
                    clip_clock,
                    synthetic_roster,
                    grounding_scratch,
                    &mut plaza_grounded_count,
                    agents_scratch,
                );
            } else {
                populate_synthetic_crowd_bounded(
                    world,
                    origin,
                    clip_clock,
                    target_n,
                    None,
                    None,
                    None,
                    grounding_scratch,
                    agents_scratch,
                );
            }
        }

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
        std::mem::swap(lod_tier_memory, lod_tier_next_scratch);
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

    // Render LOD0 (`0..=18 m`, cap 32, 72-joint CC0) and LOD1Mid (`18..=65 m`, cap 512, 38-joint CC0)
    // using `ResidentDNA` + `CharacterCastAssets` — ZERO `LegacyClerkBody` capsule meshes!
    let clip_to_posture = |clip: CrowdClip| -> ActorPosture {
        match clip {
            CrowdClip::Walk | CrowdClip::Carry => ActorPosture::WalkNatural,
            CrowdClip::Run | CrowdClip::Sport => ActorPosture::StrutBrisk,
            CrowdClip::Sit => ActorPosture::SitTable,
            CrowdClip::Work => ActorPosture::WorkTending,
            CrowdClip::Talk | CrowdClip::Sing => ActorPosture::ConverseNatural,
            CrowdClip::Wave => ActorPosture::WarmWave,
            CrowdClip::Idle
            | CrowdClip::Read
            | CrowdClip::Sleep
            | CrowdClip::Eat
            | CrowdClip::Limp
            | CrowdClip::Handheld
            | CrowdClip::Dance => ActorPosture::IdleRelaxed,
        }
    };

    {
        let CrowdState {
            agents_scratch,
            manifest,
            plan_scratch,
            prev_vat_positions,
            vat_instances_scratch,
            lod0_heroes,
            lod1_mid_rigs,
            ..
        } = &mut *state;
        let mut agent_by_id: FxHashMap<u64, &CrowdAgentInput> =
            FxHashMap::with_capacity_and_hasher(agents_scratch.len(), Default::default());
        for a in agents_scratch.iter() {
            agent_by_id.insert(a.id, a);
        }

        // At dense crowd counts (`--crowd >= 1000`), keep all close/foreground citizens (`<= 32 m`
        // and at least the closest 160 `LOD1Mid` citizens) on real 38-joint Sculpted CC0 `v3.2`
        // rigs, promoting only distant (`> 32 m`) outer mid-range citizens into prepass-free GPU
        // `CrowdVatMaterial` batches (`<= 12` draws) while keeping `telemetry.lod1_mid_count` exact.
        let active_lod1_skeletal_cap = if target_n >= 1_000 {
            let min_skeletal = 160.min(plan_scratch.lod1_mid_ids.len());
            let mut cutoff = min_skeletal;
            while cutoff < plan_scratch.lod1_mid_ids.len() {
                let id = plan_scratch.lod1_mid_ids[cutoff];
                if agent_by_id
                    .get(&id)
                    .is_some_and(|a| a.world_pos.distance_squared(focus) <= 32.0 * 32.0)
                {
                    cutoff += 1;
                } else {
                    break;
                }
            }
            cutoff
        } else {
            plan_scratch.lod1_mid_ids.len()
        };
        if active_lod1_skeletal_cap < plan_scratch.lod1_mid_ids.len() {
            for &promoted_id in &plan_scratch.lod1_mid_ids[active_lod1_skeletal_cap..] {
                if let Some(&agent) = agent_by_id.get(&promoted_id) {
                    let (frame_a, frame_b, blend) =
                        if let Some((prev_clip, prev_t)) = agent.prev_clip {
                            (
                                manifest.sample_frame(agent.clip, agent.clip_time),
                                manifest.sample_frame(prev_clip, prev_t),
                                agent.clip_blend.clamp(0.0, 1.0),
                            )
                        } else {
                            manifest.sample_frame_pair(agent.clip, agent.clip_time)
                        };
                    let (lod_and_kin_packed, motion_packed) = encode_prev_vat_motion_words(
                        agent,
                        1,
                        manifest,
                        prev_vat_positions.get(&agent.id),
                    );
                    vat_instances_scratch.push(CrowdInstance {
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
                            agent.flags,
                            lod_and_kin_packed,
                            (agent.id & 0xffff_ffff) as u32,
                            motion_packed,
                        ],
                    });
                }
            }
            plan_scratch.lod1_batches.clear();
            for chunk in vat_instances_scratch.chunks(CROWD_VAT_BATCH_CAPACITY) {
                plan_scratch.lod1_batches.push(chunk.to_vec());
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

        let sync_rig_tier =
            |commands: &mut Commands,
             ids: &[u64],
             slots: &mut Vec<(u64, Entity)>,
             is_lod0: bool,
             sim_actors: &mut Query<(&mut crate::character_cast::SimCastActor, &mut Transform)>,
             transforms: &mut Query<
                &mut Transform,
                Without<crate::character_cast::SimCastActor>,
            >| {
                let desired: Vec<&CrowdAgentInput> = ids
                    .iter()
                    .filter_map(|id| agent_by_id.get(id).copied())
                    .filter(|a| a.id >= 0xC000_0000_0000_0000 || a.id < 0x8000_0000_0000_0000)
                    .collect();

                // Hybrid zero-despawn pool: match existing entities by stable `agent.id` first so
                // walking citizens keep their exact DNA/wardrobe, then reuse unmatched pooled
                // entities in place rather than despawning/spawning 50-entity glTF scenes per frame!
                let mut existing_by_id: FxHashMap<u64, Entity> =
                    FxHashMap::with_capacity_and_hasher(slots.len(), Default::default());
                for (id, ent) in slots.drain(..) {
                    existing_by_id.insert(id, ent);
                }

                let mut pending_unmatched: Vec<&CrowdAgentInput> = Vec::new();
                for &agent in &desired {
                    if let Some(ent) = existing_by_id.remove(&agent.id) {
                        let posture = clip_to_posture(agent.clip);
                        let speed_mps = if posture.is_locomotion() { 1.18 } else { 0.0 };
                        if let Ok((mut actor, mut tf)) = sim_actors.get_mut(ent) {
                            crate::character_cast::update_crowd_cc0_actor(
                                &mut actor,
                                &mut tf,
                                agent.world_pos,
                                agent.yaw,
                                posture,
                                speed_mps,
                                ActorHeldProp::None,
                            );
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
                    let posture = clip_to_posture(agent.clip);
                    let speed_mps = if posture.is_locomotion() { 1.18 } else { 0.0 };
                    if let Some(ent) = spare_pool.pop() {
                        if let Ok((mut actor, mut tf)) = sim_actors.get_mut(ent) {
                            crate::character_cast::update_crowd_cc0_actor(
                                &mut actor,
                                &mut tf,
                                agent.world_pos,
                                agent.yaw,
                                posture,
                                speed_mps,
                                ActorHeldProp::None,
                            );
                        } else if let Ok(mut tf) = transforms.get_mut(ent) {
                            tf.translation = agent.world_pos;
                            tf.rotation = Quat::from_rotation_y(agent.yaw);
                        }
                        slots.push((agent.id, ent));
                    } else {
                        let mixed_seed = splitmix64(agent.id.wrapping_mul(0x9E37_79B9_7F4A_7C15));
                        let dna = ResidentDNA::from_stable_id(
                            mixed_seed,
                            (20 + (mixed_seed % 52)) as u8,
                            sandbox_world::inhabitants::Temperament::Steady,
                        );
                        let ent = if let Some(ref ca) = cast_assets {
                            crate::character_cast::spawn_crowd_cc0_actor(
                                commands,
                                ca,
                                agent.id,
                                dna,
                                is_lod0,
                                agent.world_pos,
                                agent.yaw,
                                posture,
                                agent.clip_time,
                            )
                        } else {
                            commands
                                .spawn((
                                    Transform::from_translation(agent.world_pos)
                                        .with_rotation(Quat::from_rotation_y(agent.yaw)),
                                    Visibility::Inherited,
                                ))
                                .id()
                        };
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
            &mut sim_actors,
            &mut transforms,
        );
        sync_rig_tier(
            &mut commands,
            &plan_scratch.lod1_mid_ids[..active_lod1_skeletal_cap],
            lod1_mid_rigs,
            false,
            &mut sim_actors,
            &mut transforms,
        );
    }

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

    state.ensure_assets(&server, &mut meshes);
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

        // Points 0.15 m..0.50 m outside the r = 2.86 m octagonal fountain rim must be flagged
        // by `near_raised_plaza_obstacle` and nudged out to >= 0.55 m beyond the rim.
        for offset in [0.15_f32, 0.35, 0.50] {
            let rim_x = cx + 2.86 + offset;
            let rim_z = cz;
            assert!(
                !world.is_raised_plaza_obstacle([rim_x, rim_z]),
                "probe at +{offset:.2} m should sit outside raw fountain rim"
            );
            assert!(
                near_raised_plaza_obstacle(&world, rim_x, rim_z, PLAZA_OBSTACLE_MARGIN_M),
                "probe at +{offset:.2} m must be blocked by 0.60 m padded fountain margin"
            );
            let (nx, nz) = nudge_off_raised_plaza_obstacle(&world, rim_x, rim_z);
            let dist_from_center = (nx - cx).hypot(nz - cz);
            assert!(
                dist_from_center >= 2.86 + 0.55,
                "nudged position ({nx:.2}, {nz:.2}) at r={dist_from_center:.2} must clear fountain rim by >= 0.55 m"
            );
        }

        // All 12 deterministic plaza spawn anchors clear both the fountain rim and corner planters.
        let plaza_spots: [(f32, f32); 12] = [
            (6.1, 11.2),
            (9.9, 11.1),
            (5.0, 10.2),
            (11.0, 10.1),
            (4.3, 8.0),
            (11.7, 7.9),
            (6.0, 4.8),
            (10.0, 4.7),
            (5.1, 5.6),
            (10.9, 5.7),
            (8.0, 1.8),
            (1.6, 8.2),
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
                if in_lane && !on_plaza {
                    assert!(
                        !is_urban_crowd_tile(&world, pt, false),
                        "vehicle asphalt lane tile {pt:?} must be excluded when allow_road=false"
                    );
                    checked_vehicle_lane += 1;
                } else if !in_lane
                    && (world.tile(pt).terrain == Terrain::Pavement
                        || on_plaza
                        || (region.point_inside_non_grid_town_core(pt)
                            && matches!(world.tile(pt).terrain, Terrain::Grass | Terrain::Sand)))
                {
                    assert!(
                        is_urban_crowd_tile(&world, pt, false),
                        "sidewalk/plaza tile {pt:?} must be preferred when allow_road=false"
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
}
