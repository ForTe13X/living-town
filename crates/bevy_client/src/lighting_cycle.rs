//! P5.2 Dynamic circadian lighting, physical sun arc, weather fog/lux, auto streetlights,
//! and night window/interior lamp modulation coupled to `WorldClock` and `WeatherState`.
#![warn(clippy::unwrap_used)]

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::{
    asset::RenderAssetUsages,
    camera::Exposure,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    light::{
        AtmosphereEnvironmentMapLight, EnvironmentMapLight, GeneratedEnvironmentMapLight,
        VolumetricFog,
    },
    pbr::{DistanceFog, FogFalloff},
    post_process::bloom::Bloom,
    prelude::*,
    render::{
        render_resource::{Extent3d, ShaderType, TextureDimension, TextureFormat},
        storage::ShaderBuffer,
        view::ColorGrading,
    },
};
use sandbox_world::{
    PrecipitationState, Season, WeatherKind, WeatherState, WorldSource, clock::WorldClock,
};
use worldgen::{Point, regional::UtilityKind};

use crate::{
    Expedition, LaunchVisuals, SimSet,
    assembly_view::{
        FLOOR, SyncParallelViews, ground_rel, non_grid_floor_y,
        parking::compute_ambient_traffic_samples, quality::QualityTier, subway, terrain_y,
    },
    native_movie,
    smooth_gi_tt::{SmoothGiLightingModulation, SmoothGiTensorTrainResource},
};

const MAX_STREET_LAMPS: usize = 32;
/// P17 (GPC 2026 *007 First Light*): Maximum active pooled street/nocturnal point lights
/// lifted past the legacy 32-lamp ceiling via [`AdaptiveLightTree`] NEE-AT importance selection.
pub const MAX_ACTIVE_LIGHT_TREE_POOL: usize = 64;
/// Default dynamic shadow-map budget for closest hero streetlamps & vehicle headlights.
pub const DEFAULT_SHADOWED_STREET_LAMP_BUDGET: usize = 4;
/// Maximum logical nocturnal emitters tracked per [`AdaptiveLightTree`] build (`1,024+` supported).
pub const MAX_LOGICAL_LIGHT_TREE_LIGHTS: usize = 4_096;
const LIGHT_TREE_LEAF_CAPACITY: usize = 4;
const STREET_LAMP_HEIGHT: f32 = 3.30;
const STREET_LAMP_LUMENS: f32 = 52_000.0;
const STREET_LAMP_RANGE: f32 = 24.0;
const NIGHT_LAMP_INTENSITY_CAP_LUMENS: f32 = 60_000.0;
const ECS_WINDOW_LAMP_ID_TAG: u64 = 0x4000_0000_0000_0000;

/// Bit-collision-free 64-bit spatial identifier for signed `(x, y)` world coordinates.
/// Uses the full 32-bit two's-complement bit patterns so negative `y` values never collide
/// with bit 0 of `x`.
#[inline]
pub const fn pack_point_light_id(point: Point) -> u64 {
    ((point.x as u32 as u64) << 32) | (point.y as u32 as u64)
}

/// Logical emitter category stored in [`AdaptiveLightTree`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum AdaptiveLightKind {
    StreetLamp = 0,
    Sconce = 1,
    LitWindow = 2,
    Headlight = 3,
}

impl AdaptiveLightKind {
    #[inline]
    pub const fn from_bits(bits: u8) -> Self {
        match bits & 0x3 {
            0 => Self::StreetLamp,
            1 => Self::Sconce,
            2 => Self::LitWindow,
            _ => Self::Headlight,
        }
    }
}

/// CPU logical emitter input for [`AdaptiveLightTree::build_from_lights`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LogicalLight {
    pub id: u64,
    pub world_point: Point,
    pub position: Vec3,
    pub direction: Vec3,
    pub color: Color,
    pub flux_lumens: f32,
    pub range_m: f32,
    /// Bounding cone orientation half-angle cosine (`-1.0` = omnidirectional).
    pub cos_theta_o: f32,
    /// Emission falloff half-angle cosine (`-1.0` = omnidirectional).
    pub cos_theta_e: f32,
    pub kind: AdaptiveLightKind,
    pub shadow_eligible: bool,
    pub powered: bool,
}

impl LogicalLight {
    /// Construct a standard curbside or power-pole nocturnal streetlamp emitter.
    pub fn street_lamp(id: u64, world_point: Point, position: Vec3, powered: bool) -> Self {
        Self {
            id,
            world_point,
            position,
            direction: Vec3::NEG_Y,
            color: Color::srgb(1.0, 0.76, 0.40),
            flux_lumens: STREET_LAMP_LUMENS,
            range_m: STREET_LAMP_RANGE,
            cos_theta_o: -1.0,
            cos_theta_e: -1.0,
            kind: AdaptiveLightKind::StreetLamp,
            shadow_eligible: true,
            powered,
        }
    }
}

/// P17 (GPC 2026 *007 First Light*): Flat `32 B/node` GPU-ready NEE-AT Adaptive Light BVH node.
///
/// Exact 32-byte layout (`#[repr(C)]`, zero padding, identical in Rust & WGSL `std430`):
/// - `center_x/y/z: f32` (`12 B`): AABB center in render-relative metres.
/// - `flux_energy: f32` (`4 B`): summed subtree luminous flux (lumens).
/// - `half_extents_xy_f16: u32` (`4 B`): conservative IEEE-754 `f16` `(half_extent_x, half_extent_y)`.
/// - `half_extent_z_and_cone: u32` (`4 B`): low 16 bits `f16` `half_extent_z`, bits `16..24` `cos_theta_o`, bits `24..32` `cos_theta_e`.
/// - `cone_axis_oct_and_flags: u32` (`4 B`): low 16 bits `8+8` octahedral `cone_axis`, bits `16..24` `light_count` (`0` = internal), bits `24..32` flags (`bit0` = leaf, `bits1..3` = kind, `bit4` = shadow).
/// - `child_or_light_index: u32` (`4 B`): internal `(left_u16 | (right_u16 << 16))`; leaf `first_light_index`.
#[repr(C)]
#[derive(ShaderType, Clone, Copy, Debug, Default, PartialEq)]
pub struct LightTreeNodeGpu {
    pub center_x: f32,
    pub center_y: f32,
    pub center_z: f32,
    pub flux_energy: f32,
    pub half_extents_xy_f16: u32,
    pub half_extent_z_and_cone: u32,
    pub cone_axis_oct_and_flags: u32,
    pub child_or_light_index: u32,
}

const _: () = assert!(std::mem::size_of::<LightTreeNodeGpu>() == 32);
const _: () = assert!(std::mem::align_of::<LightTreeNodeGpu>() == 4);

#[inline]
fn f32_to_f16_nonneg(v: f32) -> u16 {
    if !v.is_finite() || v <= 0.0 {
        return 0;
    }
    if v >= 65_504.0 {
        return 0x7BFF;
    }
    let bits = v.to_bits();
    let exp = ((bits >> 23) & 0xFF) as i32 - 127;
    let mant = bits & 0x007F_FFFF;
    if exp < -14 {
        if exp < -24 {
            return 0;
        }
        let shift = (-14 - exp) as u32;
        let full_mant = 0x0080_0000 | mant;
        return ((full_mant >> (shift + 13)) as u16).min(0x03FF);
    }
    let h_exp = ((exp + 15) as u32) << 10;
    // Round up conservatively so packed AABB half-extents never shrink below true bounds.
    let h_mant = (mant + 0x0000_1FFF) >> 13;
    if h_mant >= 0x0400 {
        let next_exp = (exp + 16) as u32;
        if next_exp >= 31 {
            return 0x7BFF;
        }
        return (next_exp << 10) as u16;
    }
    (h_exp | h_mant) as u16
}

#[inline]
fn f16_to_f32_nonneg(h: u16) -> f32 {
    let exp = ((h >> 10) & 0x1F) as u32;
    let mant = (h & 0x03FF) as u32;
    if exp == 0 {
        if mant == 0 {
            return 0.0;
        }
        return (mant as f32) * (1.0 / 16_777_216.0);
    }
    if exp == 31 {
        return 65_504.0;
    }
    let f_exp = (exp + 112) << 23;
    let f_mant = mant << 13;
    f32::from_bits(f_exp | f_mant)
}

#[inline]
fn pack_cos_u8(c: f32) -> u32 {
    (((c.clamp(-1.0, 1.0) * 0.5 + 0.5) * 255.0).round() as u32) & 0xFF
}

#[inline]
fn unpack_cos_u8(b: u32) -> f32 {
    ((b & 0xFF) as f32 / 255.0) * 2.0 - 1.0
}

#[inline]
fn encode_oct_16(axis: Vec3) -> u32 {
    let n = axis.normalize_or(Vec3::NEG_Y);
    let inv_l1 = 1.0 / (n.x.abs() + n.y.abs() + n.z.abs()).max(1e-6);
    let mut ox = n.x * inv_l1;
    let mut oz = n.z * inv_l1;
    if n.y < 0.0 {
        let sx = if ox >= 0.0 { 1.0 } else { -1.0 };
        let sz = if oz >= 0.0 { 1.0 } else { -1.0 };
        let nx = (1.0 - oz.abs()) * sx;
        let nz = (1.0 - ox.abs()) * sz;
        ox = nx;
        oz = nz;
    }
    let qx = (((ox * 0.5 + 0.5).clamp(0.0, 1.0) * 254.0).round() as u32) & 0xFF;
    let qz = (((oz * 0.5 + 0.5).clamp(0.0, 1.0) * 254.0).round() as u32) & 0xFF;
    qx | (qz << 8)
}

#[inline]
fn decode_oct_16(bits: u32) -> Vec3 {
    let ox = ((bits & 0xFF).min(254) as f32 / 254.0) * 2.0 - 1.0;
    let oz = (((bits >> 8) & 0xFF).min(254) as f32 / 254.0) * 2.0 - 1.0;
    let oy = 1.0 - ox.abs() - oz.abs();
    let (x, z) = if oy < 0.0 {
        let sx = if ox >= 0.0 { 1.0 } else { -1.0 };
        let sz = if oz >= 0.0 { 1.0 } else { -1.0 };
        ((1.0 - oz.abs()) * sx, (1.0 - ox.abs()) * sz)
    } else {
        (ox, oz)
    };
    Vec3::new(x, oy, z).normalize_or(Vec3::NEG_Y)
}

#[inline]
fn smoothstep_f32(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = edge1 - edge0;
    if denom.abs() < 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / denom).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl LightTreeNodeGpu {
    #[allow(clippy::too_many_arguments)]
    pub fn pack(
        aabb_min: Vec3,
        aabb_max: Vec3,
        flux_energy: f32,
        cone_axis: Vec3,
        cos_theta_o: f32,
        cos_theta_e: f32,
        light_count: u8,
        is_leaf: bool,
        dominant_kind: AdaptiveLightKind,
        shadow_hint: bool,
        child_or_light_index: u32,
    ) -> Self {
        let center = (aabb_min + aabb_max) * 0.5;
        let half = ((aabb_max - aabb_min) * 0.5).max(Vec3::ZERO);
        let hx = u32::from(f32_to_f16_nonneg(half.x));
        let hy = u32::from(f32_to_f16_nonneg(half.y));
        let hz = u32::from(f32_to_f16_nonneg(half.z));
        let flags = u32::from(is_leaf)
            | ((u32::from(dominant_kind as u8) & 0x3) << 1)
            | (u32::from(shadow_hint) << 4);
        Self {
            center_x: center.x,
            center_y: center.y,
            center_z: center.z,
            flux_energy: flux_energy.max(0.0),
            half_extents_xy_f16: hx | (hy << 16),
            half_extent_z_and_cone: hz
                | (pack_cos_u8(cos_theta_o) << 16)
                | (pack_cos_u8(cos_theta_e) << 24),
            cone_axis_oct_and_flags: encode_oct_16(cone_axis)
                | (u32::from(light_count) << 16)
                | (flags << 24),
            child_or_light_index,
        }
    }

    #[inline]
    pub fn center(&self) -> Vec3 {
        Vec3::new(self.center_x, self.center_y, self.center_z)
    }

    #[inline]
    pub fn half_extents(&self) -> Vec3 {
        Vec3::new(
            f16_to_f32_nonneg((self.half_extents_xy_f16 & 0xFFFF) as u16),
            f16_to_f32_nonneg((self.half_extents_xy_f16 >> 16) as u16),
            f16_to_f32_nonneg((self.half_extent_z_and_cone & 0xFFFF) as u16),
        )
    }

    #[inline]
    pub fn aabb_min(&self) -> Vec3 {
        self.center() - self.half_extents()
    }

    #[inline]
    pub fn aabb_max(&self) -> Vec3 {
        self.center() + self.half_extents()
    }

    #[inline]
    pub fn cone_axis(&self) -> Vec3 {
        decode_oct_16(self.cone_axis_oct_and_flags & 0xFFFF)
    }

    #[inline]
    pub fn cos_theta_o(&self) -> f32 {
        unpack_cos_u8(self.half_extent_z_and_cone >> 16)
    }

    #[inline]
    pub fn cos_theta_e(&self) -> f32 {
        unpack_cos_u8(self.half_extent_z_and_cone >> 24)
    }

    #[inline]
    pub const fn is_leaf(&self) -> bool {
        ((self.cone_axis_oct_and_flags >> 24) & 1) != 0
    }

    #[inline]
    pub const fn light_count(&self) -> usize {
        ((self.cone_axis_oct_and_flags >> 16) & 0xFF) as usize
    }

    #[inline]
    pub const fn dominant_kind(&self) -> AdaptiveLightKind {
        AdaptiveLightKind::from_bits(((self.cone_axis_oct_and_flags >> 25) & 0x3) as u8)
    }

    #[inline]
    pub const fn children(&self) -> Option<(usize, usize)> {
        if self.is_leaf() {
            None
        } else {
            Some((
                (self.child_or_light_index & 0xFFFF) as usize,
                ((self.child_or_light_index >> 16) & 0xFFFF) as usize,
            ))
        }
    }

    #[inline]
    pub const fn leaf_range(&self) -> Option<(usize, usize)> {
        if self.is_leaf() {
            let start = self.child_or_light_index as usize;
            Some((start, start + self.light_count()))
        } else {
            None
        }
    }

    pub fn to_le_bytes(&self) -> [u8; 32] {
        let mut out = [0_u8; 32];
        out[0..4].copy_from_slice(&self.center_x.to_le_bytes());
        out[4..8].copy_from_slice(&self.center_y.to_le_bytes());
        out[8..12].copy_from_slice(&self.center_z.to_le_bytes());
        out[12..16].copy_from_slice(&self.flux_energy.to_le_bytes());
        out[16..20].copy_from_slice(&self.half_extents_xy_f16.to_le_bytes());
        out[20..24].copy_from_slice(&self.half_extent_z_and_cone.to_le_bytes());
        out[24..28].copy_from_slice(&self.cone_axis_oct_and_flags.to_le_bytes());
        out[28..32].copy_from_slice(&self.child_or_light_index.to_le_bytes());
        out
    }
}

/// Active light selection record returned by [`AdaptiveLightTree::select_nee_at_active_lights`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelectedNeeAtLight {
    pub light_index: usize,
    pub light_id: u64,
    pub importance_weight: f32,
    pub casts_shadow: bool,
    pub smooth_gain: f32,
}

#[derive(Clone, Copy)]
struct LightSubtreeBounds {
    aabb_min: Vec3,
    aabb_max: Vec3,
    flux: f32,
    cone_axis: Vec3,
    cos_theta_o: f32,
    cos_theta_e: f32,
    dominant_kind: AdaptiveLightKind,
    shadow_hint: bool,
}

impl LightSubtreeBounds {
    fn from_slice(lights: &[LogicalLight]) -> Self {
        let mut aabb_min = Vec3::splat(f32::INFINITY);
        let mut aabb_max = Vec3::splat(f32::NEG_INFINITY);
        let mut flux = 0.0_f32;
        let mut weighted_axis = Vec3::ZERO;
        let mut any_omni = false;
        let mut max_theta_o = 0.0_f32;
        let mut min_cos_e = 1.0_f32;
        let mut shadow_hint = false;
        let mut kind_flux = [0.0_f32; 4];

        for l in lights {
            let f = l.flux_lumens.max(0.0);
            aabb_min = aabb_min.min(l.position);
            aabb_max = aabb_max.max(l.position);
            flux += f;
            weighted_axis += l.direction.normalize_or(Vec3::NEG_Y) * f.max(1.0);
            if l.cos_theta_o <= -0.999 {
                any_omni = true;
            } else {
                max_theta_o = max_theta_o.max(l.cos_theta_o.clamp(-1.0, 1.0).acos());
            }
            min_cos_e = min_cos_e.min(l.cos_theta_e.clamp(-1.0, 1.0));
            shadow_hint |= l.shadow_eligible;
            kind_flux[(l.kind as usize) & 3] += f.max(1.0);
        }

        let cone_axis = weighted_axis.normalize_or(Vec3::NEG_Y);
        let cos_theta_o = if any_omni || lights.is_empty() {
            -1.0
        } else {
            let mut spread = max_theta_o;
            for l in lights {
                let d = l.direction.normalize_or(Vec3::NEG_Y);
                let ang = cone_axis.dot(d).clamp(-1.0, 1.0).acos();
                let lt = l.cos_theta_o.clamp(-1.0, 1.0).acos();
                spread = spread.max(ang + lt);
            }
            if spread >= PI - 1e-3 {
                -1.0
            } else {
                spread.cos()
            }
        };
        let mut best_k = 0usize;
        for (k, &kf) in kind_flux.iter().enumerate() {
            if kf > kind_flux[best_k] {
                best_k = k;
            }
        }
        Self {
            aabb_min: if lights.is_empty() {
                Vec3::ZERO
            } else {
                aabb_min
            },
            aabb_max: if lights.is_empty() {
                Vec3::ZERO
            } else {
                aabb_max
            },
            flux,
            cone_axis,
            cos_theta_o,
            cos_theta_e: if lights.is_empty() { -1.0 } else { min_cos_e },
            dominant_kind: AdaptiveLightKind::from_bits(best_k as u8),
            shadow_hint,
        }
    }

    fn merge(a: Self, b: Self) -> Self {
        let aabb_min = a.aabb_min.min(b.aabb_min);
        let aabb_max = a.aabb_max.max(b.aabb_max);
        let flux = a.flux + b.flux;
        let cone_axis = (a.cone_axis * a.flux.max(1.0) + b.cone_axis * b.flux.max(1.0))
            .normalize_or(a.cone_axis);
        let cos_theta_o = if a.cos_theta_o <= -0.999 || b.cos_theta_o <= -0.999 {
            -1.0
        } else {
            let ta = a.cos_theta_o.clamp(-1.0, 1.0).acos();
            let tb = b.cos_theta_o.clamp(-1.0, 1.0).acos();
            let ang = a.cone_axis.dot(b.cone_axis).clamp(-1.0, 1.0).acos();
            let merged = (ta.max(tb) + 0.5 * ang).min(PI);
            if merged >= PI - 1e-3 {
                -1.0
            } else {
                merged.cos()
            }
        };
        let dominant_kind = if a.flux >= b.flux {
            a.dominant_kind
        } else {
            b.dominant_kind
        };
        Self {
            aabb_min,
            aabb_max,
            flux,
            cone_axis,
            cos_theta_o,
            cos_theta_e: a.cos_theta_e.min(b.cos_theta_e),
            dominant_kind,
            shadow_hint: a.shadow_hint || b.shadow_hint,
        }
    }

    #[inline]
    fn saoh_cost(&self) -> f32 {
        let e = (self.aabb_max - self.aabb_min).max(Vec3::splat(0.1));
        let area = 2.0 * (e.x * e.y + e.y * e.z + e.z * e.x);
        let orient_measure = if self.cos_theta_o <= -0.999 {
            TAU * 2.0
        } else {
            let theta_o = self.cos_theta_o.clamp(-1.0, 1.0).acos();
            TAU * (1.0 - self.cos_theta_o) + PI * theta_o.sin()
        };
        self.flux * area * orient_measure
    }
}

#[derive(Clone, Copy)]
struct ScoredTreeNode {
    upper_bound: f32,
    node_idx: usize,
}

impl PartialEq for ScoredTreeNode {
    fn eq(&self, other: &Self) -> bool {
        self.node_idx == other.node_idx && self.upper_bound.to_bits() == other.upper_bound.to_bits()
    }
}

impl Eq for ScoredTreeNode {}

impl PartialOrd for ScoredTreeNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ScoredTreeNode {
    fn cmp(&self, other: &Self) -> Ordering {
        self.upper_bound
            .total_cmp(&other.upper_bound)
            .then_with(|| other.node_idx.cmp(&self.node_idx))
    }
}

/// P17 (GPC 2026 *007 First Light*): Flat `32 B/node` SAOH Adaptive Light BVH supporting
/// `1,024+` logical streetlamps, sconces, lit windows, and headlights with smooth NEE-AT
/// importance selection and path-traced (`solari`) stochastic light sampling.
#[derive(Resource, Clone, Debug, Default)]
pub struct AdaptiveLightTree {
    nodes: Vec<LightTreeNodeGpu>,
    lights: Vec<LogicalLight>,
    pub gpu_buffer_handle: Option<Handle<ShaderBuffer>>,
    /// Live NEE-AT stochastic indirect bounce color (linear RGB) evaluated via [`Self::sample_nee_at_light`].
    pub last_nee_at_bounce_rgb: Vec3,
    /// Live NEE-AT stochastic indirect bounce illuminance estimate (lux) around the active camera.
    pub last_nee_at_bounce_lux: f32,
    /// Number of valid stochastic light samples gathered on the most recent nocturnal evaluation.
    pub last_nee_at_sample_count: u32,
}

impl AdaptiveLightTree {
    /// Build a flat `32 B/node` SAOH Adaptive Light BVH from `lights` (`1,024+` emitters supported).
    pub fn build_from_lights(lights: Vec<LogicalLight>) -> Self {
        let mut tree = Self::default();
        tree.rebuild_from_lights(lights);
        tree
    }

    /// Rebuild the flat BVH in-place, reusing node/light Vec capacities across streaming updates.
    pub fn rebuild_from_lights(&mut self, mut lights: Vec<LogicalLight>) {
        self.nodes.clear();
        self.lights.clear();
        lights.retain(|l| l.powered && l.flux_lumens > 0.0 && l.position.is_finite());
        if lights.len() > MAX_LOGICAL_LIGHT_TREE_LIGHTS {
            lights.truncate(MAX_LOGICAL_LIGHT_TREE_LIGHTS);
        }
        if lights.is_empty() {
            return;
        }
        let est_nodes = lights.len().saturating_mul(2);
        self.nodes.reserve(est_nodes);
        let mut ordered = lights;
        Self::build_recursive(&mut ordered, 0, &mut self.nodes);
        self.lights = ordered;
    }

    fn build_recursive(
        slice: &mut [LogicalLight],
        range_start: usize,
        nodes: &mut Vec<LightTreeNodeGpu>,
    ) -> (usize, LightSubtreeBounds) {
        let bounds = LightSubtreeBounds::from_slice(slice);
        let node_idx = nodes.len();
        nodes.push(LightTreeNodeGpu::default());

        let span = bounds.aabb_max - bounds.aabb_min;
        let max_axis_span = span.x.max(span.y).max(span.z);
        if slice.len() <= LIGHT_TREE_LEAF_CAPACITY || max_axis_span < 1e-4 || nodes.len() >= 65_530
        {
            nodes[node_idx] = LightTreeNodeGpu::pack(
                bounds.aabb_min,
                bounds.aabb_max,
                bounds.flux,
                bounds.cone_axis,
                bounds.cos_theta_o,
                bounds.cos_theta_e,
                slice.len().min(255) as u8,
                true,
                bounds.dominant_kind,
                bounds.shadow_hint,
                range_start as u32,
            );
            return (node_idx, bounds);
        }

        // Binned SAOH split across 3 axes (8 bins per axis).
        const BINS: usize = 8;
        let mut best_cost = f32::INFINITY;
        let mut best_axis = if span.x >= span.y && span.x >= span.z {
            0usize
        } else if span.y >= span.z {
            1usize
        } else {
            2usize
        };
        let mut best_split_val = match best_axis {
            0 => 0.5 * (bounds.aabb_min.x + bounds.aabb_max.x),
            1 => 0.5 * (bounds.aabb_min.y + bounds.aabb_max.y),
            _ => 0.5 * (bounds.aabb_min.z + bounds.aabb_max.z),
        };

        for axis in 0..3 {
            let axis_min = bounds.aabb_min[axis];
            let axis_span = span[axis];
            if axis_span < 1e-4 {
                continue;
            }
            let inv_span = (BINS as f32) / axis_span;
            let mut bin_min = [Vec3::splat(f32::INFINITY); BINS];
            let mut bin_max = [Vec3::splat(f32::NEG_INFINITY); BINS];
            let mut bin_flux = [0.0_f32; BINS];
            let mut bin_count = [0usize; BINS];
            for l in slice.iter() {
                let b = (((l.position[axis] - axis_min) * inv_span).floor() as usize).min(BINS - 1);
                bin_min[b] = bin_min[b].min(l.position);
                bin_max[b] = bin_max[b].max(l.position);
                bin_flux[b] += l.flux_lumens.max(0.0);
                bin_count[b] += 1;
            }
            for split in 1..BINS {
                let mut l_min = Vec3::splat(f32::INFINITY);
                let mut l_max = Vec3::splat(f32::NEG_INFINITY);
                let mut l_flux = 0.0_f32;
                let mut l_cnt = 0usize;
                for b in 0..split {
                    if bin_count[b] > 0 {
                        l_min = l_min.min(bin_min[b]);
                        l_max = l_max.max(bin_max[b]);
                        l_flux += bin_flux[b];
                        l_cnt += bin_count[b];
                    }
                }
                let mut r_min = Vec3::splat(f32::INFINITY);
                let mut r_max = Vec3::splat(f32::NEG_INFINITY);
                let mut r_flux = 0.0_f32;
                let mut r_cnt = 0usize;
                for b in split..BINS {
                    if bin_count[b] > 0 {
                        r_min = r_min.min(bin_min[b]);
                        r_max = r_max.max(bin_max[b]);
                        r_flux += bin_flux[b];
                        r_cnt += bin_count[b];
                    }
                }
                if l_cnt == 0 || r_cnt == 0 {
                    continue;
                }
                let lb = LightSubtreeBounds {
                    aabb_min: l_min,
                    aabb_max: l_max,
                    flux: l_flux,
                    ..bounds
                };
                let rb = LightSubtreeBounds {
                    aabb_min: r_min,
                    aabb_max: r_max,
                    flux: r_flux,
                    ..bounds
                };
                let cost = lb.saoh_cost() + rb.saoh_cost();
                if cost < best_cost {
                    best_cost = cost;
                    best_axis = axis;
                    best_split_val = axis_min + (split as f32 / BINS as f32) * axis_span;
                }
            }
        }

        // Partition lights in-place around `best_split_val`; fall back to median if degenerate.
        let mut mid = 0usize;
        for i in 0..slice.len() {
            if slice[i].position[best_axis] < best_split_val {
                slice.swap(mid, i);
                mid += 1;
            }
        }
        if mid == 0 || mid == slice.len() {
            mid = slice.len() / 2;
            slice.select_nth_unstable_by(mid, |a, b| {
                a.position[best_axis]
                    .total_cmp(&b.position[best_axis])
                    .then_with(|| a.id.cmp(&b.id))
            });
        }

        let (left_slice, right_slice) = slice.split_at_mut(mid);
        let (left_idx, left_b) = Self::build_recursive(left_slice, range_start, nodes);
        let (right_idx, right_b) = Self::build_recursive(right_slice, range_start + mid, nodes);
        let merged = LightSubtreeBounds::merge(left_b, right_b);

        nodes[node_idx] = LightTreeNodeGpu::pack(
            merged.aabb_min,
            merged.aabb_max,
            merged.flux,
            merged.cone_axis,
            merged.cos_theta_o,
            merged.cos_theta_e,
            0,
            false,
            merged.dominant_kind,
            merged.shadow_hint,
            (left_idx as u32 & 0xFFFF) | ((right_idx as u32 & 0xFFFF) << 16),
        );
        (node_idx, merged)
    }

    pub fn nodes(&self) -> &[LightTreeNodeGpu] {
        &self.nodes
    }

    pub fn lights(&self) -> &[LogicalLight] {
        &self.lights
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn light_count(&self) -> usize {
        self.lights.len()
    }

    pub fn gpu_bytes_len(&self) -> usize {
        self.nodes.len() * std::mem::size_of::<LightTreeNodeGpu>()
    }

    /// Serialize the flat `32 B/node` BVH straight into a Bevy GPU `ShaderBuffer`.
    pub fn to_shader_buffer(&self) -> ShaderBuffer {
        let mut raw = Vec::with_capacity(self.gpu_bytes_len());
        for node in &self.nodes {
            raw.extend_from_slice(&node.to_le_bytes());
        }
        let mut buf = ShaderBuffer::new(
            raw,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        buf.label = "nee_at_adaptive_light_tree_32b".into();
        buf
    }

    #[inline]
    fn node_importance_upper_bound(
        node: &LightTreeNodeGpu,
        camera_pos: Vec3,
        camera_fwd: Vec3,
    ) -> f32 {
        if node.flux_energy <= 0.0 {
            return 0.0;
        }
        let bmin = node.aabb_min();
        let bmax = node.aabb_max();
        let clamped = camera_pos.clamp(bmin, bmax);
        let d_min_sq = (camera_pos - clamped).length_squared();
        let inv_d2 = 1.0 / (d_min_sq + 4.0);

        let center = node.center();
        let radius = node.half_extents().length();
        let to_c = center - camera_pos;
        let d_c = to_c.length();
        let max_view_dot = if d_c <= radius + 1e-4 {
            1.0
        } else {
            ((to_c / d_c).dot(camera_fwd) + radius / d_c).clamp(-1.0, 1.0)
        };
        let view_upper = 0.20 + 0.80 * smoothstep_f32(-0.40, 0.75, max_view_dot);
        node.flux_energy * inv_d2 * view_upper
    }

    #[inline]
    fn light_importance(light: &LogicalLight, camera_pos: Vec3, camera_fwd: Vec3) -> f32 {
        if !light.powered || light.flux_lumens <= 0.0 {
            return 0.0;
        }
        let delta = light.position - camera_pos;
        let d2 = delta.length_squared();
        let d = d2.sqrt();
        let inv_d2 = 1.0 / (d2 + 4.0);
        let to_light = if d > 1e-4 { delta / d } else { camera_fwd };
        let view_weight = 0.20 + 0.80 * smoothstep_f32(-0.40, 0.75, to_light.dot(camera_fwd));
        let cone_weight = if light.cos_theta_e <= -0.99 {
            1.0
        } else {
            let from_light = -to_light;
            let emit_dot = light.direction.normalize_or(Vec3::NEG_Y).dot(from_light);
            0.15 + 0.85
                * smoothstep_f32(light.cos_theta_e - 0.20, light.cos_theta_e + 0.25, emit_dot)
        };
        let range = light.range_m.max(4.0);
        let range_falloff = smoothstep_f32(range * 6.5, range * 1.25, d);
        light.flux_lumens * inv_d2 * view_weight * cone_weight * (0.05 + 0.95 * range_falloff)
    }

    /// Select the highest NEE-AT importance active lights for `(camera_pos, camera_fwd)`,
    /// lifting the legacy `32`-lamp ceiling while assigning up to `max_shadowed_budget` shadow
    /// slots and smoothing boundary gains so lights entering/leaving the cut never pop.
    pub fn select_nee_at_active_lights(
        &self,
        camera_pos: Vec3,
        camera_fwd: Vec3,
        max_shadowed_budget: usize,
    ) -> Vec<SelectedNeeAtLight> {
        let active_budget = max_shadowed_budget
            .saturating_mul(4)
            .max(MAX_ACTIVE_LIGHT_TREE_POOL);
        self.select_nee_at_active_lights_with_cap(
            camera_pos,
            camera_fwd,
            active_budget,
            max_shadowed_budget,
        )
    }

    /// Select up to `max_active_budget` lights with at most `max_shadowed_budget` shadow casters
    /// via exact branch-and-bound NEE-AT traversal over the `32 B/node` BVH.
    pub fn select_nee_at_active_lights_with_cap(
        &self,
        camera_pos: Vec3,
        camera_fwd: Vec3,
        max_active_budget: usize,
        max_shadowed_budget: usize,
    ) -> Vec<SelectedNeeAtLight> {
        if self.nodes.is_empty() || self.lights.is_empty() || max_active_budget == 0 {
            return Vec::new();
        }
        let fwd = camera_fwd.normalize_or(Vec3::NEG_Z);
        let mut heap = BinaryHeap::with_capacity(64);
        heap.push(ScoredTreeNode {
            upper_bound: Self::node_importance_upper_bound(&self.nodes[0], camera_pos, fwd),
            node_idx: 0,
        });

        let mut candidates: Vec<(f32, usize)> = Vec::with_capacity(max_active_budget * 2);
        let mut kth_threshold = 0.0_f32;

        while let Some(top) = heap.pop() {
            if candidates.len() >= max_active_budget && top.upper_bound < kth_threshold {
                break;
            }
            let node = &self.nodes[top.node_idx];
            if let Some((start, end)) = node.leaf_range() {
                let clamped_end = end.min(self.lights.len());
                for (offset, light) in self.lights[start..clamped_end].iter().enumerate() {
                    let idx = start + offset;
                    let score = Self::light_importance(light, camera_pos, fwd);
                    if score > 0.0 {
                        candidates.push((score, idx));
                    }
                }
                if candidates.len() >= max_active_budget * 2 {
                    candidates.sort_unstable_by(|a, b| {
                        b.0.total_cmp(&a.0)
                            .then_with(|| self.lights[a.1].id.cmp(&self.lights[b.1].id))
                    });
                    candidates.truncate(max_active_budget);
                    if let Some(&(k_score, _)) = candidates.last() {
                        kth_threshold = k_score;
                    }
                }
            } else if let Some((left, right)) = node.children() {
                for child_idx in [left, right] {
                    if let Some(child) = self.nodes.get(child_idx) {
                        let ub = Self::node_importance_upper_bound(child, camera_pos, fwd);
                        if ub > 0.0 && (candidates.len() < max_active_budget || ub >= kth_threshold)
                        {
                            heap.push(ScoredTreeNode {
                                upper_bound: ub,
                                node_idx: child_idx,
                            });
                        }
                    }
                }
            }
        }

        candidates.sort_unstable_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then_with(|| self.lights[a.1].id.cmp(&self.lights[b.1].id))
        });
        candidates.truncate(max_active_budget);

        let total_selected = candidates.len();
        let fade_start = (total_selected * 4) / 5;
        let mut shadowed_used = 0usize;
        let mut out = Vec::with_capacity(total_selected);
        for (rank, (score, light_idx)) in candidates.into_iter().enumerate() {
            let light = &self.lights[light_idx];
            let casts_shadow = light.shadow_eligible && shadowed_used < max_shadowed_budget;
            if casts_shadow {
                shadowed_used += 1;
            }
            let smooth_gain = if total_selected <= 4 || rank < fade_start {
                1.0
            } else {
                let span = (total_selected - fade_start).max(1) as f32;
                let t = (rank - fade_start) as f32 / span;
                (1.0 - 0.55 * t * t).clamp(0.35, 1.0)
            };
            out.push(SelectedNeeAtLight {
                light_index: light_idx,
                light_id: light.id,
                importance_weight: score,
                casts_shadow,
                smooth_gain,
            });
        }
        out
    }

    /// Hierarchical stochastic NEE-AT light sampler (`u in [0, 1)`) returning `(light_index, pdf)`,
    /// directly reusable by optional path-traced (`solari`) lighting passes.
    pub fn sample_nee_at_light(
        &self,
        shading_pos: Vec3,
        shading_normal: Vec3,
        u: f32,
    ) -> Option<(usize, f32)> {
        if self.nodes.is_empty() || self.lights.is_empty() {
            return None;
        }
        let nrm = shading_normal.normalize_or(Vec3::Y);
        let mut u_rem = u.clamp(0.0, 0.999_999);
        let mut pdf = 1.0_f32;
        let mut cur_idx = 0usize;

        for _ in 0..64 {
            let node = self.nodes.get(cur_idx)?;
            if let Some((start, end)) = node.leaf_range() {
                let clamped_end = end.min(self.lights.len());
                if start >= clamped_end {
                    return None;
                }
                let mut total_w = 0.0_f32;
                for light in &self.lights[start..clamped_end] {
                    total_w += Self::light_importance(light, shading_pos, nrm);
                }
                if total_w <= 0.0 {
                    let count = clamped_end - start;
                    let pick = ((u_rem * count as f32) as usize).min(count - 1);
                    return Some((start + pick, pdf / count as f32));
                }
                let mut accum = 0.0_f32;
                for (offset, light) in self.lights[start..clamped_end].iter().enumerate() {
                    let idx = start + offset;
                    let w = Self::light_importance(light, shading_pos, nrm) / total_w;
                    accum += w;
                    if u_rem <= accum || idx + 1 == clamped_end {
                        return Some((idx, pdf * w.max(1e-6)));
                    }
                }
                return Some((clamped_end - 1, pdf));
            }
            let (left, right) = node.children()?;
            let wl = self.nodes.get(left).map_or(0.0, |n| {
                Self::node_importance_upper_bound(n, shading_pos, nrm)
            });
            let wr = self.nodes.get(right).map_or(0.0, |n| {
                Self::node_importance_upper_bound(n, shading_pos, nrm)
            });
            let w_sum = wl + wr;
            let p_left = if w_sum > 0.0 { wl / w_sum } else { 0.5 };
            if u_rem < p_left {
                pdf *= p_left.max(1e-6);
                u_rem = (u_rem / p_left.max(1e-6)).clamp(0.0, 0.999_999);
                cur_idx = left;
            } else {
                let p_right = (1.0 - p_left).max(1e-6);
                pdf *= p_right;
                u_rem = ((u_rem - p_left) / p_right).clamp(0.0, 0.999_999);
                cur_idx = right;
            }
        }
        None
    }

    /// Evaluate live multi-strata stochastic NEE-AT nocturnal bounce irradiance around
    /// `(shading_pos, shading_normal)` via [`Self::sample_nee_at_light`] with zero heap
    /// allocations. Returns `(normalized_linear_rgb, bounded_lux)`.
    pub fn evaluate_live_nocturnal_nee_at_bounce(
        &mut self,
        shading_pos: Vec3,
        shading_normal: Vec3,
        strata: usize,
        phase_offset: f32,
    ) -> (Vec3, f32) {
        if self.nodes.is_empty() || self.lights.is_empty() {
            self.last_nee_at_bounce_rgb = Vec3::ZERO;
            self.last_nee_at_bounce_lux = 0.0;
            self.last_nee_at_sample_count = 0;
            return (Vec3::ZERO, 0.0);
        }
        let n = strata.clamp(1, 8);
        let inv_n = 1.0 / n as f32;
        let phase = phase_offset.rem_euclid(1.0);
        let mut accum_rgb = Vec3::ZERO;
        let mut accum_lux = 0.0_f32;
        let mut hits = 0_u32;
        for i in 0..n {
            let u = ((i as f32 + 0.5) * inv_n + phase).fract();
            if let Some((idx, pdf)) = self.sample_nee_at_light(shading_pos, shading_normal, u)
                && let Some(light) = self.lights.get(idx)
                && light.powered
            {
                let d2 = (light.position - shading_pos).length_squared();
                let range_cut =
                    smoothstep_f32(light.range_m * 4.5, light.range_m * 0.75, d2.sqrt());
                // Inverse-square estimator divided by discrete sample pdf, conservatively clamped against fireflies.
                let contrib_lux = ((light.flux_lumens / (4.0 * PI * (d2 + 9.0))) * range_cut
                    / pdf.max(0.02))
                .clamp(0.0, 220.0);
                let lin = light.color.to_linear();
                accum_rgb += Vec3::new(lin.red, lin.green, lin.blue) * contrib_lux;
                accum_lux += contrib_lux;
                hits += 1;
            }
        }
        let avg_lux = (accum_lux * inv_n).clamp(0.0, 220.0);
        let norm_rgb = if accum_lux > 1e-4 {
            let max_c = accum_rgb.x.max(accum_rgb.y).max(accum_rgb.z).max(1e-4);
            (accum_rgb / max_c).clamp(Vec3::ZERO, Vec3::ONE)
        } else {
            Vec3::ZERO
        };
        self.last_nee_at_bounce_rgb = norm_rgb;
        self.last_nee_at_bounce_lux = avg_lux;
        self.last_nee_at_sample_count = hits;
        (norm_rgb, avg_lux)
    }
}

#[derive(Component, Clone, Copy, Debug)]
pub struct StreetLamp {
    pub base_intensity: f32,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct NightWindowLamp {
    pub base_intensity: f32,
}

#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct ManagedStreetLamp {
    point: Point,
    smooth_gain: f32,
    flux_scale: f32,
    casts_shadow: bool,
    powered: bool,
}

#[derive(Resource, Default)]
struct StreetLampPool {
    origin: Option<Point>,
    anchor_chunk: Option<worldgen::ChunkCoord>,
    curbside_count: usize,
    window_lamp_count: usize,
    utility_epoch: u64,
    last_cam_pos: Option<Vec3>,
    last_cam_fwd: Option<Vec3>,
    last_shadow_budget: usize,
    traffic_refresh_counter: u32,
    applied_nee_bounce: bool,
    last_enclosed_indoor: bool,
    pending_pool_apply: bool,
    entities: Vec<Entity>,
}

const MAX_VENUE_PLAQUES: usize = 32;
/// Maximum `q013_sku_batch` non-grid retail shelf chunk meshes rebuilt per frame in
/// [`sync_venue_visuals`], capping main-thread stock-refresh cost to `<= 1` chunk/frame.
pub const MAX_SKU_BATCH_REBUILDS_PER_FRAME: usize = 1;

/// Composite dirty-tracking key for [`VenueVisualSync`] (`quarter_hour`, `stock_revision`,
/// `utility_epoch`, and viewer anchor chunk/origin). Zero steady-state allocations when unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VenueVisualSyncKey {
    pub quarter_hour: u16,
    pub stock_revision: u64,
    pub utility_epoch: u64,
    pub anchor_chunk: worldgen::ChunkCoord,
    pub origin: Point,
}

/// Dirty-driven visual synchronization state for live `OPEN`/`CLOSED` venue plaques and
/// active-chunk non-grid `q013_sku_batch` retail shelf refreshes.
#[derive(Resource, Default)]
pub struct VenueVisualSync {
    pub last_key: Option<VenueVisualSyncKey>,
    pub last_stock_revision: Option<u64>,
    pending_sku_revision: Option<u64>,
    rebuilt_sku_chunks_for_rev: Vec<worldgen::ChunkCoord>,
    open_material: Option<Handle<StandardMaterial>>,
    closed_material: Option<Handle<StandardMaterial>>,
    plaque_mesh: Option<Handle<Mesh>>,
    plaque_pool: Vec<Entity>,
}

#[derive(Component)]
struct VenueStatusPlaqueSlot;

/// Compute a compact bitmask epoch over `3x3` nearby chunk anchors' power/water utility states
/// so any district power or water toggle immediately invalidates [`VenueVisualSync`].
pub fn compute_utility_epoch(world: &sandbox_world::Sandbox, center: Point) -> u64 {
    let chunk = center.chunk();
    let mut bits = 0_u64;
    let mut shift = 0_u32;
    for dz in -1..=1 {
        for dx in -1..=1 {
            let probe = worldgen::ChunkCoord::new(chunk.x + dx, chunk.y + dz).origin();
            let status = world.district_utilities_at(probe);
            if status.power_on {
                bits |= 1_u64 << shift;
            }
            if status.water_on {
                bits |= 1_u64 << (shift + 1);
            }
            shift += 2;
        }
    }
    let player_status = world.district_utilities_at(center);
    if player_status.power_on {
        bits |= 1_u64 << 32;
    }
    if player_status.water_on {
        bits |= 1_u64 << 33;
    }
    bits
}

/// Determine whether a venue should visually display `OPEN` (true) or `CLOSED` (false) given
/// live utility power, economy venue snapshot staffing/hours, and `Sandbox::is_venue_open_and_staffed`.
pub fn venue_is_open_visual(
    world: &sandbox_world::Sandbox,
    site: Point,
    minute: u16,
    supply: &sandbox_world::economy::WorldSupplySnapshot,
) -> bool {
    if !world.district_utilities_at(site).power_on {
        return false;
    }
    if let Some(v) = supply
        .venues
        .iter()
        .find(|v| v.site.x.abs_diff(site.x) <= 6 && v.site.y.abs_diff(site.y) <= 6)
    {
        return v.open_now && v.staffed_now;
    }
    world.is_venue_open_and_staffed(site, minute)
}

/// Compute exterior window lamp intensity multiplier (`0.0..=1.0`) from circadian interior lamp
/// activation, district utility power, and venue open/closed status.
pub fn exterior_venue_window_gain(
    interior_lamps_on: bool,
    power_on: bool,
    venue_open: bool,
) -> f32 {
    if !interior_lamps_on || !power_on {
        return 0.0;
    }
    if venue_open { 1.0 } else { 0.16 }
}

/// Live computed lighting and atmospheric telemetry for the current `WorldClock` + `WeatherState`.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct CircadianLightingState {
    pub minute_of_day: u16,
    pub daylight_factor: f32,
    pub sun_elevation_deg: f32,
    pub sun_azimuth_deg: f32,
    pub sun_direction: Vec3,
    pub sun_illuminance: f32,
    pub sun_color: Color,
    pub ambient_brightness: f32,
    pub ambient_color: Color,
    pub atmosphere_ibl_intensity: f32,
    pub exposure_ev100: f32,
    pub fog_color: Color,
    pub fog_visibility_m: f32,
    pub streetlights_on: bool,
    pub street_lamp_factor: f32,
    pub interior_lamps_on: bool,
    pub power_on: bool,
    pub ambient_temp_c: f32,
    pub weather_kind: WeatherKind,
    pub season: Season,
    pub studio_override: bool,
}

impl CircadianLightingState {
    /// Approximate indirect daylight under tree cover. Scale the fill by
    /// irradiance on a horizontal surface and retain the metered exposure.
    fn with_sky_fill(mut self, outdoors: bool) -> Self {
        if outdoors && !self.studio_override {
            let upward = self.sun_elevation_deg.to_radians().sin().max(0.0);
            self.ambient_brightness += 0.062 * self.sun_illuminance * upward;
        }
        self
    }
}

impl Default for CircadianLightingState {
    fn default() -> Self {
        compute_circadian_lighting(
            WorldClock::default(),
            WeatherState {
                kind: WeatherKind::Clear,
                season: Season::Spring,
                season_day: 90,
                ambient_temp_c_tenths: 165,
                wind_exposure: 200,
                precipitation: 0,
                precipitation_state: PrecipitationState::None,
                solar_aspect_deg: 180,
                insolation: 850,
                lake_moderation: 0,
                runoff_factor: 400,
                moisture: 400,
            },
            QualityTier::Balanced,
            None,
            false,
            true,
        )
    }
}

#[derive(Resource, Default)]
struct AtmosphereProbeThrottle {
    cached_generators: std::collections::HashMap<Entity, GeneratedEnvironmentMapLight>,
    last_baked_sig: Option<(f32, f32, WeatherKind, bool)>,
    pending_bake_frames: u8,
}

/// Returns `true` when sun direction or weather regime shifted enough to justify re-convolving
/// the dynamic `AtmosphereEnvironmentMapLight` radiance + irradiance cubemaps.
pub fn should_refresh_atmosphere_cubemap(
    prev: Option<(f32, f32, WeatherKind, bool)>,
    state: &CircadianLightingState,
) -> bool {
    let Some((prev_elev, prev_az, prev_weather, prev_studio)) = prev else {
        return true;
    };
    if prev_weather != state.weather_kind || prev_studio != state.studio_override {
        return true;
    }
    if (state.sun_elevation_deg - prev_elev).abs() >= 1.25 {
        return true;
    }
    let az_delta = (state.sun_azimuth_deg - prev_az + 180.0).rem_euclid(360.0) - 180.0;
    az_delta.abs() >= 2.5
}

/// Physical aerial perspective `(FogFalloff, fog_alpha)` preserving crisp `< 2%` foreground
/// clarity across `0–450 m` (protecting CIE Lab `b*` and Q-019 shadow floor) while grading
/// `0.5–20 km` Ring 3 / Ring 4 skylines and peaks into readable blue-grey horizon silhouettes.
pub fn compute_aerial_perspective_fog(
    weather: WeatherKind,
    daylight_factor: f32,
    geology_v3: bool,
    archviz: bool,
    indoors: bool,
) -> (FogFalloff, f32) {
    if archviz && indoors {
        return (
            FogFalloff::Linear {
                start: 100_000.0,
                end: 200_000.0,
            },
            0.0,
        );
    }
    let day = daylight_factor.clamp(0.0, 1.0);
    let (base_density, max_alpha) = match weather {
        WeatherKind::Clear | WeatherKind::ColdSnap => {
            if geology_v3 {
                (lerp(0.00016, 0.00013, day), 0.82)
            } else {
                (lerp(0.00030, 0.00025, day), 0.86)
            }
        }
        WeatherKind::Overcast => {
            if geology_v3 {
                (0.00028, 0.88)
            } else {
                (0.00044, 0.90)
            }
        }
        WeatherKind::Rain => (if geology_v3 { 0.00038 } else { 0.00054 }, 0.86),
        WeatherKind::Storm => (if geology_v3 { 0.00115 } else { 0.00155 }, 0.95),
        WeatherKind::Fog => (if geology_v3 { 0.00220 } else { 0.00310 }, 0.97),
    };
    let density = if archviz {
        base_density * 1.05
    } else {
        base_density
    };
    (FogFalloff::ExponentialSquared { density }, max_alpha)
}

/// Evaluate effective `[0.0, 1.0]` fog blend factor at `distance_m` for `(falloff, fog_alpha)`.
pub fn evaluate_fog_factor_at(falloff: &FogFalloff, fog_alpha: f32, distance_m: f32) -> f32 {
    let d = distance_m.max(0.0);
    let raw = match *falloff {
        FogFalloff::Linear { start, end } => {
            1.0 - ((end - d) / (end - start).max(1e-3)).clamp(0.0, 1.0)
        }
        FogFalloff::Exponential { density } => 1.0 - (-(d * density)).exp(),
        FogFalloff::ExponentialSquared { density } => {
            let x = d * density;
            1.0 - (-(x * x)).exp()
        }
        FogFalloff::Atmospheric { extinction, .. } => {
            let mean_ext = (extinction.x + extinction.y + extinction.z) / 3.0;
            1.0 - (-(d * mean_ext)).exp()
        }
    };
    (raw * fog_alpha.clamp(0.0, 1.0)).clamp(0.0, 1.0)
}

/// P18 (*Enshrouded*) pragmatic display-referred HDR & paper-white HUD calibration.
///
/// Anchors HUD typography & diffuse panels comfortably at `paper_white_nits` (`200.0 nit`) while
/// reserving smooth shoulder-rolled specular headroom up to `peak_scene_nits` (`1000.0 nit`) for
/// wet-paver glints and nocturnal street lanterns.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct HdrDisplayCalibration {
    pub paper_white_nits: f32,
    pub peak_scene_nits: f32,
    pub shoulder_rolloff_strength: f32,
}

impl Default for HdrDisplayCalibration {
    fn default() -> Self {
        Self {
            paper_white_nits: 200.0,
            peak_scene_nits: 1_000.0,
            shoulder_rolloff_strength: 0.65,
        }
    }
}

/// Evaluated display-referred HDR HUD scale and specular headroom at a given scene `EV100`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HdrPaperWhiteScale {
    /// Linear display-referred HUD luminance scale relative to 80-nit SDR white (`hud_target_nits / 80.0`).
    pub hud_paper_white_scale: f32,
    /// Anchored HUD paper-white luminance in nits (gently dark-adapted in deep night scenes).
    pub hud_target_nits: f32,
    /// Available specular headroom ratio above HUD paper-white (`peak_scene_nits / hud_target_nits`).
    pub specular_headroom_ratio: f32,
    /// Linear relative radiance knee above diffuse paper-white where shoulder compression engages.
    pub specular_shoulder_knee: f32,
    /// Specular boost applied to nocturnal lanterns & wet-paver glints within display HDR headroom.
    pub nocturnal_lantern_headroom_gain: f32,
}

impl HdrDisplayCalibration {
    /// Evaluate display-referred paper-white HUD anchoring and specular HDR headroom for `scene_ev100`.
    pub fn evaluate_hdr_paper_white_scale(&self, scene_ev100: f32) -> HdrPaperWhiteScale {
        let paper_white = self.paper_white_nits.clamp(80.0, 600.0);
        let peak_nits = self.peak_scene_nits.max(paper_white).clamp(80.0, 10_000.0);
        let rolloff = self.shoulder_rolloff_strength.clamp(0.05, 4.0);

        // Adapt smoothly between deep night (~7.0 EV100) and clear midday (~14.5 EV100) on HDR
        // displays (`peak_nits > paper_white`), keeping HUD typography within 90%..100% of
        // `paper_white_nits`. On SDR displays (`peak_nits <= paper_white`), HUD stays at full SDR white.
        let day_t = ((scene_ev100 - 7.0) / 7.5).clamp(0.0, 1.0);
        let has_hdr_headroom = peak_nits > paper_white + 1e-3;
        let hud_target_nits = if has_hdr_headroom {
            paper_white * (0.90 + 0.10 * day_t)
        } else {
            paper_white
        };
        let hud_paper_white_scale = hud_target_nits / 80.0;
        let specular_headroom_ratio = if has_hdr_headroom {
            (peak_nits / hud_target_nits).max(1.0)
        } else {
            1.0
        };
        let headroom_excess = (specular_headroom_ratio - 1.0).max(0.0);
        let specular_shoulder_knee = 1.0 + headroom_excess / (1.0 + rolloff);
        let nocturnal_lantern_headroom_gain =
            1.0 + headroom_excess.min(4.0) * 0.18 * (1.0 - 0.55 * day_t);

        HdrPaperWhiteScale {
            hud_paper_white_scale,
            hud_target_nits,
            specular_headroom_ratio,
            specular_shoulder_knee,
            nocturnal_lantern_headroom_gain,
        }
    }

    /// Map linear scene radiance (`1.0` = diffuse paper-white) into display-referred nits using a
    /// C1 rational HDR shoulder strictly bounded below `peak_scene_nits`.
    pub fn compress_hdr_radiance_nits(&self, relative_radiance: f32, scene_ev100: f32) -> f32 {
        let r = relative_radiance.max(0.0);
        let eval = self.evaluate_hdr_paper_white_scale(scene_ev100);
        if r <= 1.0 {
            return r * eval.hud_target_nits;
        }
        let peak_nits = self
            .peak_scene_nits
            .max(eval.hud_target_nits)
            .clamp(80.0, 10_000.0);
        let max_excess = (peak_nits / eval.hud_target_nits - 1.0).max(0.0);
        if max_excess <= 1e-5 {
            return peak_nits;
        }
        let rolloff = self.shoulder_rolloff_strength.clamp(0.05, 4.0);
        let excess = r - 1.0;
        let compressed_excess = max_excess * excess / (excess + max_excess * (1.0 + 0.5 * rolloff));
        (eval.hud_target_nits * (1.0 + compressed_excess)).min(peak_nits)
    }
}

pub struct CircadianLightingPlugin;

impl Plugin for CircadianLightingPlugin {
    fn build(&self, app: &mut App) {
        if app.is_plugin_added::<AssetPlugin>()
            && !app.world().contains_resource::<Assets<ShaderBuffer>>()
        {
            app.init_asset::<ShaderBuffer>();
            app.allow_ambiguous_resource::<Assets<ShaderBuffer>>();
        }
        app.init_resource::<CircadianLightingState>()
            .init_resource::<HdrDisplayCalibration>()
            .init_resource::<SmoothGiTensorTrainResource>()
            .init_resource::<AdaptiveLightTree>()
            .init_resource::<StreetLampPool>()
            .init_resource::<AtmosphereProbeThrottle>()
            .init_resource::<VenueVisualSync>()
            .add_systems(
                Update,
                (
                    sync,
                    throttle_atmosphere_ibl_probes,
                    sync_street_lamp_pool,
                    sync_venue_visuals,
                )
                    .chain()
                    .in_set(SimSet::SyncViews)
                    .after(SyncParallelViews)
                    .run_if(resource_exists::<Expedition>)
                    .run_if(native_movie::fixed::gameplay_step),
            );
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        lerp(a[0], b[0], t),
        lerp(a[1], b[1], t),
        lerp(a[2], b[2], t),
    ]
}

fn weather_lux_scale(kind: WeatherKind, insolation: u16) -> f32 {
    let base = match kind {
        WeatherKind::Clear => 1.0,
        WeatherKind::ColdSnap => 0.92,
        WeatherKind::Overcast => 0.34,
        WeatherKind::Fog => 0.28,
        WeatherKind::Rain => 0.23,
        WeatherKind::Storm => 0.14,
    };
    let insolation_norm = (f32::from(insolation) / 1000.0).clamp(0.0, 1.0);
    base * (0.55 + 0.45 * insolation_norm)
}

fn weather_fog_visibility(kind: WeatherKind, day_presence: f32) -> f32 {
    let clear_vis = lerp(190.0, 360.0, day_presence);
    match kind {
        WeatherKind::Clear | WeatherKind::ColdSnap => clear_vis,
        WeatherKind::Overcast => clear_vis.min(220.0),
        WeatherKind::Rain => 145.0,
        WeatherKind::Storm => 92.0,
        WeatherKind::Fog => 52.0,
    }
}

/// Pure deterministic computation of sun arc, lux, Kelvin color, atmosphere IBL, exposure,
/// fog visibility, and streetlight/interior lamp state from `WorldClock` + `WeatherState`.
pub fn compute_circadian_lighting(
    clock: WorldClock,
    weather: WeatherState,
    tier: QualityTier,
    studio_sunlight: Option<Vec3>,
    below_street: bool,
    power_on: bool,
) -> CircadianLightingState {
    let minute = clock.minute_of_day % 1_440;
    let hour = f32::from(minute) / 60.0;
    let daylight_factor = clock.daylight_factor();

    // Solar elevation peaks at 13:00 (+61.7 deg), crosses horizon around 06:00 & 20:00,
    // and reaches -36.3 deg at 01:00.
    let noon_angle = ((hour - 13.0) / 24.0) * TAU;
    let sun_elevation_deg = ((noon_angle.cos() + 0.26) * 49.0).clamp(-38.0, 62.0);
    let sun_azimuth_deg = (((hour - 6.0) / 24.0) * 360.0 + 90.0).rem_euclid(360.0);

    let shadow_elev_deg = if sun_elevation_deg >= 0.0 {
        sun_elevation_deg.clamp(6.0, 75.0)
    } else {
        (-sun_elevation_deg).clamp(18.0, 48.0)
    };
    let elev_rad = shadow_elev_deg.to_radians();
    let az_rad = sun_azimuth_deg.to_radians() - FRAC_PI_2;
    let sun_direction = if let Some(studio) = studio_sunlight {
        studio.normalize_or(Vec3::new(-0.47, 0.78, 0.37))
    } else {
        Vec3::new(
            elev_rad.cos() * az_rad.sin(),
            elev_rad.sin(),
            elev_rad.cos() * az_rad.cos(),
        )
        .normalize()
    };

    // Normalized solar presence across twilight -> day -> twilight -> night.
    let solar_presence = ((sun_elevation_deg + 6.0) / 36.0).clamp(0.0, 1.0);
    // Smooth twilight fill curve: deep night (<= -6 deg, ~20:30..05:30) stays at 0.0 for rich
    // dark twilight/night contrast while 07:16 dawn (+16 deg) reaches full sky-bounce fill (1.0).
    let night_to_dawn_fill = smoothstep_f32(-6.0, 14.0, sun_elevation_deg);
    let horizon_warmth = (1.0 - ((sun_elevation_deg - 4.0).abs() / 16.0)).clamp(0.0, 1.0);

    let weather_scale = weather_lux_scale(weather.kind, weather.insolation);
    let elev_lux_curve = (sun_elevation_deg.max(0.0) / 56.0)
        .clamp(0.0, 1.0)
        .powf(0.62);
    let day_lux = tier.sun_illuminance() * elev_lux_curve * weather_scale;
    let base_moonlight_lux = match weather.kind {
        WeatherKind::Clear | WeatherKind::ColdSnap => 34.0,
        WeatherKind::Overcast | WeatherKind::Fog => 28.0,
        WeatherKind::Rain | WeatherKind::Storm => 26.0,
    };
    let moonlight_lux = if sun_elevation_deg < 0.0 {
        base_moonlight_lux
    } else {
        lerp(
            base_moonlight_lux,
            0.0,
            (sun_elevation_deg / 6.0).clamp(0.0, 1.0),
        )
    };
    let sun_illuminance = if below_street {
        270.0
    } else if sun_elevation_deg <= -2.0 {
        moonlight_lux
    } else {
        day_lux.max(moonlight_lux)
    };

    // Kelvin color temperature ramp: warm dawn/dusk amber -> daylight 5600K -> deep midnight indigo.
    // Deep nocturnal moonlight chromaticity keeps `Atmosphere::earth` a rich midnight indigo sky
    // while giving subtle moonlit cornice modeling across rooflines.
    let noon_rgb = [1.0, 0.95, 0.88];
    let golden_rgb = [1.0, 0.69, 0.42];
    let night_rgb = [0.08, 0.12, 0.22];
    let storm_tint = [0.80, 0.86, 0.95];

    let day_rgb = lerp_rgb(noon_rgb, golden_rgb, horizon_warmth * 0.88);
    let mut sun_rgb = lerp_rgb(night_rgb, day_rgb, solar_presence);
    if matches!(
        weather.kind,
        WeatherKind::Overcast | WeatherKind::Rain | WeatherKind::Storm | WeatherKind::Fog
    ) && solar_presence > 0.1
    {
        sun_rgb = lerp_rgb(sun_rgb, storm_tint, 0.42);
    }
    let sun_color = Color::srgb(sun_rgb[0], sun_rgb[1], sun_rgb[2]);

    // Rich cool-sky shadow bounce contrasts warm sunlight on clear days; deep indigo nocturnal
    // ambient (`42..56`) keeps dark masonry & streets rich without flat grey twilight washout
    // while Rain trims diffuse overcast haze so dark wet stone & glossy puddles pop crisply.
    let ambient_rgb = match weather.kind {
        WeatherKind::Overcast | WeatherKind::Fog => {
            lerp_rgb([0.22, 0.28, 0.42], [0.82, 0.87, 0.95], night_to_dawn_fill)
        }
        WeatherKind::Rain | WeatherKind::Storm => {
            lerp_rgb([0.20, 0.26, 0.40], [0.64, 0.72, 0.86], night_to_dawn_fill)
        }
        _ => lerp_rgb([0.24, 0.30, 0.46], [0.74, 0.86, 1.00], night_to_dawn_fill),
    };
    let ambient_color = Color::srgb(ambient_rgb[0], ambient_rgb[1], ambient_rgb[2]);
    let ambient_brightness = lerp(74.0, 1_080.0, night_to_dawn_fill)
        * match weather.kind {
            WeatherKind::Storm => lerp(0.80, 0.62, night_to_dawn_fill),
            WeatherKind::Rain => lerp(0.92, 0.68, night_to_dawn_fill),
            WeatherKind::Fog => lerp(0.82, 1.04, night_to_dawn_fill),
            WeatherKind::Overcast => lerp(1.12, 1.18, night_to_dawn_fill),
            _ => lerp(1.04, 1.18, night_to_dawn_fill),
        };

    let ibl_cloud_boost = match weather.kind {
        WeatherKind::Overcast | WeatherKind::Fog => lerp(0.96, 1.12, night_to_dawn_fill),
        WeatherKind::Rain => lerp(0.90, 0.64, night_to_dawn_fill),
        WeatherKind::Storm => lerp(0.84, 0.60, night_to_dawn_fill),
        _ => 1.0,
    };
    let atmosphere_ibl_intensity = lerp(0.21, 1.62, night_to_dawn_fill) * ibl_cloud_boost;

    // Couple EV100 smoothly to effective scene luminance so overcast dawn/midday lift cleanly
    // while clear noon preserves texture relief and Rain retains rich wet-stone dynamic range.
    let peak_lux = tier.sun_illuminance().max(1.0);
    let effective_lux = (day_lux + ambient_brightness * 2.15).max(160.0);
    let lux_ev_offset = (effective_lux / (peak_lux + 840.0 * 1.20 * 2.15))
        .clamp(0.05, 1.0)
        .log2()
        * 0.56;
    let rain_ev_guard = if matches!(weather.kind, WeatherKind::Rain | WeatherKind::Storm) {
        0.48 * solar_presence
    } else {
        0.0
    };
    let clear_noon_ev = tier.sun_exposure_ev100() - 0.24;
    // Urban overcast cloud decks scatter ambient skyglow back down (`7.60 >= 7.55` EV100),
    // whereas clear/fog/storm nights sit at the RTX 4090 calibrated nocturnal sweet spot (`7.05`
    // EV100) so warm amber streetlamp pools pop against midnight indigo without crushing foreground actors.
    let night_ev = match weather.kind {
        WeatherKind::Overcast => 7.60,
        _ => 7.05,
    };
    let target_day_ev =
        (clear_noon_ev + lux_ev_offset + rain_ev_guard).clamp(night_ev + 0.85, clear_noon_ev);
    let exposure_ev100 = lerp(night_ev, target_day_ev, solar_presence.powf(0.45));

    let night_fog = match weather.kind {
        WeatherKind::Clear | WeatherKind::ColdSnap => [0.022, 0.032, 0.062],
        WeatherKind::Overcast | WeatherKind::Fog | WeatherKind::Rain | WeatherKind::Storm => {
            [0.020, 0.028, 0.052]
        }
    };
    let dawn_fog = [0.84, 0.67, 0.56];
    let day_fog = match weather.kind {
        WeatherKind::Clear | WeatherKind::ColdSnap => [0.68, 0.77, 0.87],
        WeatherKind::Overcast | WeatherKind::Rain => [0.58, 0.63, 0.70],
        WeatherKind::Storm => [0.42, 0.47, 0.55],
        WeatherKind::Fog => [0.74, 0.78, 0.82],
    };
    let twilight_day_fog = lerp_rgb(day_fog, dawn_fog, horizon_warmth * 0.55);
    let fog_rgb = lerp_rgb(night_fog, twilight_day_fog, night_to_dawn_fill);
    let fog_color = Color::srgba(fog_rgb[0], fog_rgb[1], fog_rgb[2], 1.0);
    let fog_visibility_m = weather_fog_visibility(weather.kind, solar_presence);

    let overcast_twilight = weather.kind == WeatherKind::Overcast && sun_elevation_deg < 18.0;
    let dark_streets = sun_elevation_deg < 8.0
        || overcast_twilight
        || matches!(
            weather.kind,
            WeatherKind::Rain | WeatherKind::Storm | WeatherKind::Fog
        );
    let streetlights_on = power_on && dark_streets;
    let street_lamp_factor = if streetlights_on {
        if matches!(
            weather.kind,
            WeatherKind::Rain | WeatherKind::Storm | WeatherKind::Fog
        ) {
            1.0
        } else if overcast_twilight {
            ((18.0 - sun_elevation_deg) / 10.0).clamp(0.75, 1.0)
        } else {
            ((8.0 - sun_elevation_deg) / 8.0).clamp(0.55, 1.0)
        }
    } else {
        0.0
    };
    let interior_lamps_on = power_on
        && (sun_elevation_deg < 14.0
            || matches!(
                weather.kind,
                WeatherKind::Overcast | WeatherKind::Rain | WeatherKind::Storm | WeatherKind::Fog
            ));

    CircadianLightingState {
        minute_of_day: minute,
        daylight_factor,
        sun_elevation_deg,
        sun_azimuth_deg,
        sun_direction,
        sun_illuminance,
        sun_color,
        ambient_brightness,
        ambient_color,
        atmosphere_ibl_intensity,
        exposure_ev100,
        fog_color,
        fog_visibility_m,
        streetlights_on,
        street_lamp_factor,
        interior_lamps_on,
        power_on,
        ambient_temp_c: weather.ambient_temp_c(),
        weather_kind: weather.kind,
        season: weather.season,
        studio_override: studio_sunlight.is_some(),
    }
}

#[inline]
fn apply_outdoor_smooth_gi_ambient(
    base_brightness: f32,
    base_color: Color,
    dx12_boost: f32,
    gi: SmoothGiLightingModulation,
) -> (f32, Color) {
    if !gi.active {
        return (base_brightness * dx12_boost, base_color);
    }
    let brightness = (base_brightness * gi.ambient_scale + gi.nocturnal_ambient_lift) * dx12_boost;
    let srgb = base_color.to_srgba();
    let m = gi.bounce_tint_mix.clamp(0.0, 0.20);
    let color = Color::srgb(
        lerp(srgb.red, gi.bounce_tint_srgb[0], m),
        lerp(srgb.green, gi.bounce_tint_srgb[1], m),
        lerp(srgb.blue, gi.bounce_tint_srgb[2], m),
    );
    (brightness, color)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn sync(
    expedition: Res<Expedition>,
    visuals: Option<Res<LaunchVisuals>>,
    tier_and_hdr: (Option<Res<QualityTier>>, Option<Res<HdrDisplayCalibration>>),
    view_assets: Option<Res<crate::ViewAssets>>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut lighting_and_gi: (
        ResMut<CircadianLightingState>,
        ResMut<SmoothGiTensorTrainResource>,
    ),
    mut applied_cache: (
        Local<Option<(CircadianLightingState, bool, bool)>>,
        Local<Option<SmoothGiLightingModulation>>,
    ),
    mut applied_bulb_gain: Local<Option<f32>>,
    mut sun_query: Query<
        (&mut DirectionalLight, &mut Transform),
        With<crate::assembly_view::subway::StreetSun>,
    >,
    mut camera_query: Query<
        (
            Option<&mut Exposure>,
            Option<&mut DistanceFog>,
            Option<&mut AtmosphereEnvironmentMapLight>,
            Option<&mut ColorGrading>,
            Option<&mut Bloom>,
            Option<&Transform>,
            Option<&mut VolumetricFog>,
        ),
        (
            With<Camera3d>,
            Without<crate::assembly_view::subway::StreetSun>,
        ),
    >,
    mut ambient: Option<ResMut<GlobalAmbientLight>>,
    dx12_compat: Option<Res<crate::assembly_view::quality::Dx12ForwardCompat>>,
    mut street_lamps: Query<
        (&StreetLamp, &mut PointLight),
        (Without<NightWindowLamp>, Without<ManagedStreetLamp>),
    >,
    mut window_lamps: Query<
        (&NightWindowLamp, &mut PointLight, Option<&GlobalTransform>),
        Without<StreetLamp>,
    >,
    added_street_lamps: Query<(), (Added<StreetLamp>, Without<ManagedStreetLamp>)>,
    added_window_lamps: Query<(), Added<NightWindowLamp>>,
) {
    let world = &expedition.world;
    let (quality, hdr_calibration) = tier_and_hdr;
    let (ref mut state, ref mut smooth_gi) = lighting_and_gi;
    let (ref mut applied, ref mut applied_gi) = applied_cache;
    let tier = quality.as_deref().copied().unwrap_or_default();
    let studio_sunlight = visuals.as_deref().and_then(|v| v.studio_sunlight);
    let below_street = subway::below_street(world);
    let legacy_indoors = world.active_building_plan().is_some();
    let archviz = expedition.is_archviz();
    let any_cam_world_xz = camera_query.iter().find_map(|(_, _, _, _, _, tf_opt, _)| {
        tf_opt.map(|tf| {
            [
                f64::from(expedition.render_origin.x) + f64::from(tf.translation.x),
                f64::from(expedition.render_origin.y) + f64::from(tf.translation.z),
            ]
        })
    });
    let cam_world_xz = archviz.then_some(any_cam_world_xz).flatten();
    let viewer_world_xz =
        any_cam_world_xz.unwrap_or([f64::from(world.player().x), f64::from(world.player().y)]);
    let indoors = crate::assembly_view::interior_light::is_viewer_or_camera_indoors(
        world,
        cam_world_xz,
        expedition.force_exterior,
    );
    let enclosed_archviz_indoor = indoors && archviz && !below_street;
    let power_on = world.district_utilities_at(world.player()).power_on;
    let minute = world.world_clock().minute_of_day % 1440;

    let next = compute_circadian_lighting(
        world.world_clock(),
        world.weather(),
        tier,
        studio_sunlight,
        below_street,
        power_on,
    )
    .with_sky_fill(!indoors && !below_street);
    let allow_outdoor_gi = !enclosed_archviz_indoor && !below_street && !next.studio_override;
    let gi_mod = smooth_gi.update_and_evaluate(
        world,
        viewer_world_xz,
        minute,
        next.season,
        next.weather_kind,
        next.sun_elevation_deg,
        allow_outdoor_gi,
    );
    let gi_unchanged = applied_gi
        .as_ref()
        .is_some_and(|prev| prev.approx_eq(&gi_mod, 1e-3));
    let street_ev_scale = 2.0_f32.powf(next.exposure_ev100 - 5.5).clamp(1.0, 48.0);
    let hdr_eval = hdr_calibration
        .as_deref()
        .copied()
        .unwrap_or_default()
        .evaluate_hdr_paper_white_scale(next.exposure_ev100);
    let desired_bulb_gain =
        next.street_lamp_factor * street_ev_scale * hdr_eval.nocturnal_lantern_headroom_gain;
    if applied.as_ref() == Some(&(next, indoors, archviz))
        && gi_unchanged
        && applied_bulb_gain.is_some_and(|prev| (prev - desired_bulb_gain).abs() < 1e-2)
        && added_street_lamps.is_empty()
        && added_window_lamps.is_empty()
    {
        return;
    }
    **applied = Some((next, indoors, archviz));
    **applied_gi = Some(gi_mod);
    **state = next;

    if let Ok((mut light, mut transform)) = sun_query.single_mut()
        && !below_street
        && !next.studio_override
    {
        if (light.illuminance - next.sun_illuminance).abs() > 1.0 {
            light.illuminance = next.sun_illuminance;
        }
        if light.color != next.sun_color {
            light.color = next.sun_color;
        }
        let dist = 48.0;
        let next_tf =
            Transform::from_translation(next.sun_direction * dist).looking_at(Vec3::ZERO, Vec3::Y);
        if !transform.translation.abs_diff_eq(next_tf.translation, 1e-3)
            || !transform.rotation.abs_diff_eq(next_tf.rotation, 1e-3)
        {
            *transform = next_tf;
        }
    }

    if let Some(ref mut global_ambient) = ambient
        && !next.studio_override
    {
        let dx12_boost = if dx12_compat.as_deref().is_some_and(|c| c.0) {
            1.45
        } else {
            1.0
        };
        let (target_brightness, target_ambient_color) = if enclosed_archviz_indoor {
            // Keep enclosed roofed ArchViz rooms free of outdoor fog haze while providing soft
            // warm-neutral bounce (`95..135`) so walnut chairs, oak wainscot, parquet, art, and
            // seated diners stay richly legible around shadowed ~2700K pendant pools (0% crush).
            (
                (next.ambient_brightness * 0.13).clamp(95.0, 135.0) * dx12_boost,
                Color::srgb(0.68, 0.72, 0.80),
            )
        } else {
            apply_outdoor_smooth_gi_ambient(
                next.ambient_brightness,
                next.ambient_color,
                dx12_boost,
                gi_mod,
            )
        };
        if (global_ambient.brightness - target_brightness).abs() > 0.5 {
            global_ambient.brightness = target_brightness;
        }
        if global_ambient.color != target_ambient_color {
            global_ambient.color = target_ambient_color;
        }
    }

    if !next.studio_override {
        let dir_color = Color::srgba(
            next.sun_color.to_srgba().red,
            next.sun_color.to_srgba().green,
            next.sun_color.to_srgba().blue,
            if enclosed_archviz_indoor {
                0.0
            } else if next.daylight_factor > 0.1 {
                0.32
            } else {
                0.02
            },
        );
        // Physical exponential-squared aerial perspective: keeps 0–450 m foreground crisp (< 1.8%
        // haze on clear days, preserving CIE Lab b* and Q-019 shadow floor) while rendering
        // 0.5–20 km Ring 3 / Ring 4 skylines, peaks, and bridges as readable blue-grey silhouettes.
        let geology_v3 = matches!(
            world.worldgen(),
            WorldSource::Region(r) if r.features().geology_v3
        );
        let (next_falloff, fog_alpha) = compute_aerial_perspective_fog(
            next.weather_kind,
            next.daylight_factor,
            geology_v3,
            archviz,
            indoors,
        );
        let fog_srgba = next.fog_color.to_srgba();
        let modulated_fog_color =
            Color::srgba(fog_srgba.red, fog_srgba.green, fog_srgba.blue, fog_alpha);
        let dusk = (1.0 - next.daylight_factor).clamp(0.0, 1.0);
        let golden = (1.0 - ((next.sun_elevation_deg - 10.0).abs() / 12.0)).clamp(0.0, 1.0)
            * (1.0 - dusk * 0.45);
        let wet_rain = matches!(next.weather_kind, WeatherKind::Rain | WeatherKind::Storm);
        let misty = matches!(next.weather_kind, WeatherKind::Overcast | WeatherKind::Fog);
        let target_vol_ambient = if enclosed_archviz_indoor {
            0.0
        } else if wet_rain {
            0.03
        } else {
            0.08
        };
        let target_ibl = if enclosed_archviz_indoor {
            (next.atmosphere_ibl_intensity * 0.16).clamp(0.18, 0.26)
        } else if gi_mod.active {
            next.atmosphere_ibl_intensity * gi_mod.ibl_scale + gi_mod.nocturnal_ibl_lift
        } else {
            next.atmosphere_ibl_intensity
        };
        // Enclosed ArchViz interiors calibrate exposure (`7.70..8.05`) cleanly for ~2700K shadowed
        // hero pendants with zero fog veil and zero dark-wood black crush; legacy ISO cutaways keep
        // their gentle midday lift.
        let target_ev = if enclosed_archviz_indoor {
            (next.exposure_ev100 - 0.20).clamp(7.70, 8.05)
        } else if legacy_indoors && !below_street {
            next.exposure_ev100 - 0.32 * next.daylight_factor
        } else {
            next.exposure_ev100
        };
        let (
            target_temp,
            target_sat,
            target_mid_contrast,
            target_shadow_contrast,
            target_shadow_gain,
            target_shadow_sat,
            target_bloom,
        ) = if enclosed_archviz_indoor {
            (0.014, 1.08, 1.08, 1.03, 1.02, 1.04, 0.11)
        } else {
            let temp = 0.012 + 0.030 * golden + if indoors { 0.018 * dusk } else { -0.022 * dusk }
                - if misty { 0.010 } else { 0.0 };
            let sat = 1.09 + 0.04 * golden + if wet_rain { 0.05 } else { 0.0 }
                - if misty { 0.03 } else { 0.0 }
                - if indoors { 0.0 } else { 0.02 * dusk };
            let mid_c = 1.10 + 0.03 * golden + 0.03 * dusk + if wet_rain { 0.04 } else { 0.0 }
                - if misty { 0.02 } else { 0.0 };
            let sh_c = if wet_rain && dusk < 0.35 {
                1.05
            } else {
                lerp(1.03, 1.06, dusk)
            };
            let sh_g = if wet_rain && dusk < 0.35 {
                1.00
            } else {
                lerp(1.00, 1.00, dusk) + 0.02 * golden
            };
            let sh_s = 1.03 + 0.03 * dusk + if wet_rain { 0.03 } else { 0.0 };
            let bloom = 0.09 + 0.020 * golden + 0.055 * dusk;
            (temp, sat, mid_c, sh_c, sh_g, sh_s, bloom)
        };
        // A contrast curve pivoted at 0.5 subtracts (contrast - 1) / 2
        // from black. Keep that endpoint fixed outdoors. Otherwise a backlit
        // blade or a bark crease can lose all its diffuse sky response.
        let (shadow_lift, night_vision) = if indoors || below_street {
            (0.0, 0.0)
        } else {
            (
                0.5 * (target_shadow_contrast - 1.0) * target_shadow_gain,
                smoothstep_f32(0.45, 0.74, dusk),
            )
        };
        for (exposure, fog, ibl, grading, bloom, _, vol_fog) in &mut camera_query {
            if let Some(mut exp) = exposure
                && (exp.ev100 - target_ev).abs() > 1e-3
            {
                exp.ev100 = target_ev;
            }
            if let Some(mut fog) = fog {
                fog.color = modulated_fog_color;
                fog.directional_light_color = dir_color;
                fog.falloff = next_falloff.clone();
            }
            if let Some(mut vf) = vol_fog
                && (vf.ambient_intensity - target_vol_ambient).abs() > 1e-4
            {
                vf.ambient_intensity = target_vol_ambient;
            }
            if let Some(mut env_ibl) = ibl
                && (env_ibl.intensity - target_ibl).abs() > 1e-3
            {
                env_ibl.intensity = target_ibl;
            }
            if let Some(mut grade) = grading {
                grade.global.temperature = target_temp;
                grade.global.post_saturation = target_sat;
                grade.midtones.contrast = target_mid_contrast;
                grade.shadows.contrast = target_shadow_contrast;
                grade.shadows.gain = target_shadow_gain;
                grade.shadows.lift = shadow_lift;
                grade.shadows.gamma = 1.0 + 0.018 * night_vision;
                grade.shadows.saturation = target_shadow_sat;
            }
            if let Some(mut bloom) = bloom
                && (bloom.intensity - target_bloom).abs() > 1e-3
            {
                bloom.intensity = target_bloom;
            }
        }
    }

    let street_gain = next.street_lamp_factor;
    if let (Some(assets), Some(mats)) = (view_assets.as_deref(), materials.as_deref_mut()) {
        crate::assembly_view::surfaces::apply_weather_wetness(assets, mats, next.weather_kind);
        if let Some(mut bulb_mat) = mats.get_mut(&assets.lamp_bulb) {
            // Warm 2400K incandescent amber filament chromaticity scaled gently with EV100 so
            // sconce/lantern globes glow rich golden-amber instead of blowing into white cubes.
            let glow = desired_bulb_gain;
            bulb_mat.emissive = LinearRgba::rgb(16.0 * glow, 7.0 * glow, 1.5 * glow);
            *applied_bulb_gain = Some(desired_bulb_gain);
        }
    }
    let dawn_lumen_boost = street_lamp_exposure_boost(next.exposure_ev100);
    for (lamp, mut light) in &mut street_lamps {
        let target = lamp.base_intensity * street_gain * dawn_lumen_boost;
        if (light.intensity - target).abs() > 1e-2 {
            light.intensity = target;
        }
    }

    let origin = expedition.render_origin;
    for (lamp, mut light, gtf_opt) in &mut window_lamps {
        let (lamp_power, lamp_open) = if let Some(gtf) = gtf_opt {
            let t = gtf.translation();
            let pt = Point::new(origin.x + t.x.round() as i32, origin.y + t.z.round() as i32);
            (
                world.district_utilities_at(pt).power_on,
                world.is_venue_open_and_staffed(pt, minute),
            )
        } else {
            (next.power_on, true)
        };
        let window_gain = exterior_venue_window_gain(next.interior_lamps_on, lamp_power, lamp_open);
        let target = lamp.base_intensity * window_gain;
        if (light.intensity - target).abs() > 1e-2 {
            light.intensity = target;
        }
    }
}

fn street_lamp_exposure_boost(exposure_ev100: f32) -> f32 {
    // Preserve <= 38_000 lm (under the 60_000 lm cap) during night scenes while keeping warm
    // street pools readable underfoot during bright overcast twilight (EV100 ~ 9.5..10.3).
    2.0_f32.powf(exposure_ev100 - 8.2).clamp(1.0, 5.5)
}

/// Throttle Bevy's per-frame `GeneratedEnvironmentMapLight` 8-mip GGX radiance + SH irradiance
/// GPU compute convolution (`~0.57 ms/frame`) so it runs only during initial warmup and when
/// sun direction or weather regime shifts meaningfully, while keeping `EnvironmentMapLight`
/// intensity live every frame with zero extra `Assets<Image>` allocations.
fn throttle_atmosphere_ibl_probes(
    mut commands: Commands,
    state: Res<CircadianLightingState>,
    mut throttle: ResMut<AtmosphereProbeThrottle>,
    mut cameras: Query<
        (
            Entity,
            &AtmosphereEnvironmentMapLight,
            Option<&GeneratedEnvironmentMapLight>,
            Option<&mut EnvironmentMapLight>,
        ),
        With<Camera3d>,
    >,
) {
    if cameras.is_empty() {
        return;
    }
    if should_refresh_atmosphere_cubemap(throttle.last_baked_sig, &state) {
        throttle.last_baked_sig = Some((
            state.sun_elevation_deg,
            state.sun_azimuth_deg,
            state.weather_kind,
            state.studio_override,
        ));
        throttle.pending_bake_frames = 3;
    }

    let mut any_ready = false;
    for (entity, atmo_ibl, gen_ibl, env_ibl) in &mut cameras {
        if let Some(gen_light) = gen_ibl {
            throttle
                .cached_generators
                .entry(entity)
                .or_insert_with(|| gen_light.clone());
        }
        let Some(mut env_light) = env_ibl else {
            // Wait until Bevy creates `EnvironmentMapLight` before parking the generator.
            continue;
        };
        any_ready = true;
        if (env_light.intensity - atmo_ibl.intensity).abs() > 1e-3 {
            env_light.intensity = atmo_ibl.intensity;
        }
        if throttle.pending_bake_frames > 0 {
            if gen_ibl.is_none()
                && let Some(mut cached) = throttle.cached_generators.get(&entity).cloned()
            {
                cached.intensity = atmo_ibl.intensity;
                commands.entity(entity).insert(cached);
            }
        } else if gen_ibl.is_some() {
            commands
                .entity(entity)
                .remove::<GeneratedEnvironmentMapLight>();
        }
    }

    if any_ready && throttle.pending_bake_frames > 0 {
        throttle.pending_bake_frames -= 1;
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_street_lamp_pool(
    mut commands: Commands,
    expedition: Res<Expedition>,
    lighting_state: (
        Res<CircadianLightingState>,
        Option<Res<SmoothGiTensorTrainResource>>,
    ),
    quality: Option<Res<QualityTier>>,
    dx12_compat: Option<Res<crate::assembly_view::quality::Dx12ForwardCompat>>,
    mut shader_buffers: Option<ResMut<Assets<ShaderBuffer>>>,
    mut ambient: Option<ResMut<GlobalAmbientLight>>,
    mut pool: ResMut<StreetLampPool>,
    mut light_tree: ResMut<AdaptiveLightTree>,
    curbside_lamps: Query<&crate::assembly_view::CurbsideLampAnchor>,
    added_curbside: Query<(), Added<crate::assembly_view::CurbsideLampAnchor>>,
    window_lamp_anchors: Query<
        (Entity, &NightWindowLamp, &GlobalTransform),
        Without<ManagedStreetLamp>,
    >,
    added_window_lamps: Query<(), Added<NightWindowLamp>>,
    cameras: Query<&Transform, (With<Camera3d>, Without<ManagedStreetLamp>)>,
    mut lamps: Query<(
        &mut ManagedStreetLamp,
        &mut Transform,
        &mut PointLight,
        &mut Visibility,
    )>,
) {
    let (state, smooth_gi) = lighting_state;
    let gi_mod = smooth_gi
        .as_deref()
        .map_or(SmoothGiLightingModulation::NEUTRAL, |r| r.last_modulation());
    let world = &expedition.world;
    let player = world.player();
    let coord = player.chunk();
    let origin = expedition.render_origin;

    // Preserve legacy 32-lamp minimum while lifting active pool ceiling via NEE-AT AdaptiveLightTree.
    let pool_capacity = MAX_ACTIVE_LIGHT_TREE_POOL.max(MAX_STREET_LAMPS);

    let raw_intensity = STREET_LAMP_LUMENS
        * state.street_lamp_factor
        * street_lamp_exposure_boost(state.exposure_ev100);
    let night_cap = if state.exposure_ev100 <= 8.2 {
        NIGHT_LAMP_INTENSITY_CAP_LUMENS
    } else {
        f32::MAX
    };
    let base_intensity = raw_intensity.min(night_cap);
    let max_shadowed_budget = match quality.as_deref().copied().unwrap_or_default() {
        QualityTier::Balanced => DEFAULT_SHADOWED_STREET_LAMP_BUDGET,
        QualityTier::High => 6,
        QualityTier::PathTraced => 0,
    };

    let (cam_pos, cam_fwd) = cameras.iter().next().map_or_else(
        || {
            let rel = ground_rel(player, origin);
            let y = terrain_y(world, origin, rel.x, rel.z) + 1.7;
            (Vec3::new(rel.x, y, rel.z), Vec3::NEG_Z)
        },
        |tf| {
            (
                tf.translation,
                tf.forward().as_vec3().normalize_or(Vec3::NEG_Z),
            )
        },
    );
    let cam_world_xz = expedition.is_archviz().then(|| {
        [
            f64::from(origin.x) + f64::from(cam_pos.x),
            f64::from(origin.y) + f64::from(cam_pos.z),
        ]
    });
    let enclosed_archviz_indoor = crate::assembly_view::interior_light::is_viewer_or_camera_indoors(
        world,
        cam_world_xz,
        expedition.force_exterior,
    ) && expedition.is_archviz()
        && !subway::below_street(world);

    let util_epoch = compute_utility_epoch(world, player);
    let curbside_count = curbside_lamps.iter().count();
    let window_lamp_count = window_lamp_anchors.iter().count();
    pool.traffic_refresh_counter = pool.traffic_refresh_counter.wrapping_add(1);
    let periodic_vehicle_refresh =
        state.streetlights_on && pool.traffic_refresh_counter.is_multiple_of(15);

    let needs_rebuild = pool.anchor_chunk != Some(coord)
        || pool.origin != Some(origin)
        || pool.curbside_count != curbside_count
        || pool.window_lamp_count != window_lamp_count
        || pool.utility_epoch != util_epoch
        || !added_curbside.is_empty()
        || !added_window_lamps.is_empty()
        || periodic_vehicle_refresh
        || (light_tree.gpu_buffer_handle.is_none() && light_tree.node_count() > 0);

    let cam_shifted = pool
        .last_cam_pos
        .is_none_or(|prev| prev.distance_squared(cam_pos) >= 4.0)
        || pool
            .last_cam_fwd
            .is_none_or(|prev| prev.dot(cam_fwd) < 0.985)
        || pool.last_shadow_budget != max_shadowed_budget
        || pool.last_enclosed_indoor != enclosed_archviz_indoor;
    let needs_reselect =
        needs_rebuild || cam_shifted || pool.entities.is_empty() || pool.pending_pool_apply;

    if needs_rebuild {
        pool.anchor_chunk = Some(coord);
        pool.origin = Some(origin);
        pool.curbside_count = curbside_count;
        pool.window_lamp_count = window_lamp_count;
        pool.utility_epoch = util_epoch;

        let mut logical_lights: Vec<LogicalLight> =
            Vec::with_capacity(curbside_count + window_lamp_count + 192);

        // 1. Curbside streetlamp anchors spawned with chunks.
        for (idx, anchor) in curbside_lamps.iter().enumerate() {
            let world_pos = anchor.0;
            let pt = Point::new(world_pos.x.round() as i32, world_pos.z.round() as i32);
            let frac_x = world_pos.x - pt.x as f32;
            let frac_z = world_pos.z - pt.y as f32;
            let rel = ground_rel(pt, origin);
            let pos = Vec3::new(rel.x + frac_x, world_pos.y, rel.z + frac_z);
            let lamp_id =
                0x1000_0000_0000_0000_u64 ^ (idx as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            logical_lights.push(LogicalLight::street_lamp(
                lamp_id,
                pt,
                pos,
                world.district_utilities_at(pt).power_on,
            ));
        }

        // 2. Utility PowerPoles (true terrain elevation + collision-free 64-bit `(x, y)` ID)
        //    plus non-grid doorway sconces & emissive building windows.
        if let WorldSource::Region(region) = world.worldgen() {
            let mut seen_non_grid_ids = std::collections::HashSet::new();
            let minute = world.world_clock().minute_of_day % 1_440;
            for dy in -2..=2 {
                for dx in -2..=2 {
                    let c = worldgen::ChunkCoord::new(coord.x + dx, coord.y + dy);
                    for util in region.utilities_in_chunk(c) {
                        if util.kind == UtilityKind::PowerPole {
                            let rel = ground_rel(util.point, origin);
                            let y =
                                terrain_y(world, origin, rel.x, rel.z) + FLOOR + STREET_LAMP_HEIGHT;
                            let pole_id = pack_point_light_id(util.point);
                            let mut pole_light = LogicalLight::street_lamp(
                                pole_id,
                                util.point,
                                Vec3::new(rel.x, y, rel.z),
                                world.district_utilities_at(util.point).power_on,
                            );
                            // Curbside luminaire diffusers retain slightly higher importance than bare poles.
                            pole_light.flux_lumens = STREET_LAMP_LUMENS * 0.85;
                            logical_lights.push(pole_light);
                        }
                    }

                    if region.features().non_grid_towns {
                        for b in region.non_grid_buildings_in_chunk(c) {
                            if b.use_kind == worldgen::regional::ParcelUse::PocketPark
                                || !seen_non_grid_ids.insert(b.id)
                            {
                                continue;
                            }
                            let powered = world.district_utilities_at(b.door_world).power_on;
                            let door_rel = ground_rel(b.door_world, origin);
                            let base_y = non_grid_floor_y(world, &b, 0);
                            let out_x = (b.approach_world.x - b.door_world.x) as f32;
                            let out_z = (b.approach_world.y - b.door_world.y) as f32;
                            let len = out_x.hypot(out_z).max(1.0);
                            let nx = out_x / len;
                            let nz = out_z / len;

                            // Tempered warm amber doorway sconce flanking non-grid building entries
                            // (offset 0.95 m off facade plaster so it bathes the stoop warmly without
                            // burning a circular white hotspot onto the wall).
                            let sconce_pos = Vec3::new(
                                door_rel.x + nx * 0.95,
                                base_y + 2.08,
                                door_rel.z + nz * 0.95,
                            );
                            logical_lights.push(LogicalLight {
                                id: 0x2000_0000_0000_0000_u64 ^ b.id,
                                world_point: b.door_world,
                                position: sconce_pos,
                                direction: Vec3::new(nx * 0.65, -0.76, nz * 0.65).normalize(),
                                color: Color::srgb(1.0, 0.72, 0.34),
                                flux_lumens: 12_000.0,
                                range_m: 14.5,
                                cos_theta_o: 0.0,
                                cos_theta_e: -0.25,
                                kind: AdaptiveLightKind::Sconce,
                                shadow_eligible: false,
                                powered,
                            });

                            // Deterministic warm lit-window spill (~60% occupancy at dusk/night).
                            let lit_hash = b.style_hash.wrapping_add(u64::from(minute / 60));
                            if (lit_hash & 7) < 5 {
                                let win_y = base_y
                                    + if b.storeys >= 2 && (lit_hash & 1) == 1 {
                                        4.6
                                    } else {
                                        2.1
                                    };
                                let win_pos = Vec3::new(
                                    door_rel.x + nx * 0.75 - nz * 1.6,
                                    win_y,
                                    door_rel.z + nz * 0.75 + nx * 1.6,
                                );
                                logical_lights.push(LogicalLight {
                                    id: 0x3000_0000_0000_0000_u64 ^ b.id,
                                    world_point: b.door_world,
                                    position: win_pos,
                                    direction: Vec3::new(nx * 0.85, -0.52, nz * 0.85).normalize(),
                                    color: Color::srgb(1.0, 0.84, 0.56),
                                    flux_lumens: 16_000.0,
                                    range_m: 12.0,
                                    cos_theta_o: 0.1,
                                    cos_theta_e: -0.2,
                                    kind: AdaptiveLightKind::LitWindow,
                                    shadow_eligible: false,
                                    powered: powered && state.interior_lamps_on,
                                });
                            }
                        }
                    }
                }
            }

            // 2b. Curbside `P17` NEE-AT streetlamp pools along ALL nearby `v400` town road tiers
            //     (arterial, collector, local, AND residential brick-sett alleys) plus outer rural
            //     village lanes so warm amber streetlamp pools illuminate down-block facades and
            //     sidewalks across both boulevards and residential streets!
            if region.features().non_grid_towns {
                let mut existing_street_xz: Vec<[f32; 2]> = logical_lights
                    .iter()
                    .filter(|l| l.kind == AdaptiveLightKind::StreetLamp)
                    .map(|l| [l.position.x, l.position.z])
                    .collect();
                let player_wx = f64::from(player.x);
                let player_wz = f64::from(player.y);
                for town in region.non_grid_towns() {
                    let tdx = f64::from(town.center.x) - player_wx;
                    let tdz = f64::from(town.center.y) - player_wz;
                    let max_r = f64::from(town.radius_m) + 120.0;
                    if tdx * tdx + tdz * tdz > max_r * max_r {
                        continue;
                    }
                    for (ei, edge) in town.edges.iter().enumerate() {
                        if edge.points.len() < 2 {
                            continue;
                        }
                        let hw = f64::from(edge.tier.half_width_m());
                        let (stride, curb_pad, pole_h, flux_lm, range_m, color) = match edge.tier {
                            worldgen::regional::RoadTier::Arterial
                            | worldgen::regional::RoadTier::Collector => (
                                14.5_f64,
                                0.55_f64,
                                4.30_f32,
                                56_000.0_f32,
                                STREET_LAMP_RANGE,
                                Color::srgb(1.0, 0.72, 0.34),
                            ),
                            worldgen::regional::RoadTier::Local => (
                                14.0_f64,
                                0.50_f64,
                                3.95_f32,
                                54_000.0_f32,
                                22.0_f32,
                                Color::srgb(1.0, 0.72, 0.34),
                            ),
                            worldgen::regional::RoadTier::Alley => (
                                13.5_f64,
                                0.42_f64,
                                3.65_f32,
                                52_000.0_f32,
                                19.5_f32,
                                Color::srgb(1.0, 0.70, 0.32),
                            ),
                        };
                        let mut acc = 0.0_f64;
                        let mut next_s = 3.5_f64;
                        let mut lamp_idx = 0_u64;
                        for seg in edge.points.windows(2) {
                            let dx = seg[1][0] - seg[0][0];
                            let dz = seg[1][1] - seg[0][1];
                            let seg_len = dx.hypot(dz);
                            if seg_len < 1e-3 {
                                continue;
                            }
                            let tx = dx / seg_len;
                            let tz = dz / seg_len;
                            let nx = tz;
                            let nz = -tx;
                            while next_s <= acc + seg_len {
                                let u = (next_s - acc) / seg_len;
                                let bx = seg[0][0] + dx * u;
                                let bz = seg[0][1] + dz * u;
                                if (bx - player_wx).hypot(bz - player_wz) <= 95.0 {
                                    let side = if (lamp_idx as usize + ei).is_multiple_of(2) {
                                        1.0_f64
                                    } else {
                                        -1.0_f64
                                    };
                                    let lwx = bx + nx * side * (hw + curb_pad);
                                    let lwz = bz + nz * side * (hw + curb_pad);
                                    let pt = Point::new(lwx.round() as i32, lwz.round() as i32);
                                    let rel = ground_rel(pt, origin);
                                    let rx = rel.x + (lwx - f64::from(pt.x)) as f32;
                                    let rz = rel.z + (lwz - f64::from(pt.y)) as f32;
                                    let too_close = existing_street_xz.iter().any(|&[ex, ez]| {
                                        let ddx = ex - rx;
                                        let ddz = ez - rz;
                                        ddx * ddx + ddz * ddz < 8.5 * 8.5
                                    });
                                    if !too_close {
                                        let y = terrain_y(world, origin, rx, rz) + pole_h;
                                        let id = 0x6000_0000_0000_0000_u64
                                            ^ ((u64::from(town.settlement_id) & 0xFFF) << 40)
                                            ^ ((edge.id as u64 & 0xFFFF) << 16)
                                            ^ (lamp_idx & 0xFFFF);
                                        let mut lamp = LogicalLight::street_lamp(
                                            id,
                                            pt,
                                            Vec3::new(rx, y, rz),
                                            world.district_utilities_at(pt).power_on,
                                        );
                                        lamp.color = color;
                                        lamp.flux_lumens = flux_lm;
                                        lamp.range_m = range_m;
                                        logical_lights.push(lamp);
                                        existing_street_xz.push([rx, rz]);
                                    }
                                }
                                next_s += stride;
                                lamp_idx += 1;
                            }
                            acc += seg_len;
                        }
                    }
                }

                // 2c. Rural village spline lanes in the nearby 3x3 chunk ring.
                let mut seen_rural_lanes = std::collections::HashSet::new();
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let c = worldgen::ChunkCoord::new(coord.x + dx, coord.y + dy);
                        let view = region.chunk_streaming_batch_view(c);
                        for lane in view.rural_lanes {
                            if !seen_rural_lanes.insert(lane.id) || lane.samples.len() < 2 {
                                continue;
                            }
                            let hw = f64::from(lane.curb.half_width_m.max(1.6));
                            let mut acc = 0.0_f64;
                            let mut next_s = 5.0_f64;
                            let mut lamp_idx = 0_u64;
                            for seg in lane.samples.windows(2) {
                                let ddx = seg[1].pos[0] - seg[0].pos[0];
                                let ddz = seg[1].pos[2] - seg[0].pos[2];
                                let seg_len = ddx.hypot(ddz);
                                if seg_len < 1e-3 {
                                    continue;
                                }
                                let tx = ddx / seg_len;
                                let tz = ddz / seg_len;
                                let nx = tz;
                                let nz = -tx;
                                while next_s <= acc + seg_len {
                                    let u = (next_s - acc) / seg_len;
                                    let bx = seg[0].pos[0] + ddx * u;
                                    let bz = seg[0].pos[2] + ddz * u;
                                    if (bx - player_wx).hypot(bz - player_wz) <= 85.0 {
                                        let side = if (lamp_idx as usize).is_multiple_of(2) {
                                            1.0_f64
                                        } else {
                                            -1.0_f64
                                        };
                                        let lwx = bx + nx * side * (hw + 0.45);
                                        let lwz = bz + nz * side * (hw + 0.45);
                                        let pt = Point::new(lwx.round() as i32, lwz.round() as i32);
                                        let rel = ground_rel(pt, origin);
                                        let rx = rel.x + (lwx - f64::from(pt.x)) as f32;
                                        let rz = rel.z + (lwz - f64::from(pt.y)) as f32;
                                        let too_close =
                                            existing_street_xz.iter().any(|&[ex, ez]| {
                                                let ex_d = ex - rx;
                                                let ez_d = ez - rz;
                                                ex_d * ex_d + ez_d * ez_d < 10.0 * 10.0
                                            });
                                        if !too_close {
                                            let y = terrain_y(world, origin, rx, rz) + 3.70;
                                            let id = 0x7000_0000_0000_0000_u64
                                                ^ ((lane.id & 0xFFFF_FFFF) << 16)
                                                ^ (lamp_idx & 0xFFFF);
                                            let mut lamp = LogicalLight::street_lamp(
                                                id,
                                                pt,
                                                Vec3::new(rx, y, rz),
                                                world.district_utilities_at(pt).power_on,
                                            );
                                            lamp.color = Color::srgb(1.0, 0.72, 0.34);
                                            lamp.flux_lumens = 42_000.0;
                                            lamp.range_m = 19.0;
                                            logical_lights.push(lamp);
                                            existing_street_xz.push([rx, rz]);
                                        }
                                    }
                                    next_s += 18.0;
                                    lamp_idx += 1;
                                }
                                acc += seg_len;
                            }
                        }
                    }
                }
            }
        }

        // 3. Existing ECS NightWindowLamp storefront emitters (tracked in the GPU tree & bounce
        //    estimator without duplicating their own ECS PointLight in the managed pool).
        for (entity, wlamp, gtf) in &window_lamp_anchors {
            let pos = gtf.translation();
            let pt = Point::new(
                origin.x + pos.x.round() as i32,
                origin.y + pos.z.round() as i32,
            );
            logical_lights.push(LogicalLight {
                id: ECS_WINDOW_LAMP_ID_TAG | (entity.to_bits() & 0x0FFF_FFFF_FFFF_FFFF),
                world_point: pt,
                position: pos,
                direction: Vec3::NEG_Y,
                color: Color::srgb(1.0, 0.82, 0.54),
                flux_lumens: wlamp.base_intensity.max(4_000.0),
                range_m: 8.5,
                cos_theta_o: -1.0,
                cos_theta_e: -1.0,
                kind: AdaptiveLightKind::LitWindow,
                shadow_eligible: false,
                powered: state.interior_lamps_on && world.district_utilities_at(pt).power_on,
            });
        }

        // 4. Moving ambient road traffic headlights (the active player vehicle uses zero-latency
        //    chassis-attached directional `SpotLight` beams in `parking.rs` so headlights never lag
        //    behind the trunk as stale pooled `PointLight` spheres).
        if state.streetlights_on {
            let supply = world.world_supply_snapshot();
            for sample in compute_ambient_traffic_samples(world, origin, &supply) {
                let fwd = (sample.rotation * Vec3::Z).normalize_or(Vec3::Z);
                let head_pos = sample.world_pos + fwd * 2.05 + Vec3::Y * 0.82;
                if head_pos.distance_squared(cam_pos) > 120.0 * 120.0 {
                    continue;
                }
                let pt = Point::new(
                    origin.x + head_pos.x.round() as i32,
                    origin.y + head_pos.z.round() as i32,
                );
                logical_lights.push(LogicalLight {
                    id: 0x5000_0000_0000_0000_u64 ^ sample.id.wrapping_add(1),
                    world_point: pt,
                    position: head_pos,
                    direction: (fwd - Vec3::Y * 0.16).normalize(),
                    color: Color::srgb(1.0, 0.94, 0.82),
                    flux_lumens: 28_000.0,
                    range_m: 22.0,
                    cos_theta_o: 0.65,
                    cos_theta_e: 0.40,
                    kind: AdaptiveLightKind::Headlight,
                    shadow_eligible: true,
                    powered: true,
                });
            }
        }

        light_tree.rebuild_from_lights(logical_lights);

        // Wire the flat 32 B/node BVH straight into a GPU ShaderBuffer (`gpu_buffer_handle`).
        if light_tree.node_count() > 0
            && let Some(ref mut buffers) = shader_buffers
        {
            let gpu_buf = light_tree.to_shader_buffer();
            if let Some(ref handle) = light_tree.gpu_buffer_handle {
                let _ = buffers.insert(handle.id(), gpu_buf);
            } else {
                light_tree.gpu_buffer_handle = Some(buffers.add(gpu_buf));
            }
        }
    }

    if needs_reselect {
        pool.last_cam_pos = Some(cam_pos);
        pool.last_cam_fwd = Some(cam_fwd);
        pool.last_shadow_budget = max_shadowed_budget;
        pool.last_enclosed_indoor = enclosed_archviz_indoor;

        let request_cap = pool_capacity.saturating_add(window_lamp_count);
        let selected = light_tree.select_nee_at_active_lights_with_cap(
            cam_pos,
            cam_fwd,
            request_cap,
            max_shadowed_budget,
        );
        let mut pool_choices = selected.into_iter().filter(|choice| {
            light_tree
                .lights()
                .get(choice.light_index)
                .is_some_and(|src| {
                    !(src.kind == AdaptiveLightKind::LitWindow
                        && (src.id & 0xF000_0000_0000_0000) == ECS_WINDOW_LAMP_ID_TAG)
                })
        });

        // Prevent unshadowed outdoor streetlamps/sconces from bleeding flat light straight
        // through solid masonry walls when the ArchViz camera is inside an enclosed room.
        let outdoor_bleed_guard = |casts_shadow: bool| -> f32 {
            if enclosed_archviz_indoor && !casts_shadow {
                0.08
            } else {
                1.0
            }
        };

        // Spawn the pool already populated on frame 1 so active streetlamps, sconces, windows,
        // and shadowed hero lights engage immediately without a deferred-command miss frame!
        if pool.entities.is_empty() {
            for _ in 0..pool_capacity {
                let (managed, tf, pl, vis) = if let Some(choice) = pool_choices.next()
                    && let Some(src) = light_tree.lights().get(choice.light_index)
                {
                    let flux_scale = (src.flux_lumens / STREET_LAMP_LUMENS).clamp(0.15, 1.30);
                    let target_intensity = if src.powered {
                        (base_intensity
                            * flux_scale
                            * choice.smooth_gain
                            * outdoor_bleed_guard(choice.casts_shadow))
                        .min(night_cap)
                    } else {
                        0.0
                    };
                    (
                        ManagedStreetLamp {
                            point: src.world_point,
                            smooth_gain: choice.smooth_gain,
                            flux_scale,
                            casts_shadow: choice.casts_shadow,
                            powered: src.powered,
                        },
                        Transform::from_translation(src.position),
                        PointLight {
                            color: src.color,
                            intensity: target_intensity,
                            range: src.range_m,
                            radius: 0.24,
                            shadow_maps_enabled: choice.casts_shadow
                                && src.powered
                                && target_intensity > 0.0,
                            shadow_depth_bias: 0.022,
                            shadow_normal_bias: 0.14,
                            ..default()
                        },
                        Visibility::Inherited,
                    )
                } else {
                    (
                        ManagedStreetLamp {
                            point: Point::new(0, 0),
                            smooth_gain: 1.0,
                            flux_scale: 1.0,
                            casts_shadow: false,
                            powered: false,
                        },
                        Transform::IDENTITY,
                        PointLight {
                            color: Color::srgb(1.0, 0.82, 0.56),
                            intensity: 0.0,
                            range: STREET_LAMP_RANGE,
                            shadow_maps_enabled: false,
                            ..default()
                        },
                        Visibility::Hidden,
                    )
                };
                let entity = commands
                    .spawn((
                        managed,
                        StreetLamp {
                            base_intensity: STREET_LAMP_LUMENS,
                        },
                        pl,
                        tf,
                        vis,
                    ))
                    .id();
                pool.entities.push(entity);
            }
            pool.pending_pool_apply = false;
        } else {
            let mut missed_entity = false;
            for entity in pool.entities.iter().copied() {
                let Ok((mut managed, mut transform, mut light, mut vis)) = lamps.get_mut(entity)
                else {
                    missed_entity = true;
                    continue;
                };
                if let Some(choice) = pool_choices.next()
                    && let Some(src) = light_tree.lights().get(choice.light_index)
                {
                    let flux_scale = (src.flux_lumens / STREET_LAMP_LUMENS).clamp(0.15, 1.30);
                    managed.point = src.world_point;
                    managed.smooth_gain = choice.smooth_gain;
                    managed.flux_scale = flux_scale;
                    managed.casts_shadow = choice.casts_shadow;
                    managed.powered = src.powered;

                    *transform = Transform::from_translation(src.position);
                    light.color = src.color;
                    light.range = src.range_m;
                    light.radius = 0.24;
                    light.shadow_depth_bias = 0.022;
                    light.shadow_normal_bias = 0.14;
                    let target_intensity = if src.powered {
                        (base_intensity
                            * flux_scale
                            * choice.smooth_gain
                            * outdoor_bleed_guard(choice.casts_shadow))
                        .min(night_cap)
                    } else {
                        0.0
                    };
                    light.intensity = target_intensity;
                    light.shadow_maps_enabled =
                        choice.casts_shadow && src.powered && target_intensity > 0.0;
                    *vis = Visibility::Inherited;
                } else {
                    managed.casts_shadow = false;
                    managed.powered = false;
                    light.intensity = 0.0;
                    light.shadow_maps_enabled = false;
                    *vis = Visibility::Hidden;
                }
            }
            pool.pending_pool_apply = missed_entity;
        }
    } else {
        // Non-reselect frame: preserve each pooled lamp's NEE-AT `smooth_gain` taper, `flux_scale`,
        // and shadow assignment while tracking circadian intensity and utility power smoothly.
        for &entity in &pool.entities {
            if let Ok((managed, _, mut light, vis)) = lamps.get_mut(entity)
                && *vis != Visibility::Hidden
            {
                let powered =
                    managed.powered && world.district_utilities_at(managed.point).power_on;
                let indoor_bleed_scale = if enclosed_archviz_indoor && !managed.casts_shadow {
                    0.08
                } else {
                    1.0
                };
                let target = if powered {
                    (base_intensity * managed.flux_scale * managed.smooth_gain * indoor_bleed_scale)
                        .min(night_cap)
                } else {
                    0.0
                };
                if (light.intensity - target).abs() > 1e-2 {
                    light.intensity = target;
                }
                let want_shadow = managed.casts_shadow && powered && target > 0.0;
                if light.shadow_maps_enabled != want_shadow {
                    light.shadow_maps_enabled = want_shadow;
                }
            }
        }
    }

    // Live stochastic NEE-AT nocturnal indirect bounce via `sample_nee_at_light()` feeding a
    // subtle, bounded warm urban bounce into `GlobalAmbientLight` at night (skipped inside enclosed
    // ArchViz interiors so outdoor skyglow never leaks through roofed rooms, and reset cleanly on
    // daytime or district blackout).
    let dx12_boost = if dx12_compat.as_deref().is_some_and(|c| c.0) {
        1.45
    } else {
        1.0
    };
    if state.streetlights_on && !state.studio_override && light_tree.light_count() > 0 {
        let phase = (f32::from(world.world_clock().minute_of_day) * 0.137).fract();
        let (bounce_rgb, bounce_lux) =
            light_tree.evaluate_live_nocturnal_nee_at_bounce(cam_pos, Vec3::Y, 4, phase);
        if let Some(ref mut global_ambient) = ambient
            && !enclosed_archviz_indoor
            && state.daylight_factor < 0.35
        {
            let night_weight = (1.0 - state.daylight_factor / 0.35).clamp(0.0, 1.0);
            let bounce_lift = (bounce_lux * 0.14).clamp(0.0, 14.0) * night_weight;
            let warm_mix = (bounce_lux / 180.0).clamp(0.0, 0.36) * night_weight;
            let (gi_ambient_brightness, gi_ambient_color) = apply_outdoor_smooth_gi_ambient(
                state.ambient_brightness,
                state.ambient_color,
                dx12_boost,
                gi_mod,
            );
            let base_lin = gi_ambient_color.to_linear();
            let mixed = Color::linear_rgb(
                lerp(base_lin.red, bounce_rgb.x, warm_mix),
                lerp(base_lin.green, bounce_rgb.y, warm_mix),
                lerp(base_lin.blue, bounce_rgb.z, warm_mix),
            );
            let target_brightness = gi_ambient_brightness + bounce_lift;
            if (global_ambient.brightness - target_brightness).abs() > 0.25 {
                global_ambient.brightness = target_brightness;
            }
            if global_ambient.color != mixed {
                global_ambient.color = mixed;
            }
            pool.applied_nee_bounce = true;
        }
    } else {
        light_tree.last_nee_at_bounce_rgb = Vec3::ZERO;
        light_tree.last_nee_at_bounce_lux = 0.0;
        light_tree.last_nee_at_sample_count = 0;
        if pool.applied_nee_bounce {
            if let Some(ref mut global_ambient) = ambient
                && !state.studio_override
                && !enclosed_archviz_indoor
            {
                let (gi_ambient_brightness, gi_ambient_color) = apply_outdoor_smooth_gi_ambient(
                    state.ambient_brightness,
                    state.ambient_color,
                    dx12_boost,
                    gi_mod,
                );
                global_ambient.brightness = gi_ambient_brightness;
                global_ambient.color = gi_ambient_color;
            }
            pool.applied_nee_bounce = false;
        }
    }
}

fn plaque_glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        _ => [0; 7],
    }
}

/// Rasterize an opaque crisp enamel `"OPEN"` or `"CLOSED"` status plaque (`AlphaMode::Opaque`,
/// `0` external assets) for [`VenueVisualSync`].
fn rasterize_venue_status_plaque(is_open: bool) -> Image {
    const W: usize = 128;
    const H: usize = 48;
    let (bg, border, ink): ([u8; 4], [u8; 4], [u8; 4]) = if is_open {
        ([20, 74, 48, 255], [212, 178, 92, 255], [248, 244, 224, 255])
    } else {
        (
            [64, 28, 34, 255],
            [142, 134, 128, 255],
            [224, 212, 206, 255],
        )
    };
    let mut data = vec![0_u8; W * H * 4];
    for y in 0..H {
        for x in 0..W {
            let is_border = !(3..W - 3).contains(&x) || !(3..H - 3).contains(&y);
            let px = if is_border { border } else { bg };
            let idx = (y * W + x) * 4;
            data[idx..idx + 4].copy_from_slice(&px);
        }
    }
    let text = if is_open { "OPEN" } else { "CLOSED" };
    let scale = 3usize;
    let char_w = 5 * scale;
    let gap = scale;
    let total_w = text.len() * char_w + text.len().saturating_sub(1) * gap;
    let start_x = W.saturating_sub(total_w) / 2;
    let start_y = H.saturating_sub(7 * scale) / 2;
    for (ci, ch) in text.chars().enumerate() {
        let glyph = plaque_glyph_5x7(ch);
        let gx = start_x + ci * (char_w + gap);
        for (ry, &bits) in glyph.iter().enumerate() {
            for rx in 0..5 {
                if (bits & (1 << (4 - rx))) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = gx + rx * scale + sx;
                            let py = start_y + ry * scale + sy;
                            if px < W && py < H {
                                let idx = (py * W + px) * 4;
                                data[idx..idx + 4].copy_from_slice(&ink);
                            }
                        }
                    }
                }
            }
        }
    }
    let mut img = Image::new(
        Extent3d {
            width: W as u32,
            height: H as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    img
}

/// Dirty-driven synchronization for responsive world feedback keyed off
/// `(minute / 15, stock_revision(), utility_epoch)`:
/// 1. Refreshes active-chunk `q013_sku_batch` non-grid retail shelf meshes on `stock_revision()`.
/// 2. Swaps cached opaque `OPEN` / `CLOSED` signage materials on nearby venue door plaques.
///
/// Zero steady-state allocations when the dirty key is unchanged.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_venue_visuals(
    mut commands: Commands,
    expedition: Res<Expedition>,
    view_assets: Option<Res<crate::ViewAssets>>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut sync_state: ResMut<VenueVisualSync>,
    mut plaques: Query<
        (
            &mut Transform,
            &mut MeshMaterial3d<StandardMaterial>,
            &mut Visibility,
        ),
        With<VenueStatusPlaqueSlot>,
    >,
    mut sku_chunks: Query<
        (&MeshMaterial3d<StandardMaterial>, &mut Mesh3d, &ChildOf),
        Without<VenueStatusPlaqueSlot>,
    >,
    parent_tfs: Query<&Transform, Without<VenueStatusPlaqueSlot>>,
) {
    let world = &expedition.world;
    let minute = world.world_clock().minute_of_day % 1440;
    let stock_revision = world.stock_revision();
    let player = world.player();
    let anchor_chunk = player.chunk();
    let origin = expedition.render_origin;
    let utility_epoch = compute_utility_epoch(world, player);
    let key = VenueVisualSyncKey {
        quarter_hour: minute / 15,
        stock_revision,
        utility_epoch,
        anchor_chunk,
        origin,
    };
    let sku_refresh_pending = sync_state.last_stock_revision != Some(stock_revision);
    let plaques_dirty = sync_state.last_key != Some(key);
    if !plaques_dirty && !sku_refresh_pending {
        return;
    }

    let WorldSource::Region(region) = world.worldgen() else {
        sync_state.last_stock_revision = Some(stock_revision);
        sync_state.last_key = Some(key);
        return;
    };
    let supply = world.world_supply_snapshot();

    // 1. Refresh active-chunk `q013_sku_batch` non-grid retail shelves only when `stock_revision()`
    //    advances, strictly throttled to `<= MAX_SKU_BATCH_REBUILDS_PER_FRAME` (`1` chunk/frame)
    //    so stock bursts never stall the main thread.
    if sku_refresh_pending {
        if sync_state.pending_sku_revision != Some(stock_revision) {
            sync_state.pending_sku_revision = Some(stock_revision);
            sync_state.rebuilt_sku_chunks_for_rev.clear();
        }
        if let (Some(assets), Some(meshes_res)) = (view_assets.as_deref(), meshes.as_deref_mut()) {
            let sku_mat = crate::assembly_view::non_grid::sku_atlas_material_handle(assets);
            let mut rebuilt_this_frame = 0usize;
            let mut remaining_chunks = false;
            for (mat, mut mesh3d, child_of) in &mut sku_chunks {
                if mat.0 != *sku_mat {
                    continue;
                }
                let Ok(root_tf) = parent_tfs.get(child_of.parent()) else {
                    continue;
                };
                let chunk_origin = Point::new(
                    origin.x + root_tf.translation.x.round() as i32,
                    origin.y + root_tf.translation.z.round() as i32,
                );
                let coord = chunk_origin.chunk();
                if (coord.x - anchor_chunk.x).abs() > 1 || (coord.y - anchor_chunk.y).abs() > 1 {
                    continue;
                }
                if sync_state.rebuilt_sku_chunks_for_rev.contains(&coord) {
                    continue;
                }
                if rebuilt_this_frame >= MAX_SKU_BATCH_REBUILDS_PER_FRAME {
                    remaining_chunks = true;
                    break;
                }
                sync_state.rebuilt_sku_chunks_for_rev.push(coord);
                rebuilt_this_frame += 1;
                if let Some(new_mesh) = crate::assembly_view::non_grid::rebuild_chunk_q013_sku_mesh(
                    world, region, coord, &supply,
                ) {
                    let old_id = mesh3d.0.id();
                    mesh3d.0 = meshes_res.add(new_mesh);
                    meshes_res.remove(old_id);
                }
            }
            if !remaining_chunks {
                sync_state.last_stock_revision = Some(stock_revision);
                sync_state.rebuilt_sku_chunks_for_rev.clear();
            }
        } else {
            sync_state.last_stock_revision = Some(stock_revision);
            sync_state.rebuilt_sku_chunks_for_rev.clear();
        }
    }

    if !plaques_dirty {
        return;
    }

    // 2. Lazily allocate 2 cached opaque `OPEN`/`CLOSED` signage materials + 1 shared quad mesh.
    let (Some(meshes_res), Some(mats_res), Some(imgs_res)) = (
        meshes.as_deref_mut(),
        materials.as_deref_mut(),
        images.as_deref_mut(),
    ) else {
        sync_state.last_key = Some(key);
        return;
    };
    let open_mat = sync_state
        .open_material
        .get_or_insert_with(|| {
            let tex = imgs_res.add(rasterize_venue_status_plaque(true));
            mats_res.add(StandardMaterial {
                base_color_texture: Some(tex),
                perceptual_roughness: 0.44,
                metallic: 0.08,
                emissive: LinearRgba::rgb(0.08, 0.22, 0.12),
                alpha_mode: AlphaMode::Opaque,
                ..default()
            })
        })
        .clone();
    let closed_mat = sync_state
        .closed_material
        .get_or_insert_with(|| {
            let tex = imgs_res.add(rasterize_venue_status_plaque(false));
            mats_res.add(StandardMaterial {
                base_color_texture: Some(tex),
                perceptual_roughness: 0.56,
                metallic: 0.04,
                emissive: LinearRgba::BLACK,
                alpha_mode: AlphaMode::Opaque,
                ..default()
            })
        })
        .clone();
    let plaque_mesh = sync_state
        .plaque_mesh
        .get_or_insert_with(|| meshes_res.add(Rectangle::new(0.62, 0.24)))
        .clone();

    let anchors = crate::assembly_view::non_grid::collect_nearby_venue_signage_anchors(
        world,
        region,
        origin,
        anchor_chunk,
        MAX_VENUE_PLAQUES,
    );

    while sync_state.plaque_pool.len() < anchors.len() {
        let ent = commands
            .spawn((
                Name::new("VenueStatusPlaque"),
                VenueStatusPlaqueSlot,
                Mesh3d(plaque_mesh.clone()),
                MeshMaterial3d(open_mat.clone()),
                Transform::IDENTITY,
                Visibility::Hidden,
            ))
            .id();
        sync_state.plaque_pool.push(ent);
    }

    let hide_plaques = subway::below_street(world);
    for (idx, &ent) in sync_state.plaque_pool.iter().enumerate() {
        let Ok((mut tf, mut mat3d, mut vis)) = plaques.get_mut(ent) else {
            continue;
        };
        if !hide_plaques && let Some(anchor) = anchors.get(idx) {
            let is_open = venue_is_open_visual(world, anchor.site, minute, &supply);
            let desired_mat = if is_open { &open_mat } else { &closed_mat };
            if mat3d.0 != *desired_mat {
                mat3d.0 = desired_mat.clone();
            }
            *tf = Transform::from_translation(anchor.world_pos).with_rotation(anchor.rotation);
            vis.set_if_neq(Visibility::Inherited);
        } else {
            vis.set_if_neq(Visibility::Hidden);
        }
    }

    sync_state.last_key = Some(key);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_weather(kind: WeatherKind, insolation: u16) -> WeatherState {
        WeatherState {
            kind,
            season: Season::Spring,
            season_day: 90,
            ambient_temp_c_tenths: 185,
            wind_exposure: 200,
            precipitation: 0,
            precipitation_state: PrecipitationState::None,
            solar_aspect_deg: 180,
            insolation,
            lake_moderation: 0,
            runoff_factor: 400,
            moisture: 400,
        }
    }

    #[test]
    fn circadian_lighting_cycles_dawn_noon_dusk_night_and_toggles_streetlights() {
        let clear = sample_weather(WeatherKind::Clear, 900);
        let dawn = compute_circadian_lighting(
            WorldClock::new(6 * 60, 90),
            clear,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        let noon = compute_circadian_lighting(
            WorldClock::new(13 * 60, 90),
            clear,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        let dusk = compute_circadian_lighting(
            WorldClock::new(20 * 60, 90),
            clear,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        let midnight = compute_circadian_lighting(
            WorldClock::new(60, 90),
            clear,
            QualityTier::Balanced,
            None,
            false,
            true,
        );

        assert!(noon.sun_elevation_deg > 50.0);
        assert!(noon.sun_illuminance > 30_000.0);
        assert!(!noon.streetlights_on);
        assert!(dawn.streetlights_on);
        assert!(dusk.streetlights_on);
        assert!(midnight.sun_elevation_deg < -20.0);
        assert!(midnight.streetlights_on);

        let outdoor = noon.with_sky_fill(true);
        assert!(outdoor.ambient_brightness > noon.ambient_brightness);
        assert_eq!(outdoor.exposure_ev100, noon.exposure_ev100);
        assert_eq!(noon.with_sky_fill(false), noon);
        assert_eq!(midnight.with_sky_fill(true), midnight);
        let studio = CircadianLightingState {
            studio_override: true,
            ..noon
        };
        assert_eq!(studio.with_sky_fill(true), studio);
        assert!(midnight.sun_illuminance < 300.0);
    }

    #[test]
    fn power_outage_disables_streetlights_and_storm_reduces_lux_and_fog() {
        let storm = sample_weather(WeatherKind::Storm, 180);
        let powered_storm = compute_circadian_lighting(
            WorldClock::new(13 * 60, 90),
            storm,
            QualityTier::High,
            None,
            false,
            true,
        );
        let blackout_night = compute_circadian_lighting(
            WorldClock::new(23 * 60, 90),
            storm,
            QualityTier::High,
            None,
            false,
            false,
        );
        assert!(powered_storm.sun_illuminance < 12_000.0);
        assert!(powered_storm.fog_visibility_m < 120.0);
        assert!(powered_storm.streetlights_on);
        assert!(!blackout_night.streetlights_on);
        assert!(!blackout_night.interior_lamps_on);
    }

    #[test]
    fn overcast_dawn_enables_streetlights_with_exposure_boost() {
        let overcast = sample_weather(WeatherKind::Overcast, 320);
        let morning = compute_circadian_lighting(
            WorldClock::new(7 * 60 + 6, 15),
            overcast,
            QualityTier::High,
            None,
            false,
            true,
        );
        assert!(morning.streetlights_on);
        assert!(morning.street_lamp_factor >= 0.75);
        assert!(street_lamp_exposure_boost(morning.exposure_ev100) > 1.5);
        assert!((street_lamp_exposure_boost(7.6) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn dawn_and_night_storm_preserve_minimum_ambient_and_ibl_fill() {
        let clear = sample_weather(WeatherKind::Clear, 850);
        let dawn_0716 = compute_circadian_lighting(
            WorldClock::new(7 * 60 + 16, 1),
            clear,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        assert!(
            dawn_0716.ambient_brightness >= 900.0,
            "07:16 dawn must maintain sky-bounce shadow fill for backlit foliage (got {})",
            dawn_0716.ambient_brightness
        );
        assert!(
            dawn_0716.atmosphere_ibl_intensity >= 1.25,
            "07:16 dawn IBL too dim: {}",
            dawn_0716.atmosphere_ibl_intensity
        );

        let storm = sample_weather(WeatherKind::Storm, 180);
        let storm_2131 = compute_circadian_lighting(
            WorldClock::new(21 * 60 + 31, 1),
            storm,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        assert!(
            (38.0..=64.0).contains(&storm_2131.ambient_brightness),
            "21:31 night storm ambient must stay deep nocturnal twilight (38..64) without grey washout (got {})",
            storm_2131.ambient_brightness
        );
        assert!(
            (0.10..=0.20).contains(&storm_2131.atmosphere_ibl_intensity),
            "21:31 night storm IBL must stay moody dark twilight (got {})",
            storm_2131.atmosphere_ibl_intensity
        );
        assert!(
            (25.0..=95.0).contains(&storm_2131.sun_illuminance),
            "night moonlight lux should keep deep dark contrast without daylight wash (got {})",
            storm_2131.sun_illuminance
        );
        assert!(
            storm_2131.exposure_ev100 <= 7.5,
            "night storm EV100 should stay legible (got {})",
            storm_2131.exposure_ev100
        );

        // Verify 21:14 night fog reads as genuine rich dark twilight (not washed-out slate gray).
        let fog = sample_weather(WeatherKind::Fog, 180);
        let fog_2114 = compute_circadian_lighting(
            WorldClock::new(21 * 60 + 14, 1),
            fog,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        let fog_srgb = fog_2114.fog_color.to_srgba();
        let fog_luma = 0.2126 * fog_srgb.red + 0.7152 * fog_srgb.green + 0.0722 * fog_srgb.blue;
        assert!(
            fog_luma < 0.08,
            "21:14 night fog must be dark nocturnal mist (sRGB luma < 0.08), got {fog_luma:.4}"
        );
        assert!(
            (38.0..=64.0).contains(&fog_2114.ambient_brightness),
            "21:14 night fog ambient must allow warm streetlamps & sconces to pop (got {})",
            fog_2114.ambient_brightness
        );
    }

    #[test]
    fn aerial_perspective_keeps_450m_foreground_crisp_and_20km_horizon_readable() {
        let (clear_falloff, clear_alpha) =
            compute_aerial_perspective_fog(WeatherKind::Clear, 1.0, false, false, false);
        let fg_150 = evaluate_fog_factor_at(&clear_falloff, clear_alpha, 150.0);
        let fg_450 = evaluate_fog_factor_at(&clear_falloff, clear_alpha, 450.0);
        let mid_2500 = evaluate_fog_factor_at(&clear_falloff, clear_alpha, 2_500.0);
        let far_15000 = evaluate_fog_factor_at(&clear_falloff, clear_alpha, 15_000.0);

        assert!(
            fg_150 < 0.005 && fg_450 < 0.02,
            "0–450 m foreground must stay crisp (< 2% haze) to preserve CIE Lab b* & shadow floor: 150m={fg_150:.4}, 450m={fg_450:.4}"
        );
        assert!(
            (0.15..0.60).contains(&mid_2500),
            "2.5 km Ring 3 skyline must show physical aerial depth without whiteout: {mid_2500:.3}"
        );
        assert!(
            (0.75..0.90).contains(&far_15000),
            "15 km Ring 4 horizon silhouette must remain readable (< 90% opacity): {far_15000:.3}"
        );

        // Storm and Fog thicken atmospheric extinction physically while keeping immediate street readable.
        let (storm_falloff, storm_alpha) =
            compute_aerial_perspective_fog(WeatherKind::Storm, 0.5, false, true, false);
        let (fog_falloff, fog_alpha) =
            compute_aerial_perspective_fog(WeatherKind::Fog, 0.5, false, true, false);
        assert!(
            evaluate_fog_factor_at(&storm_falloff, storm_alpha, 800.0)
                > evaluate_fog_factor_at(&clear_falloff, clear_alpha, 800.0) + 0.35
        );
        assert!(
            evaluate_fog_factor_at(&fog_falloff, fog_alpha, 450.0)
                > evaluate_fog_factor_at(&storm_falloff, storm_alpha, 450.0)
        );

        // Indoor ArchViz rooms stay completely clear of outdoor distance fog.
        let (indoor_falloff, indoor_alpha) =
            compute_aerial_perspective_fog(WeatherKind::Fog, 0.5, false, true, true);
        assert!(evaluate_fog_factor_at(&indoor_falloff, indoor_alpha, 80.0) < 1e-4);
    }

    #[test]
    fn atmosphere_ibl_cubemap_refresh_throttles_micro_sun_steps() {
        let clear = sample_weather(WeatherKind::Clear, 900);
        let base = compute_circadian_lighting(
            WorldClock::new(12 * 60, 90),
            clear,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        assert!(should_refresh_atmosphere_cubemap(None, &base));
        let sig = Some((
            base.sun_elevation_deg,
            base.sun_azimuth_deg,
            base.weather_kind,
            base.studio_override,
        ));

        // 1-minute clock tick (< 0.25 deg sun delta) skips cubemap reconvolution.
        let one_min = compute_circadian_lighting(
            WorldClock::new(12 * 60 + 1, 90),
            clear,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        assert!(!should_refresh_atmosphere_cubemap(sig, &one_min));

        // 25-minute sun arc step or weather shift triggers cubemap reconvolution.
        let later = compute_circadian_lighting(
            WorldClock::new(12 * 60 + 25, 90),
            clear,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        assert!(should_refresh_atmosphere_cubemap(sig, &later));

        let rain = compute_circadian_lighting(
            WorldClock::new(12 * 60 + 1, 90),
            sample_weather(WeatherKind::Rain, 300),
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        assert!(should_refresh_atmosphere_cubemap(sig, &rain));
    }

    #[test]
    fn wave5_venue_visual_sync_dirty_key_and_open_closed_plaque_lighting() {
        let key_a = VenueVisualSyncKey {
            quarter_hour: (9 * 60) / 15,
            stock_revision: 1,
            utility_epoch: 0x3_0003_FFFF,
            anchor_chunk: worldgen::ChunkCoord::new(0, 0),
            origin: Point::new(0, 0),
        };
        let key_same_quarter = VenueVisualSyncKey {
            quarter_hour: (9 * 60 + 10) / 15,
            ..key_a
        };
        assert_eq!(key_a, key_same_quarter);

        let key_next_quarter = VenueVisualSyncKey {
            quarter_hour: (9 * 60 + 15) / 15,
            ..key_a
        };
        assert_ne!(key_a, key_next_quarter);

        let key_stock_changed = VenueVisualSyncKey {
            stock_revision: 2,
            ..key_a
        };
        assert_ne!(key_a, key_stock_changed);

        let key_blackout = VenueVisualSyncKey {
            utility_epoch: 0,
            ..key_a
        };
        assert_ne!(key_a, key_blackout);

        // Exterior window lamps turn off during blackout and dim sharply when venue is closed.
        assert_eq!(exterior_venue_window_gain(true, false, true), 0.0);
        assert_eq!(exterior_venue_window_gain(false, true, true), 0.0);
        assert_eq!(exterior_venue_window_gain(true, true, true), 1.0);
        let closed_gain = exterior_venue_window_gain(true, true, false);
        assert!(closed_gain > 0.05 && closed_gain < 0.30);

        // Procedural OPEN/CLOSED plaque images are strictly opaque (`alpha == 255`).
        let open_img = rasterize_venue_status_plaque(true);
        let closed_img = rasterize_venue_status_plaque(false);
        assert_ne!(open_img.data, closed_img.data);
        if let Some(bytes) = open_img.data.as_ref() {
            assert!(bytes.chunks_exact(4).all(|px| px[3] == 255));
        }
    }

    #[test]
    fn hdr_display_calibration_anchors_hud_paper_white_and_reserves_specular_headroom() {
        let cal = HdrDisplayCalibration::default();
        assert!((cal.paper_white_nits - 200.0).abs() < 1e-4);
        assert!((cal.peak_scene_nits - 1_000.0).abs() < 1e-4);
        assert!(cal.shoulder_rolloff_strength > 0.0);

        let night = cal.evaluate_hdr_paper_white_scale(7.35);
        let overcast = cal.evaluate_hdr_paper_white_scale(10.5);
        let noon = cal.evaluate_hdr_paper_white_scale(14.5);

        // HUD typography remains anchored comfortably near 180..200 nits across full circadian range.
        assert!((180.0..=200.0).contains(&night.hud_target_nits));
        assert!((180.0..=200.0).contains(&overcast.hud_target_nits));
        assert!((noon.hud_target_nits - 200.0).abs() < 1e-3);
        assert!(night.hud_paper_white_scale <= noon.hud_paper_white_scale);
        assert!((noon.hud_paper_white_scale - 2.5).abs() < 1e-3);

        // 1000-nit HDR display preserves >= 5x specular headroom above 200-nit paper-white.
        assert!(night.specular_headroom_ratio >= 5.0);
        assert!(noon.specular_headroom_ratio >= 4.99);
        assert!(night.nocturnal_lantern_headroom_gain > noon.nocturnal_lantern_headroom_gain);

        // Wet-paver glints & nocturnal lanterns climb smoothly into HDR headroom without clipping peak.
        let hud_white = cal.compress_hdr_radiance_nits(1.0, 7.35);
        let wet_glint = cal.compress_hdr_radiance_nits(4.0, 7.35);
        let lantern_core = cal.compress_hdr_radiance_nits(10.0, 7.35);
        let extreme_sun = cal.compress_hdr_radiance_nits(250.0, 14.5);
        assert!((hud_white - night.hud_target_nits).abs() < 1e-3);
        assert!(wet_glint > hud_white * 2.0 && wet_glint < cal.peak_scene_nits);
        assert!(lantern_core > wet_glint && lantern_core < cal.peak_scene_nits);
        assert!(extreme_sun > lantern_core && extreme_sun <= cal.peak_scene_nits);

        // Higher shoulder_rolloff_strength compresses bright highlights more gently.
        let softer = HdrDisplayCalibration {
            shoulder_rolloff_strength: 1.8,
            ..cal
        };
        assert!(
            softer.compress_hdr_radiance_nits(6.0, 7.35)
                < cal.compress_hdr_radiance_nits(6.0, 7.35)
        );

        // SDR fallback (200-nit peak == paper-white) collapses headroom cleanly to 1.0x.
        let sdr = HdrDisplayCalibration {
            paper_white_nits: 200.0,
            peak_scene_nits: 200.0,
            shoulder_rolloff_strength: 0.65,
        };
        let sdr_eval = sdr.evaluate_hdr_paper_white_scale(12.0);
        assert!((sdr_eval.specular_headroom_ratio - 1.0).abs() < 1e-4);
        assert!((sdr.compress_hdr_radiance_nits(8.0, 12.0) - 200.0).abs() < 1e-3);
    }

    #[test]
    fn p17_light_tree_node_32b_layout_1024plus_bvh_and_nee_at_ranking() {
        assert_eq!(std::mem::size_of::<LightTreeNodeGpu>(), 32);
        assert_eq!(std::mem::align_of::<LightTreeNodeGpu>(), 4);

        // Verify 32-byte node round-trip for AABB, flux, octahedral cone axis, and leaf/internal metadata.
        let node = LightTreeNodeGpu::pack(
            Vec3::new(-12.0, 1.0, -30.0),
            Vec3::new(18.0, 9.0, 10.0),
            128_000.0,
            Vec3::new(0.0, -0.8, -0.6).normalize(),
            0.5,
            0.25,
            3,
            true,
            AdaptiveLightKind::Headlight,
            true,
            42,
        );
        assert_eq!(node.to_le_bytes().len(), 32);
        assert!(node.is_leaf());
        assert_eq!(node.leaf_range(), Some((42, 45)));
        assert_eq!(node.dominant_kind(), AdaptiveLightKind::Headlight);
        assert!((node.flux_energy - 128_000.0).abs() < 1e-3);
        assert!(node.aabb_min().x <= -12.0 + 1e-2 && node.aabb_max().x >= 18.0 - 1e-2);
        assert!(node.cone_axis().dot(Vec3::new(0.0, -0.8, -0.6).normalize()) > 0.995);
        assert!((node.cos_theta_o() - 0.5).abs() < 0.02);
        assert!((node.cos_theta_e() - 0.25).abs() < 0.02);

        // Construct 1,280 logical nocturnal lights (streetlamps, sconces, lit windows, headlights)
        // across a 600 m boulevard district, lifting the legacy 32-lamp ceiling!
        let mut lights = Vec::with_capacity(1_280);
        for i in 0..1_280_u64 {
            let col = (i % 40) as f32;
            let row = (i / 40) as f32;
            let x = (col - 20.0) * 14.0;
            let z = (row - 16.0) * 16.0;
            let (kind, flux, y, range, cos_o, cos_e, dir) = match i % 4 {
                0 => (
                    AdaptiveLightKind::StreetLamp,
                    46_000.0,
                    3.5,
                    19.5,
                    -1.0,
                    -1.0,
                    Vec3::NEG_Y,
                ),
                1 => (
                    AdaptiveLightKind::Sconce,
                    6_500.0,
                    2.6,
                    12.0,
                    0.2,
                    0.0,
                    Vec3::new(0.0, -0.5, 0.866),
                ),
                2 => (
                    AdaptiveLightKind::LitWindow,
                    4_200.0,
                    5.2,
                    11.0,
                    0.0,
                    -0.2,
                    Vec3::new(0.0, -0.2, 0.98),
                ),
                _ => (
                    AdaptiveLightKind::Headlight,
                    28_000.0,
                    0.85,
                    28.0,
                    0.65,
                    0.45,
                    Vec3::Z,
                ),
            };
            lights.push(LogicalLight {
                id: i + 1,
                world_point: Point::new(x.round() as i32, z.round() as i32),
                position: Vec3::new(x, y, z),
                direction: dir,
                color: Color::srgb(1.0, 0.86, 0.62),
                flux_lumens: flux,
                range_m: range,
                cos_theta_o: cos_o,
                cos_theta_e: cos_e,
                kind,
                shadow_eligible: matches!(
                    kind,
                    AdaptiveLightKind::StreetLamp | AdaptiveLightKind::Headlight
                ),
                powered: true,
            });
        }

        let tree = AdaptiveLightTree::build_from_lights(lights);
        assert_eq!(tree.light_count(), 1_280);
        assert!((320..2_560).contains(&tree.node_count()));
        assert_eq!(tree.gpu_bytes_len(), tree.node_count() * 32);
        let root = &tree.nodes()[0];
        assert!(!root.is_leaf());
        assert!(
            root.flux_energy > 25_000_000.0,
            "root flux must equal total 1,280-light district energy"
        );

        let cam_pos = Vec3::new(0.0, 2.0, 0.0);
        let cam_fwd = Vec3::NEG_Z;
        let selected = tree.select_nee_at_active_lights(cam_pos, cam_fwd, 12);

        // Lifts the legacy 32-lamp ceiling while respecting the 12-light shadow budget!
        assert!(
            selected.len() > MAX_STREET_LAMPS && selected.len() == MAX_ACTIVE_LIGHT_TREE_POOL,
            "NEE-AT selection must lift legacy 32-lamp ceiling (got {})",
            selected.len()
        );
        let shadowed_count = selected.iter().filter(|s| s.casts_shadow).count();
        assert!(
            (1..=12).contains(&shadowed_count),
            "shadowed light count must stay within budget <= 12 (got {shadowed_count})"
        );

        // Verify strictly monotonic descending NEE-AT importance order and smooth tail taper.
        for pair in selected.windows(2) {
            assert!(
                pair[0].importance_weight >= pair[1].importance_weight,
                "selected lights must be ranked in descending NEE-AT importance"
            );
        }
        assert!((selected[0].smooth_gain - 1.0).abs() < 1e-4);
        assert!(
            selected
                .last()
                .is_some_and(|s| (0.35..1.0).contains(&s.smooth_gain))
        );

        // Top-ranked lights must prefer close high-flux emitters ahead of the camera (-Z) over far behind (+Z).
        let top_light = &tree.lights()[selected[0].light_index];
        assert!(
            (top_light.position - cam_pos).length() < 40.0,
            "highest NEE-AT importance light should be nearby, got dist={:.1} m",
            (top_light.position - cam_pos).length()
        );

        // Verify deterministic hierarchical stochastic sampling & 32 B/node GPU ShaderBuffer upload.
        let sample = tree.sample_nee_at_light(cam_pos, Vec3::Y, 0.37);
        assert!(sample.is_some_and(|(idx, pdf)| idx < tree.light_count() && pdf > 0.0));
        let mut live_tree = tree.clone();
        let (bounce_rgb, bounce_lux) =
            live_tree.evaluate_live_nocturnal_nee_at_bounce(cam_pos, Vec3::Y, 4, 0.125);
        assert!(live_tree.last_nee_at_sample_count == 4);
        assert!(bounce_lux > 0.0 && bounce_rgb.max_element() > 0.5);
        let gpu_buf = tree.to_shader_buffer();
        if let bevy::render::storage::ShaderBufferData::Initialized { data, .. } = &gpu_buf.data {
            assert_eq!(data.len(), tree.node_count() * 32);
        } else {
            panic!("expected initialized NEE-AT light tree ShaderBuffer");
        }
    }

    #[test]
    fn pack_point_light_id_has_zero_negative_y_bit31_collisions() {
        let mut ids = std::collections::HashSet::new();
        for x in [-100_000, -2, -1, 0, 1, 2, 100_000] {
            for y in [-100_000, -2, -1, 0, 1, 2, 100_000] {
                let id = pack_point_light_id(Point::new(x, y));
                assert!(
                    ids.insert(id),
                    "collision detected for ({x}, {y}) -> {id:#018x}"
                );
            }
        }
    }

    #[test]
    fn live_street_lamp_pool_populates_gpu_buffer_shadows_smooth_gain_and_camera_reselect() {
        let mut world = sandbox_world::Sandbox::new(42);
        world.set_clock_minute_of_day(21 * 60 + 14);
        let origin = world.player();
        let mut exp = Expedition::test_instance(world);
        exp.render_origin = origin;

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<Assets<ShaderBuffer>>();
        app.insert_resource(GlobalAmbientLight::default());
        app.insert_resource(QualityTier::Balanced);
        app.insert_resource(exp);
        app.add_plugins(CircadianLightingPlugin);

        let cam_entity = app
            .world_mut()
            .spawn((Camera3d::default(), Transform::from_xyz(0.0, 2.0, 0.0)))
            .id();

        // Spawn 16 curbside lamps around the camera so NEE-AT smooth_gain taper & 4-lamp shadow budget engage.
        for i in 0..16_i32 {
            let x = origin.x as f32 + (i % 4 - 2) as f32 * 8.0;
            let z = origin.y as f32 - 4.0 - (i / 4) as f32 * 8.0;
            app.world_mut()
                .spawn(crate::assembly_view::CurbsideLampAnchor(Vec3::new(
                    x, 3.5, z,
                )));
        }

        app.update();

        let tree = app.world().resource::<AdaptiveLightTree>();
        assert!(
            tree.gpu_buffer_handle.is_some(),
            "sync_street_lamp_pool must upload AdaptiveLightTree::to_shader_buffer() live"
        );
        assert!(
            tree.last_nee_at_sample_count > 0 && tree.last_nee_at_bounce_lux > 0.0,
            "sync_street_lamp_pool must evaluate live NEE-AT stochastic bounce via sample_nee_at_light()"
        );

        let mut shadow_count = 0usize;
        let mut tapered_seen = false;
        let mut intensities_frame1 = Vec::new();
        {
            let w = app.world_mut();
            let mut q = w.query::<(&ManagedStreetLamp, &PointLight, &Visibility)>();
            for (m, pl, vis) in q.iter(w) {
                if *vis != Visibility::Hidden {
                    if pl.shadow_maps_enabled {
                        shadow_count += 1;
                    }
                    if m.smooth_gain < 0.999 {
                        tapered_seen = true;
                    }
                    intensities_frame1.push((m.smooth_gain, pl.intensity));
                    assert!(pl.intensity <= NIGHT_LAMP_INTENSITY_CAP_LUMENS + 1e-2);
                }
            }
        }
        assert!(
            (1..=DEFAULT_SHADOWED_STREET_LAMP_BUDGET).contains(&shadow_count),
            "expected 1..={DEFAULT_SHADOWED_STREET_LAMP_BUDGET} shadowed streetlamps, got {shadow_count}"
        );
        assert!(
            tapered_seen,
            "expected NEE-AT smooth_gain tail taper on distant pooled lamps"
        );

        // Second frame without reanchor MUST preserve NEE-AT smooth_gain taper (never overwrite with flat base_intensity!).
        app.update();
        {
            let w = app.world_mut();
            let mut q = w.query::<(&ManagedStreetLamp, &PointLight, &Visibility)>();
            let mut max_int = 0.0_f32;
            let mut min_tapered = f32::MAX;
            for (m, pl, vis) in q.iter(w) {
                if *vis != Visibility::Hidden {
                    max_int = max_int.max(pl.intensity);
                    if m.smooth_gain < 0.95 {
                        min_tapered = min_tapered.min(pl.intensity);
                    }
                }
            }
            assert!(
                min_tapered < max_int * 0.95,
                "non-reanchor frame overwrote smooth_gain taper (min_tapered={min_tapered}, max={max_int})"
            );
        }

        // Rotate camera 180 deg within the same chunk -> triggers smooth NEE-AT re-selection!
        app.world_mut()
            .entity_mut(cam_entity)
            .insert(Transform::from_xyz(0.0, 2.0, 0.0).looking_to(Vec3::Z, Vec3::Y));
        app.update();
        let pool_res = app.world().resource::<StreetLampPool>();
        assert!(
            pool_res.last_cam_fwd.is_some_and(|f| f.dot(Vec3::Z) > 0.99),
            "camera rotation within same chunk must update NEE-AT selection"
        );
    }

    #[test]
    fn w12_night_2114_rebalance_rain_washout_trim_and_enclosed_archviz_ambient_isolation() {
        let clear = sample_weather(WeatherKind::Clear, 850);
        let clear_2114 = compute_circadian_lighting(
            WorldClock::new(21 * 60 + 14, 1),
            clear,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        // RTX 4090 calibrated nocturnal sweet spot: deep indigo sky & warm streetlamp pools
        // without crushing foreground pedestrian coats or street masonry.
        assert!(
            (6.95..=7.15).contains(&clear_2114.exposure_ev100),
            "21:14 Clear night EV100 must sit in 6.95..=7.15 sweet spot, got {}",
            clear_2114.exposure_ev100
        );
        assert!(
            (68.0..=86.0).contains(&clear_2114.ambient_brightness),
            "21:14 Clear night ambient must sit in 68..=86 without washout or crush, got {}",
            clear_2114.ambient_brightness
        );
        assert!(
            (0.18..=0.25).contains(&clear_2114.atmosphere_ibl_intensity),
            "21:14 Clear night IBL must stay ~0.21, got {}",
            clear_2114.atmosphere_ibl_intensity
        );
        let sky_rgb = clear_2114.sun_color.to_srgba();
        assert!(
            sky_rgb.red <= 0.12
                && sky_rgb.green <= 0.16
                && sky_rgb.blue <= 0.26
                && clear_2114.sun_illuminance <= 45.0,
            "21:14 nocturnal moonlight must keep Atmosphere::earth sky deep midnight indigo, got rgb=({},{},{}) lux={}",
            sky_rgb.red,
            sky_rgb.green,
            sky_rgb.blue,
            clear_2114.sun_illuminance
        );

        // Rain daytime trims overcast ambient/IBL washout so wet flagstones read dark and glossy.
        let rain = sample_weather(WeatherKind::Rain, 320);
        let rain_0714 = compute_circadian_lighting(
            WorldClock::new(7 * 60 + 14, 197),
            rain,
            QualityTier::Balanced,
            None,
            false,
            true,
        );
        assert!(
            rain_0714.ambient_brightness < 780.0,
            "Rain ambient must stay below 780 to prevent milky wet plaza washout, got {}",
            rain_0714.ambient_brightness
        );
        assert!(
            rain_0714.atmosphere_ibl_intensity <= 1.05,
            "Rain IBL must stay restrained so wet porous stone reads deep, got {}",
            rain_0714.atmosphere_ibl_intensity
        );

        // Enclosed ArchViz interior (`OakAndBrassTavern`) kills outdoor Fog & VolumetricFog even
        // when the player spawns 6m outside on the exterior apron while the camera is inside!
        let region = worldgen::regional::RegionalWorld::with_version(
            42,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
        )
        .expect("v400 regional world");
        let tavern = region
            .urban_ribbon_atlas()
            .interiors()
            .iter()
            .find(|u| u.archetype == worldgen::RotatedInteriorArchetype::OakAndBrassTavern)
            .expect("OakAndBrassTavern");
        let apron = tavern
            .frame
            .local_to_world([0.0, -(tavern.frame.obb.half_extents[1] + 5.5)]);
        let apron_pt = Point::new(apron[0].round() as i32, apron[1].round() as i32);
        let tavern_center = tavern.frame.obb.center;
        let mut world =
            sandbox_world::Sandbox::from_region_at(region, apron_pt).expect("tavern apron");
        world.set_clock_minute_of_day(7 * 60 + 14);
        world.set_weather_override(Some(WeatherKind::Fog));
        let mut exp = Expedition::test_instance(world);
        exp.render_origin = apron_pt;
        exp.camera_mode = crate::CameraMode::ArchVizPerspective;
        let cam_inside = Vec3::new(
            (tavern_center[0] - f64::from(apron_pt.x)) as f32,
            2.0,
            (tavern_center[1] - f64::from(apron_pt.y)) as f32,
        );

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(GlobalAmbientLight::default());
        app.insert_resource(QualityTier::High);
        app.insert_resource(exp);
        app.add_plugins(CircadianLightingPlugin);
        let cam = app
            .world_mut()
            .spawn((
                Camera3d::default(),
                Transform::from_translation(cam_inside),
                Exposure { ev100: 11.7 },
                DistanceFog::default(),
                AtmosphereEnvironmentMapLight {
                    intensity: 1.5,
                    ..default()
                },
                VolumetricFog {
                    ambient_intensity: 0.08,
                    ..default()
                },
                ColorGrading::default(),
            ))
            .id();
        app.update();

        let amb = app.world().resource::<GlobalAmbientLight>();
        assert!(
            (95.0..=135.0).contains(&amb.brightness),
            "enclosed ArchViz tavern ambient must sit in 95..=135 for zero dark-wood crush, got {}",
            amb.brightness
        );
        let fog = app.world().get::<DistanceFog>(cam).expect("camera fog");
        assert_eq!(
            fog.color.alpha(),
            0.0,
            "enclosed ArchViz tavern must force DistanceFog color alpha to 0.0"
        );
        assert_eq!(
            evaluate_fog_factor_at(&fog.falloff, fog.color.alpha(), 40.0),
            0.0,
            "enclosed ArchViz tavern must have literally zero fog extinction"
        );
        let vol_fog = app.world().get::<VolumetricFog>(cam).expect("vol fog");
        assert_eq!(
            vol_fog.ambient_intensity, 0.0,
            "enclosed ArchViz tavern must zero VolumetricFog ambient_intensity"
        );
        let exp_comp = app.world().get::<Exposure>(cam).expect("exposure");
        assert!(
            (7.70..=8.05).contains(&exp_comp.ev100),
            "enclosed ArchViz tavern target_ev must sit in 7.70..=8.05, got {}",
            exp_comp.ev100
        );
        let ibl = app
            .world()
            .get::<AtmosphereEnvironmentMapLight>(cam)
            .expect("ibl");
        assert!(
            (0.18..=0.26).contains(&ibl.intensity),
            "enclosed ArchViz tavern IBL must sit in 0.18..=0.26, got {}",
            ibl.intensity
        );

        // Residential/alley curbside P17 NEE-AT streetlamps must populate Plate D (-113462, -296462)
        // on Seed 42 v400 so warm amber streetlamp pools illuminate residential streets at 21:14!
        let night_region = worldgen::regional::RegionalWorld::with_version(
            42,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
        )
        .expect("v400 regional world");
        let night_pt = Point::new(-113_462, -296_462);
        let mut night_world = sandbox_world::Sandbox::from_region_at(night_region, night_pt)
            .expect("Plate D night world");
        night_world.set_clock_minute_of_day(21 * 60 + 14);
        night_world.set_weather_override(Some(WeatherKind::Clear));
        let mut night_exp = Expedition::test_instance(night_world);
        night_exp.render_origin = night_pt;
        night_exp.camera_mode = crate::CameraMode::ArchVizPerspective;

        let mut night_app = App::new();
        night_app.add_plugins(MinimalPlugins);
        night_app.init_resource::<Assets<ShaderBuffer>>();
        night_app.insert_resource(GlobalAmbientLight::default());
        night_app.insert_resource(QualityTier::High);
        night_app.insert_resource(night_exp);
        night_app.add_plugins(CircadianLightingPlugin);
        let night_cam = night_app
            .world_mut()
            .spawn((
                Camera3d::default(),
                Transform::from_xyz(0.0, 2.0, 0.0),
                Exposure { ev100: 11.7 },
                ColorGrading::default(),
            ))
            .id();
        night_app.update();

        let tree = night_app.world().resource::<AdaptiveLightTree>();
        let nearby_streetlamps = tree
            .lights()
            .iter()
            .filter(|l| l.kind == AdaptiveLightKind::StreetLamp && l.position.xz().length() <= 40.0)
            .count();
        assert!(
            nearby_streetlamps >= 2,
            "Plate D residential/alley street must have >= 2 curbside P17 streetlamp pools within 40m, got {nearby_streetlamps}"
        );
        let night_grade = night_app
            .world()
            .get::<ColorGrading>(night_cam)
            .expect("night grading");
        let shadows = &night_grade.shadows;
        let grade = |v: f32| {
            let contrasted = 0.5 + (v - 0.5) * shadows.contrast;
            (contrasted * shadows.gain + shadows.lift)
                .max(0.0)
                .powf(shadows.gamma.recip())
        };
        assert!(grade(0.0) < 1e-5, "unlit black should stay black");
        assert!(
            grade(0.002) > 0.001 && grade(0.008) > grade(0.002) * 3.0,
            "moonlit asphalt must retain shadow detail"
        );
        assert!(
            (night_grade.shadows.contrast - 1.06).abs() < 0.02
                && (night_grade.shadows.gain - 1.00).abs() < 0.02,
            "21:14 night grading must apply shadow_contrast=1.06 / shadow_gain=1.00, got ({}, {})",
            night_grade.shadows.contrast,
            night_grade.shadows.gain
        );

        // Verify live SmoothGiTensorTrainResource populated lazily once on Plate D (21:14) and
        // applied subtle urban canyon twilight bounce without altering enclosed Plate E!
        let gi_res = night_app.world().resource::<SmoothGiTensorTrainResource>();
        assert_eq!(gi_res.build_count(), 1);
        let gi_mod = gi_res.last_modulation();
        assert!(gi_mod.active);
        assert!(
            (3.5..=10.5).contains(&gi_mod.nocturnal_ambient_lift),
            "Plate D 21:14 SmoothGiTensorTrainResource must apply subtle urban canyon bounce (3.5..=10.5), got {}",
            gi_mod.nocturnal_ambient_lift
        );
        let enclosed_gi = app.world().resource::<SmoothGiTensorTrainResource>();
        assert!(
            !enclosed_gi.last_modulation().active,
            "enclosed ArchViz tavern (Plate E) must leave SmoothGiTensorTrain modulation strictly neutral"
        );
    }

    #[test]
    fn p23_live_smooth_gi_courtyard_daytime_fill_and_zero_steady_state_rebuilds() {
        let region = worldgen::regional::RegionalWorld::with_version(
            42,
            worldgen::regional::PCG_V3_REGION_GENERATOR_VERSION,
        )
        .expect("v400 regional world");
        let town_center = region.non_grid_towns().first().expect("v400 town").center;
        let mut world = sandbox_world::Sandbox::from_region_at(region, town_center)
            .expect("Plate B courtyard sandbox");
        world.set_clock_minute_of_day(13 * 60);
        world.set_weather_override(Some(WeatherKind::Clear));
        let mut exp = Expedition::test_instance(world);
        exp.render_origin = town_center;
        exp.force_exterior = true;
        exp.camera_mode = crate::CameraMode::ArchVizPerspective;

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<Assets<ShaderBuffer>>();
        app.insert_resource(GlobalAmbientLight::default());
        app.insert_resource(QualityTier::High);
        app.insert_resource(exp);
        app.add_plugins(CircadianLightingPlugin);

        let cam = app
            .world_mut()
            .spawn((
                Camera3d::default(),
                Transform::from_xyz(0.0, 4.0, 0.0),
                Exposure { ev100: 11.9 },
                AtmosphereEnvironmentMapLight {
                    intensity: 1.5,
                    ..default()
                },
            ))
            .id();

        app.update();
        let state = *app.world().resource::<CircadianLightingState>();
        let gi_res = app.world().resource::<SmoothGiTensorTrainResource>();
        assert_eq!(gi_res.build_count(), 1);
        let gi_mod = gi_res.last_modulation();
        assert!(gi_mod.active);
        assert!(gi_mod.ambient_scale > 1.02 && gi_mod.ambient_scale <= 1.14);
        let amb = app.world().resource::<GlobalAmbientLight>();
        assert!(
            amb.brightness > state.ambient_brightness * 1.02
                && amb.brightness <= state.ambient_brightness * 1.15,
            "daytime outdoor courtyard ambient ({}) must reflect gentle Smooth GI bounce over base ({})",
            amb.brightness,
            state.ambient_brightness
        );
        let ibl = app
            .world()
            .get::<AtmosphereEnvironmentMapLight>(cam)
            .expect("camera ibl");
        assert!(
            ibl.intensity > state.atmosphere_ibl_intensity
                && ibl.intensity <= state.atmosphere_ibl_intensity * 1.08,
            "daytime outdoor courtyard IBL ({}) must reflect gentle Smooth GI bounce over base ({})",
            ibl.intensity,
            state.atmosphere_ibl_intensity
        );

        // Steady-state camera pan inside the same district must NOT rebuild the TT-SVD cores.
        for step in 1..=6 {
            app.world_mut().entity_mut(cam).insert(Transform::from_xyz(
                step as f32 * 5.0,
                4.0,
                -3.0,
            ));
            app.update();
        }
        assert_eq!(
            app.world()
                .resource::<SmoothGiTensorTrainResource>()
                .build_count(),
            1,
            "steady-state frames inside the same urban district must never rebuild SmoothGiTensorTrain"
        );
    }
}
