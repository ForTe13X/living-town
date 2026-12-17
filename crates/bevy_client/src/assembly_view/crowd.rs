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
    Sandbox, WorldSource,
    inhabitants::Activity,
    resident_dna::ResidentDNA,
    site_cast_sim::{ActorHeldProp, ActorPosture},
};
use serde::Deserialize;
use worldgen::{Point, Terrain, furnishing::InteriorUse};

use super::{FLOOR, PAVEMENT_HEIGHT, ground, inhabited, terrain_y};
use crate::Expedition;

pub const MAX_LOD0_HERO_ENTITIES: usize = 32;
pub const MAX_LOD1_MID_ENTITIES: usize = 512;
pub const MAX_VISIBLE_CROWD_INSTANCES: usize = 8_192;
pub const LOD0_MAX_DISTANCE_M: f32 = 18.0;
pub const LOD1_MAX_DISTANCE_M: f32 = 65.0;
pub const LOD2_MAX_DISTANCE_M: f32 = 250.0;
pub const LOD3_MAX_DISTANCE_M: f32 = 1_000.0;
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
    let lod0_sq = LOD0_MAX_DISTANCE_M * LOD0_MAX_DISTANCE_M;
    let lod1_sq = LOD1_MAX_DISTANCE_M * LOD1_MAX_DISTANCE_M;
    let lod2_sq = LOD2_MAX_DISTANCE_M * LOD2_MAX_DISTANCE_M;
    let lod3_sq = LOD3_MAX_DISTANCE_M * LOD3_MAX_DISTANCE_M;

    let mut ordered_visible: Vec<(f32, usize)> = Vec::with_capacity(agents.len());
    let mut lod4_macro_ids = Vec::new();
    for (idx, a) in agents.iter().enumerate() {
        if !a.world_pos.is_finite() {
            continue;
        }
        let d2 = a.world_pos.distance_squared(focus);
        if d2 > lod3_sq {
            lod4_macro_ids.push(a.id);
        } else {
            ordered_visible.push((d2, idx));
        }
    }
    ordered_visible.sort_by(|(da, ia), (db, ib)| {
        da.total_cmp(db)
            .then_with(|| agents[*ia].id.cmp(&agents[*ib].id))
    });
    ordered_visible.truncate(MAX_VISIBLE_CROWD_INSTANCES);

    let mut plan = CrowdBatchPlan {
        total_visible: ordered_visible.len(),
        lod4_macro_count: lod4_macro_ids.len(),
        lod4_macro_ids,
        ..Default::default()
    };
    let mut lod2_vat_instances = Vec::new();
    let mut lod3_impostor_instances = Vec::new();

    for (dist_sq, idx) in ordered_visible {
        let agent = &agents[idx];
        if dist_sq <= lod0_sq && plan.lod0_ids.len() < MAX_LOD0_HERO_ENTITIES {
            plan.lod0_ids.push(agent.id);
            continue;
        }
        if dist_sq <= lod1_sq && plan.lod1_mid_ids.len() < MAX_LOD1_MID_ENTITIES {
            plan.lod1_mid_ids.push(agent.id);
            continue;
        }
        let tier = if dist_sq <= lod2_sq && lod2_vat_instances.len() < 8_000 {
            CrowdTier::Lod2Vat
        } else {
            CrowdTier::Lod3Impostor
        };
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
            flags_lod: [agent.flags, lod_u32, (agent.id & 0xffff_ffff) as u32, 0],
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
    plan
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

    fn prepass_vertex_shader() -> ShaderRef {
        "shaders/crowd_vat.wesl".into()
    }

    fn prepass_fragment_shader() -> ShaderRef {
        "shaders/crowd_vat.wesl".into()
    }

    fn opaque_render_method(&self) -> bevy::material::OpaqueRendererMethod {
        bevy::material::OpaqueRendererMethod::Forward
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
    assets: Option<CrowdAssets>,
    lod0_heroes: Vec<(u64, Entity)>,
    lod1_mid_rigs: Vec<(u64, Entity)>,
    lod1_batches: Vec<VatBatchSlot>,
    lod2_batches: Vec<ImpostorBatchSlot>,
    clip_clock: f32,
    last_outdoor_positions: FxHashMap<u64, Vec3>,
    clip_transitions: FxHashMap<u64, ClipTransitionTrack>,
    tile_cache_key: (Point, usize),
    tile_valid_cache: FxHashMap<(Point, bool), bool>,
}

impl Default for CrowdState {
    fn default() -> Self {
        let manifest = VatManifest::load_embedded()
            .unwrap_or_else(|err| panic!("embedded vat_manifest.json must be valid: {err}"));
        Self {
            manifest,
            telemetry: CrowdTelemetry::default(),
            assets: None,
            lod0_heroes: Vec::new(),
            lod1_mid_rigs: Vec::new(),
            lod1_batches: Vec::new(),
            lod2_batches: Vec::new(),
            clip_clock: 0.0,
            last_outdoor_positions: FxHashMap::default(),
            clip_transitions: FxHashMap::default(),
            tile_cache_key: (Point::new(i32::MIN, i32::MIN), 0),
            tile_valid_cache: FxHashMap::default(),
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

fn pack_instances_bytes(instances: &[CrowdInstance]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(instances.len().max(1) * size_of::<CrowdInstance>());
    if instances.is_empty() {
        bytes.extend_from_slice(&CrowdInstance::default().to_bytes());
    } else {
        for inst in instances {
            bytes.extend_from_slice(&inst.to_bytes());
        }
    }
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

fn gather_outdoor_agents(
    world: &Sandbox,
    origin: Point,
    clip_clock: f32,
    last_positions: &mut FxHashMap<u64, Vec3>,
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
    for line in region.bus_loops() {
        if let Some(commuter) = world.bus_commuter(line.id) {
            let [x, z] = commuter.position;
            let dx = (x - origin_v.x) - focus_v.x;
            let dz = (z - origin_v.z) - focus_v.z;
            if dx * dx + dz * dz > max_crowd_dist_sq {
                continue;
            }
            let point = Point::new(x.round() as i32, z.round() as i32);
            let lx = x - origin_v.x;
            let lz = z - origin_v.z;
            let y = tile_ground_y(world, point) + terrain_y(world, origin, lx, lz);
            let pos = Vec3::new(lx, y, lz);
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
    for line in region.airport_links() {
        if let Some(traveler) = world.airport_link_traveler(line.id) {
            let [x, z] = traveler.position;
            let dx = (x - origin_v.x) - focus_v.x;
            let dz = (z - origin_v.z) - focus_v.z;
            if dx * dx + dz * dz > max_crowd_dist_sq {
                continue;
            }
            let point = Point::new(x.round() as i32, z.round() as i32);
            let lx = x - origin_v.x;
            let lz = z - origin_v.z;
            let y = tile_ground_y(world, point) + terrain_y(world, origin, lx, lz);
            let pos = Vec3::new(lx, y, lz);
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

    // Active building overflow residents beyond MAX_LOD0_HERO_ENTITIES (120).
    let mut emitted_ids = FxHashMap::<u64, ()>::default();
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
            if dx * dx + dy * dy <= lod0_dist_sq && active_building.is_some() {
                continue;
            }
            let pt = Point::new(k.pos_x, k.pos_y);
            let local = ground(pt) - origin_v;
            let y = if world.tile(pt).terrain == Terrain::Floor {
                FLOOR
            } else {
                tile_ground_y(world, pt) + terrain_y(world, origin, local.x, local.z)
            };
            let pos = Vec3::new(local.x, y, local.z);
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

fn valid_outdoor_crowd_tile(world: &Sandbox, pt: Point, allow_road: bool) -> bool {
    let tile = world.tile(pt);
    let t = tile.terrain;
    let terrain_ok = matches!(
        t,
        Terrain::Pavement | Terrain::Grass | Terrain::Forest | Terrain::Sand | Terrain::Bridge
    ) || (allow_road && t == Terrain::Road);
    let ground_clear = world.player_level() != 0 || world.is_walkable(pt);
    world.worldgen().building_id_at(pt).is_none()
        && tile.feature.is_none()
        && !matches!(t, Terrain::Water | Terrain::Floor)
        && terrain_ok
        && ground_clear
        && !world.outdoor_fixture_blocks(pt)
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
    if chunk_ok(base_pt) && valid_outdoor_crowd_tile(world, base_pt, false) {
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
                if chunk_ok(pt) && valid_outdoor_crowd_tile(world, pt, allow_road) {
                    return Some((wx, wz, pt, !allow_road));
                }
            }
        }
    }
    if in_loaded.is_none() {
        Some((base_wx, base_wz, base_pt, false))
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
    populate_synthetic_crowd_bounded(
        world,
        origin,
        clip_clock,
        target_total,
        None,
        None,
        None,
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
        CrowdClip::Carry,
        CrowdClip::Read,
        CrowdClip::Handheld,
    ];

    let max_attempts = if bounds_xz.is_some() {
        (needed * 6).clamp(1_024, 48_000)
    } else {
        needed
    };
    let mut is_valid = |pt: Point, allow_road: bool| -> bool {
        if let Some(cache) = tile_cache.as_deref_mut() {
            if let Some(&ok) = cache.get(&(pt, allow_road)) {
                return ok;
            }
            let ok = valid_outdoor_crowd_tile(world, pt, allow_road);
            if cache.len() < 12_000 {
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
        let (wx, wz, pt, can_walk, yaw) = if let Some((min_x, max_x, min_z, max_z)) = bounds_xz {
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
            let allow_road = attempt >= needed;
            if !in_loaded.is_none_or(|f| f(pt)) || !is_valid(pt, allow_road) {
                continue;
            }
            // Maintain ~0.26 m shoulder margin from adjacent walls, trees, lamp poles & parked cars.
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
        let dx = wx - origin_v.x;
        let dz = wz - origin_v.z;
        let y = tile_ground_y(world, pt) + terrain_y(world, origin, dx, dz);
        let pos = Vec3::new(dx, y, dz);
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
    feed: Res<CrowdFeed>,
    target_count: Option<Res<CrowdTargetCount>>,
    mut state: ResMut<CrowdState>,
    mut batch_query: Query<(&mut CrowdBatch, &mut Aabb, &mut Visibility)>,
) {
    state.clip_clock += time.delta_secs();
    let world = &expedition.world;
    let origin = expedition.render_origin;
    let focus = ground(world.player()) - ground(origin);

    let mut agents =
        Vec::with_capacity(feed.agents.len() + target_count.as_deref().map_or(64, |t| t.0));
    agents.extend_from_slice(&feed.agents);
    let feed_len = agents.len();
    let clip_clock = state.clip_clock;
    let target_n = target_count.as_deref().map_or(0, |t| t.0);
    {
        let CrowdState {
            last_outdoor_positions,
            ..
        } = &mut *state;
        gather_outdoor_agents(
            world,
            origin,
            clip_clock,
            last_outdoor_positions,
            &mut agents,
        );
    }
    let has_loaded_views = !expedition.views.is_empty();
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
    if target_n > 0 {
        let cache_key = (origin, expedition.views.len());
        if state.tile_cache_key != cache_key {
            state.tile_cache_key = cache_key;
            state.tile_valid_cache.clear();
        }
        if has_loaded_views {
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
            populate_synthetic_crowd_bounded(
                world,
                origin,
                clip_clock,
                target_n,
                Some(bounds),
                Some(&in_loaded_chunk),
                Some(&mut state.tile_valid_cache),
                &mut agents,
            );
        } else {
            populate_synthetic_crowd(world, origin, clip_clock, target_n, &mut agents);
        }
    }
    if has_loaded_views && agents.len() > feed_len {
        let origin_v = ground(origin);
        let mut idx = 0usize;
        agents.retain(|a| {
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
    update_crowd_clip_transitions(&mut state.clip_transitions, time.delta_secs(), &mut agents);

    let plan = plan_crowd_batches(focus, &agents, &state.manifest);
    state.telemetry = CrowdTelemetry {
        total_visible: plan.total_visible,
        lod0_hero_count: plan.lod0_ids.len(),
        lod1_mid_count: plan.lod1_mid_count,
        lod1_vat_count: plan.lod1_count,
        lod2_impostor_count: plan.lod2_count,
        lod4_macro_count: plan.lod4_macro_count,
        lod1_draw_batches: plan.lod1_batches.len(),
        lod2_draw_batches: plan.lod2_batches.len(),
    };

    // Render LOD0 (`0..=18 m`, cap 32, 72-joint CC0) and LOD1Mid (`18..=65 m`, cap 512, 38-joint CC0)
    // using `ResidentDNA` + `CharacterCastAssets` — ZERO `LegacyClerkBody` capsule meshes!
    let clip_to_posture = |clip: CrowdClip| -> ActorPosture {
        match clip {
            CrowdClip::Walk => ActorPosture::WalkNatural,
            CrowdClip::Run | CrowdClip::Sport => ActorPosture::StrutBrisk,
            CrowdClip::Sit => ActorPosture::SitTable,
            CrowdClip::Work => ActorPosture::WorkTending,
            CrowdClip::Carry => ActorPosture::CarryBag,
            CrowdClip::Talk | CrowdClip::Sing => ActorPosture::ConverseNatural,
            CrowdClip::Wave => ActorPosture::WarmWave,
            CrowdClip::Read => ActorPosture::SitReading,
            CrowdClip::Sleep => ActorPosture::RestStretch,
            CrowdClip::Idle
            | CrowdClip::Eat
            | CrowdClip::Limp
            | CrowdClip::Handheld
            | CrowdClip::Dance => ActorPosture::IdleRelaxed,
        }
    };
    let mut agent_by_id: FxHashMap<u64, &CrowdAgentInput> = FxHashMap::default();
    for a in &agents {
        agent_by_id.insert(a.id, a);
    }

    let sync_rig_tier = |commands: &mut Commands,
                         ids: &[u64],
                         slots: &mut Vec<(u64, Entity)>,
                         is_lod0: bool,
                         sim_actors: &mut Query<(
        &mut crate::character_cast::SimCastActor,
        &mut Transform,
    )>,
                         transforms: &mut Query<
        &mut Transform,
        Without<crate::character_cast::SimCastActor>,
    >| {
        let desired: Vec<&CrowdAgentInput> = ids
            .iter()
            .filter_map(|id| agent_by_id.get(id).copied())
            .filter(|a| a.id >= 0xC000_0000_0000_0000 || a.id < 0x8000_0000_0000_0000)
            .collect();
        while slots.len() > desired.len() {
            if let Some((_, entity)) = slots.pop() {
                commands.entity(entity).try_despawn();
            }
        }
        for (idx, agent) in desired.iter().enumerate() {
            let posture = clip_to_posture(agent.clip);
            let speed_mps = if posture.is_locomotion() { 1.18 } else { 0.0 };
            if idx >= slots.len() {
                let mixed_seed = splitmix64(
                    agent
                        .id
                        .wrapping_add(u64::from(idx as u32).wrapping_mul(0x9E37_79B9_7F4A_7C15)),
                );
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
            } else {
                let (slot_id, ent) = &mut slots[idx];
                *slot_id = agent.id;
                if let Ok((mut actor, mut tf)) = sim_actors.get_mut(*ent) {
                    crate::character_cast::update_crowd_cc0_actor(
                        &mut actor,
                        &mut tf,
                        agent.world_pos,
                        agent.yaw,
                        posture,
                        speed_mps,
                        ActorHeldProp::from_posture(posture),
                    );
                } else if let Ok(mut tf) = transforms.get_mut(*ent) {
                    tf.translation = agent.world_pos;
                    tf.rotation = Quat::from_rotation_y(agent.yaw);
                }
            }
        }
    };

    sync_rig_tier(
        &mut commands,
        &plan.lod0_ids,
        &mut state.lod0_heroes,
        true,
        &mut sim_actors,
        &mut transforms,
    );
    sync_rig_tier(
        &mut commands,
        &plan.lod1_mid_ids,
        &mut state.lod1_mid_rigs,
        false,
        &mut sim_actors,
        &mut transforms,
    );

    if plan.lod1_batches.is_empty()
        && state.lod1_batches.is_empty()
        && plan.lod2_batches.is_empty()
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

    // Update / grow LOD 1 VAT batch pool; attach `Mesh3d` only once the sanitized
    // non-skinned mesh is ready so headless tests still observe buffers and batch counts
    // while live GPU rendering never specializes with `skinned_mesh_layout`.
    while state.lod1_batches.len() < plan.lod1_batches.len() {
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
    for (idx, slot) in state.lod1_batches.iter_mut().enumerate() {
        if !slot.mesh_attached
            && let Some(ref mesh) = lod1_mesh
        {
            commands
                .entity(slot.entity)
                .try_insert(Mesh3d(mesh.clone()));
            slot.mesh_attached = true;
        }
        let instances = plan.lod1_batches.get(idx);
        let count = instances.map_or(0, Vec::len);
        if let Some(instances) = instances
            && let Some(mut buf) = buffers.get_mut(&slot.buffer)
        {
            let bytes = pack_instances_bytes(instances);
            buf.clear();
            buf.extend_from_slice(&bytes);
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

    // Update / grow LOD 2 billboard impostor batch pool.
    while state.lod2_batches.len() < plan.lod2_batches.len() {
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
    for (idx, slot) in state.lod2_batches.iter().enumerate() {
        let instances = plan.lod2_batches.get(idx);
        let count = instances.map_or(0, Vec::len);
        if let Some(instances) = instances
            && let Some(mut buf) = buffers.get_mut(&slot.buffer)
        {
            let bytes = pack_instances_bytes(instances);
            buf.clear();
            buf.extend_from_slice(&bytes);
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
}
