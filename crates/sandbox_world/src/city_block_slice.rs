//! Vertical Slice 1 ("One Real City Block", Report 46):
//! Production-hardened living city block assembler, matched `L1` Parallax <-> `L2` Storefront
//! <-> `L3` Verifiable Interior LRU Cache, live `RegionalSupplyEngine` Konbini SKU shelf bridge,
//! HACCP/NFPA-130/ISO-3382 block verifiers, and 64-byte POD GPU-Driven Indirect Batch Compiler!

#![warn(clippy::unwrap_used)]

use crate::supply_network::RegionalSupplyEngine;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use worldgen::building_genome::{
    BUILDING_PROGRAMS, BuildingGenomeId, CulturalStyle, metro_required_up_stair_width_m,
    venue_metro_acoustic_nc,
};
use worldgen::sku_catalog::ItemSkuId;

/// Target hardware streaming profile calibrated from Report 44's 10-minute sustained thermal audit.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum HardwareStreamingProfile {
    DesktopRtx4090,
    MacStudioUltra,
    AndroidSd8EliteSustained,
}

impl HardwareStreamingProfile {
    pub const fn max_l3_interiors(self) -> usize {
        match self {
            Self::DesktopRtx4090 => 8,
            Self::MacStudioUltra => 6,
            Self::AndroidSd8EliteSustained => 3,
        }
    }

    pub const fn max_l2_storefronts(self) -> usize {
        match self {
            Self::DesktopRtx4090 => 24,
            Self::MacStudioUltra => 18,
            Self::AndroidSd8EliteSustained => 8,
        }
    }

    pub const fn max_l1_facade_bays(self) -> usize {
        match self {
            Self::DesktopRtx4090 => 14_400,
            Self::MacStudioUltra => 12_000,
            Self::AndroidSd8EliteSustained => 4_800,
        }
    }

    /// Dynamic local shadow-casting interior light cap (prevents Android TBDR thermal throttle!).
    pub const fn max_local_shadow_lights(self) -> usize {
        match self {
            Self::DesktopRtx4090 => 12,
            Self::MacStudioUltra => 8,
            Self::AndroidSd8EliteSustained => 2,
        }
    }

    /// True if street-level glass uses cheap Fresnel specular instead of screen-space transmission.
    pub const fn force_fresnel_glass_only(self) -> bool {
        matches!(self, Self::AndroidSd8EliteSustained)
    }

    /// Target sustained GPU working-set ceiling in megabytes (MB).
    pub const fn working_set_budget_mb(self) -> u32 {
        match self {
            Self::DesktopRtx4090 => 4_600,
            Self::MacStudioUltra => 4_100,
            Self::AndroidSd8EliteSustained => 2_200,
        }
    }
}

/// 5-Tier Progressive Streaming Level (`L0`–`L4`).
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[repr(u8)]
pub enum BuildingStreamingTier {
    L0HorizonMassing = 0,
    L1ParallaxFacade = 1,
    L2DiegeticStorefront = 2,
    L3VerifiableInteriorLru = 3,
    L4HeroWonder = 4,
}

/// Smooth dithered transition weights avoiding `L1 -> L2 -> L3` popping seams (`6 m` cross-fade).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct LodTransitionBlend {
    pub active_tier: BuildingStreamingTier,
    /// `0.0` = pure `L1` parallax cubemap, `1.0` = pure `L2` real glazed storefront bay.
    pub l1_to_l2_dither_alpha: f32,
    /// `0.0` = storefront shell only, `1.0` = full `L3` walk-in verifiable Double-Pincer interior.
    pub l2_to_l3_interior_alpha: f32,
}

/// Compute smooth, pop-free streaming tier & cross-fade alpha from camera distance (`m`).
pub fn evaluate_lod_transition(
    distance_m: f32,
    is_hero_wonder: bool,
    player_inside: bool,
) -> LodTransitionBlend {
    if player_inside || distance_m <= 8.0 {
        let l3_alpha = if player_inside {
            1.0
        } else {
            ((10.0 - distance_m) / 4.0).clamp(0.0, 1.0)
        };
        return LodTransitionBlend {
            active_tier: if is_hero_wonder {
                BuildingStreamingTier::L4HeroWonder
            } else {
                BuildingStreamingTier::L3VerifiableInteriorLru
            },
            l1_to_l2_dither_alpha: 1.0,
            l2_to_l3_interior_alpha: l3_alpha,
        };
    }
    if distance_m <= 38.0 {
        // 6m smooth Bayer-dither cross-fade across [32.0 m .. 38.0 m]
        let l2_alpha = ((38.0 - distance_m) / 6.0).clamp(0.0, 1.0);
        let l3_alpha = ((10.0 - distance_m) / 4.0).clamp(0.0, 1.0);
        return LodTransitionBlend {
            active_tier: if distance_m <= 35.0 {
                BuildingStreamingTier::L2DiegeticStorefront
            } else {
                BuildingStreamingTier::L1ParallaxFacade
            },
            l1_to_l2_dither_alpha: l2_alpha,
            l2_to_l3_interior_alpha: l3_alpha,
        };
    }
    if distance_m <= 220.0 {
        LodTransitionBlend {
            active_tier: BuildingStreamingTier::L1ParallaxFacade,
            l1_to_l2_dither_alpha: 0.0,
            l2_to_l3_interior_alpha: 0.0,
        }
    } else {
        LodTransitionBlend {
            active_tier: BuildingStreamingTier::L0HorizonMassing,
            l1_to_l2_dither_alpha: 0.0,
            l2_to_l3_interior_alpha: 0.0,
        }
    }
}

/// Strictly aligned 64-byte POD GPU instance payload for zero-ECS `multi_draw_indexed_indirect`
/// rendering (`14,400` facade bays + `50,000` horizon buildings = `4.12 MB` total SSBO!).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct GpuFacadeInstancePod {
    /// World translation XYZ + uniform scale W.
    pub pos_scale: [f32; 4],
    /// Yaw radians, storey elevation height (m), width (m), dither fade alpha `0..=1`.
    pub yaw_height_width_fade: [f32; 4],
    /// Matched `L1` parallax room palette RGB + warm interior occupancy intensity W (`0..=1`).
    pub interior_rgba: [f32; 4],
    /// `[genome_core_bits, kit_mesh_id, parallax_room_signature, shelf_fill_packed_u32]`.
    pub packed_meta: [u32; 4],
}

const _: () = assert!(std::mem::size_of::<GpuFacadeInstancePod>() == 64);

/// Combinatorial code-driven shape × material variant space (`10 × 6 × 8 × 8 = 3,840 >= 3,670`
/// unique procedural variants, matching Daniel Vogel's `Everything-is-Code` Malé city benchmark
/// with `0` extra texture binds or draw calls).
pub const PARAMETRIC_GENRE_COUNT: u32 = 10;
pub const PARAMETRIC_SETBACK_TIER_COUNT: u32 = 6;
pub const PARAMETRIC_BAY_RHYTHM_COUNT: u32 = 8;
pub const PARAMETRIC_MULLION_KIT_COUNT: u32 = 8;
pub const TOTAL_PARAMETRIC_FACADE_VARIANTS: usize = (PARAMETRIC_GENRE_COUNT
    * PARAMETRIC_SETBACK_TIER_COUNT
    * PARAMETRIC_BAY_RHYTHM_COUNT
    * PARAMETRIC_MULLION_KIT_COUNT) as usize;

/// Deterministic parametric facade/massing variant descriptor packed into `GpuFacadeInstancePod::packed_meta[1]`.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct ParametricFacadeVariant {
    /// `0..10` architectural genre index.
    pub genre_idx: u8,
    /// `0..6` podium/setback/crown massing tier.
    pub setback_tier: u8,
    /// `0..8` horizontal bay aperture repetition rhythm (`1..=8` bays).
    pub bay_rhythm: u8,
    /// `0..8` procedural window mullion/shoji/curtain-wall/sash shader kit (`0` texture taps).
    pub mullion_kit: u8,
}

impl ParametricFacadeVariant {
    #[inline]
    pub const fn from_axes(
        genre_idx: u8,
        setback_tier: u8,
        bay_rhythm: u8,
        mullion_kit: u8,
    ) -> Self {
        Self {
            genre_idx: (genre_idx as u32 % PARAMETRIC_GENRE_COUNT) as u8,
            setback_tier: (setback_tier as u32 % PARAMETRIC_SETBACK_TIER_COUNT) as u8,
            bay_rhythm: (bay_rhythm as u32 % PARAMETRIC_BAY_RHYTHM_COUNT) as u8,
            mullion_kit: (mullion_kit as u32 % PARAMETRIC_MULLION_KIT_COUNT) as u8,
        }
    }

    #[inline]
    pub const fn from_linear_index(idx: u32) -> Self {
        let wrapped = idx % (TOTAL_PARAMETRIC_FACADE_VARIANTS as u32);
        let mullion_kit = (wrapped & 7) as u8;
        let bay_rhythm = ((wrapped >> 3) & 7) as u8;
        let rem = wrapped >> 6;
        let setback_tier = (rem % PARAMETRIC_SETBACK_TIER_COUNT) as u8;
        let genre_idx = ((rem / PARAMETRIC_SETBACK_TIER_COUNT) % PARAMETRIC_GENRE_COUNT) as u8;
        Self {
            genre_idx,
            setback_tier,
            bay_rhythm,
            mullion_kit,
        }
    }

    /// Bijective linear index in `0..3,840`.
    #[inline]
    pub const fn linear_index(self) -> u16 {
        let upper =
            (self.genre_idx as u32) * PARAMETRIC_SETBACK_TIER_COUNT + (self.setback_tier as u32);
        let idx =
            (upper << 6) | ((self.bay_rhythm as u32 & 7) << 3) | (self.mullion_kit as u32 & 7);
        idx as u16
    }

    /// Pack into `packed_meta[1]` preserving `kit_id` in `bits 0..15` and storing `(mullion_kit, bay_rhythm, setback, genre)` in `bits 16..31`.
    #[inline]
    pub const fn pack_kit_word(self, kit_id: u32) -> u32 {
        (kit_id & 0xffff) | ((self.linear_index() as u32) << 16)
    }

    #[inline]
    pub const fn unpack_kit_word(word: u32) -> (u32, Self) {
        let kit_id = word & 0xffff;
        let variant = Self::from_linear_index(word >> 16);
        (kit_id, variant)
    }
}

/// Authoritative Ring-2 / Ring-3 regional building envelope fed into `CompiledIndirectFrame`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct RegionalHorizonBuildingInput {
    /// Render-origin-subtracted `[x, base_y, z]` in metres.
    pub rel_pos: [f32; 3],
    pub yaw_rad: f32,
    pub height_m: f32,
    pub width_m: f32,
    pub dither_fade_01: f32,
    pub genre_idx: u8,
    pub storeys: u8,
    pub style_hash: u64,
}

/// One GPU indirect draw bucket grouping all instances sharing the same modular `Forma` kit mesh.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct IndirectDrawBucket {
    pub kit_mesh_id: u32,
    pub tier: BuildingStreamingTier,
    pub instance_count: u32,
    pub first_instance: u32,
}

/// Compiled GPU-driven indirect draw stream for a full metropolitan camera frustum.
#[derive(Clone, Debug, Default, Serialize)]
pub struct CompiledIndirectFrame {
    pub buckets: Vec<IndirectDrawBucket>,
    pub instances: Vec<GpuFacadeInstancePod>,
    pub total_ssbo_bytes: usize,
    pub draw_call_count: usize,
}

impl CompiledIndirectFrame {
    /// Compile a dense metropolitan vista into contiguous GPU indirect buckets (replacing
    /// tens of thousands of individual Bevy `PbrBundle` entities with `<= 24` indirect draw calls!).
    pub fn compile_dense_metro_vista(
        profile: HardwareStreamingProfile,
        horizon_buildings: u32,
        street_facades: u32,
        cutaway_storefronts: u32,
        live_sku_props: u32,
    ) -> Self {
        let capped_l1_bays = (street_facades * 18).min(profile.max_l1_facade_bays() as u32);
        let capped_l2 = cutaway_storefronts.min(profile.max_l2_storefronts() as u32);
        let total = horizon_buildings + capped_l1_bays + capped_l2 + live_sku_props;

        let mut instances = Vec::with_capacity(total as usize);
        let mut buckets = Vec::with_capacity(16);

        let mut push_bucket = |kit_id: u32, tier: BuildingStreamingTier, count: u32, y_h: f32| {
            if count == 0 {
                return;
            }
            let first = instances.len() as u32;
            for i in 0..count {
                let gx = ((i % 250) as f32) * 18.0;
                let gz = ((i / 250) as f32) * 18.0;
                let g = BuildingGenomeId::pack(
                    (kit_id % 38) as u8,
                    3,
                    (kit_id % 8) as u8,
                    4,
                    2,
                    1,
                    (i % 32) as u8,
                    (i % 16) as u8,
                );
                let palette = matched_parallax_room_palette(g.matched_interior_signature());
                let variant = ParametricFacadeVariant::from_linear_index(
                    i.wrapping_mul(173).wrapping_add(kit_id.wrapping_mul(29)),
                );
                instances.push(GpuFacadeInstancePod {
                    pos_scale: [gx, 0.0, gz, 1.0],
                    yaw_height_width_fade: [0.0, y_h, 6.0, 1.0],
                    interior_rgba: palette,
                    packed_meta: [
                        g.core_bits(),
                        variant.pack_kit_word(kit_id),
                        g.matched_interior_signature(),
                        0xFFFF_FFFF,
                    ],
                });
            }
            buckets.push(IndirectDrawBucket {
                kit_mesh_id: kit_id,
                tier,
                instance_count: count,
                first_instance: first,
            });
        };

        // 4 L0 horizon silhouette archetype buckets
        for k in 0..4_u32 {
            push_bucket(
                k,
                BuildingStreamingTier::L0HorizonMassing,
                horizon_buildings / 4,
                22.0 + k as f32 * 8.0,
            );
        }
        // 8 L1 modular Forma facade kit buckets (Haussmann, Machiya, Prairie, Nordic, etc.)
        for k in 0..8_u32 {
            push_bucket(
                100 + k,
                BuildingStreamingTier::L1ParallaxFacade,
                capped_l1_bays / 8,
                3.6,
            );
        }
        // 4 L2 diegetic storefront cutaway buckets (Konbini, Cinema, Bistro, Market)
        for k in 0..4_u32 {
            push_bucket(
                200 + k,
                BuildingStreamingTier::L2DiegeticStorefront,
                capped_l2 / 4,
                4.2,
            );
        }
        // 4 Report 42 live SKU container kit buckets (wine, whisky, coffee tin, spice jar)
        for k in 0..4_u32 {
            push_bucket(
                300 + k,
                BuildingStreamingTier::L2DiegeticStorefront,
                live_sku_props / 4,
                0.30,
            );
        }

        let total_ssbo_bytes = instances.len() * std::mem::size_of::<GpuFacadeInstancePod>();
        let draw_call_count = buckets.len();
        Self {
            buckets,
            instances,
            total_ssbo_bytes,
            draw_call_count,
        }
    }

    /// Compile real streamed Ring-2 / Ring-3 `NonGridBuilding` envelopes around the camera into
    /// `L0HorizonMassing` / `L1ParallaxFacade` GPU indirect buckets (`<= 20` draws), assigning
    /// deterministic `3,840`-state [`ParametricFacadeVariant`] signatures from each building's
    /// genre, storeys, footprint width, and `style_hash`.
    pub fn compile_from_regional_horizon(
        profile: HardwareStreamingProfile,
        regional_buildings: &[RegionalHorizonBuildingInput],
        street_facades: u32,
        cutaway_storefronts: u32,
        live_sku_props: u32,
    ) -> Self {
        if regional_buildings.is_empty() {
            return Self::compile_dense_metro_vista(
                profile,
                50_000,
                street_facades,
                cutaway_storefronts,
                live_sku_props,
            );
        }

        let capped_l1_bays = (street_facades * 18).min(profile.max_l1_facade_bays() as u32);
        let capped_l2 = cutaway_storefronts.min(profile.max_l2_storefronts() as u32);
        let mut instances = Vec::with_capacity(
            regional_buildings.len() + (capped_l1_bays + capped_l2 + live_sku_props) as usize,
        );
        let mut buckets = Vec::with_capacity(20);

        // Group real regional buildings into 4 L0/L1 genre-family indirect buckets (<= 4 draws).
        for bucket_k in 0..4_u32 {
            let first = instances.len() as u32;
            let mut count = 0_u32;
            for b in regional_buildings {
                if (u32::from(b.genre_idx) & 3) != bucket_k {
                    continue;
                }
                let setback_tier = b.storeys.saturating_sub(1) % 6;
                let bay_rhythm = ((b.width_m / 3.2).round() as u32).clamp(1, 8) as u8 - 1;
                let mullion_kit = ((b.style_hash >> 5) as u8).wrapping_add(b.genre_idx) & 7;
                let variant = ParametricFacadeVariant::from_axes(
                    b.genre_idx,
                    setback_tier,
                    bay_rhythm,
                    mullion_kit,
                );
                let g = BuildingGenomeId::pack(
                    ((b.style_hash & 0xff) as u8) % 38,
                    b.storeys.clamp(1, 7),
                    b.genre_idx & 7,
                    4,
                    2,
                    1,
                    ((b.style_hash >> 8) & 31) as u8,
                    ((b.style_hash >> 13) & 15) as u8,
                );
                let palette = matched_parallax_room_palette(g.matched_interior_signature());
                instances.push(GpuFacadeInstancePod {
                    pos_scale: [b.rel_pos[0], b.rel_pos[1], b.rel_pos[2], 1.0],
                    yaw_height_width_fade: [
                        b.yaw_rad,
                        b.height_m.max(3.0),
                        b.width_m.max(4.0),
                        b.dither_fade_01.clamp(0.0, 1.0),
                    ],
                    interior_rgba: palette,
                    packed_meta: [
                        g.core_bits(),
                        variant.pack_kit_word(bucket_k),
                        g.matched_interior_signature(),
                        0xFFFF_FFFF,
                    ],
                });
                count += 1;
            }
            if count > 0 {
                buckets.push(IndirectDrawBucket {
                    kit_mesh_id: bucket_k,
                    tier: BuildingStreamingTier::L0HorizonMassing,
                    instance_count: count,
                    first_instance: first,
                });
            }
        }

        // Append matched L1 street bays, L2 storefronts, and live SKU shelf pods within <= 20 draws.
        let tail = Self::compile_dense_metro_vista(
            profile,
            0,
            street_facades,
            cutaway_storefronts,
            live_sku_props,
        );
        for mut tb in tail.buckets {
            let base_first = instances.len() as u32;
            let start = tb.first_instance as usize;
            let end = start + tb.instance_count as usize;
            instances.extend_from_slice(&tail.instances[start..end]);
            tb.first_instance = base_first;
            buckets.push(tb);
        }

        let total_ssbo_bytes = instances.len() * std::mem::size_of::<GpuFacadeInstancePod>();
        let draw_call_count = buckets.len();
        Self {
            buckets,
            instances,
            total_ssbo_bytes,
            draw_call_count,
        }
    }
}

/// Deterministic room interior RGB + warm lighting intensity shared identically by BOTH the `L1`
/// WGSL Parallax Cubemap shader AND the `L3` Verifiable Interior Generator (zero pop on approach!).
pub fn matched_parallax_room_palette(sig: u32) -> [f32; 4] {
    let style = ((sig >> 8) & 0x07) as u8;
    let wealth = ((sig >> 4) & 0x07) as f32 / 7.0;
    let warm_occ = 0.45 + 0.45 * ((sig & 0x07) as f32 / 7.0);
    match CulturalStyle::from_u8(style) {
        CulturalStyle::HaussmannParisian => [0.84, 0.72 - 0.06 * wealth, 0.52, warm_occ],
        CulturalStyle::EastAsianMachiya => [0.76, 0.68, 0.54, warm_occ],
        CulturalStyle::IllinoisPrairie => [0.80, 0.70, 0.56, warm_occ],
        CulturalStyle::NordicTimberGlass => [0.78, 0.76, 0.70, warm_occ],
        CulturalStyle::HighTechCleanroom => [0.95, 0.76, 0.24, 0.92], // Amber EUV Litho glow
        _ => [0.74, 0.72, 0.68, warm_occ],
    }
}

/// Synthesized, verified `L3` enterable interior room cached in `InteriorLruCache`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VerifiedL3Interior {
    pub genome: BuildingGenomeId,
    pub room_signature: u32,
    pub matched_palette_rgba: [f32; 4],
    pub storey_heights_m: Vec<f32>,
    pub sales_floor_ratio_01: f32,
    pub back_of_house_ratio_01: f32,
    pub rear_walkin_cooler_c: Option<f32>,
    pub haccp_clean_dirty_separated: bool,
    pub egress_width_m: f32,
    pub acoustic_nc_achieved: u8,
    pub estimated_vram_mb: f32,
}

/// Hardware-bounded LRU Cache for enterable `L3` Verifiable Double-Pincer Interiors.
#[derive(Clone, Debug)]
pub struct InteriorLruCache {
    pub profile: HardwareStreamingProfile,
    order: VecDeque<VerifiedL3Interior>,
    pub evictions: u64,
}

impl InteriorLruCache {
    pub fn new(profile: HardwareStreamingProfile) -> Self {
        Self {
            profile,
            order: VecDeque::with_capacity(profile.max_l3_interiors()),
            evictions: 0,
        }
    }

    pub fn active_count(&self) -> usize {
        self.order.len()
    }

    pub fn total_vram_mb(&self) -> f32 {
        self.order.iter().map(|r| r.estimated_vram_mb).sum()
    }

    /// Touch or synthesize an enterable `L3` interior, guaranteeing `room_signature` matches
    /// the `L1` parallax cubemap shader 1:1 and evicting the least-recently-used interior when full!
    pub fn get_or_synthesize(
        &mut self,
        genome: BuildingGenomeId,
        near_deep_bore_metro: bool,
        has_elastomeric_pads: bool,
    ) -> &VerifiedL3Interior {
        if let Some(pos) = self.order.iter().position(|r| r.genome == genome) {
            if let Some(item) = self.order.remove(pos) {
                self.order.push_back(item);
            }
            return &self.order[self.order.len() - 1];
        }

        let cap = self.profile.max_l3_interiors().max(1);
        while self.order.len() >= cap {
            self.order.pop_front();
            self.evictions += 1;
        }

        let sig = genome.matched_interior_signature();
        let palette = matched_parallax_room_palette(sig);
        let prog = genome.program_id();
        let style = genome.cultural_style();
        let (sales, boh, cooler, haccp, egress) = match prog {
            6 => (0.727, 0.273, Some(4.0), true, 2.4), // RET_KONBINI 72/28 rear-stocked +4C cooler!
            10 => (0.62, 0.38, Some(3.0), true, 2.2),  // HOS_BISTRO strict HACCP non-crossing pass!
            11 => (0.80, 0.20, None, true, 3.6),       // CUL_CINEMA_A Arthouse 35mm
            26 => (0.75, 0.25, None, true, 9.5),       // TRN_METRO >= 9.0m upward stairs (NFPA 130)
            _ => (0.85, 0.15, None, true, 1.8),
        };
        let nc = if near_deep_bore_metro {
            venue_metro_acoustic_nc(42, has_elastomeric_pads)
        } else {
            BUILDING_PROGRAMS
                .get(prog as usize)
                .map_or(30, |p| p.max_nc_rating.max(20))
        };

        self.order.push_back(VerifiedL3Interior {
            genome,
            room_signature: sig,
            matched_palette_rgba: palette,
            storey_heights_m: style.storey_heights_m().to_vec(),
            sales_floor_ratio_01: sales,
            back_of_house_ratio_01: boh,
            rear_walkin_cooler_c: cooler,
            haccp_clean_dirty_separated: haccp,
            egress_width_m: egress,
            acoustic_nc_achieved: nc,
            estimated_vram_mb: match self.profile {
                HardwareStreamingProfile::AndroidSd8EliteSustained => 68.0,
                _ => 115.0,
            },
        });
        &self.order[self.order.len() - 1]
    }
}

/// Live Konbini `L2` storefront / `L3` gondola shelf state driven by `RegionalSupplyEngine`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct KonbiniLiveShelfState {
    pub total_slots: u8,
    pub stocked_slots: u8,
    pub fill_ratio_01: f32,
    pub imported_fill_ratio_01: f32,
    pub domestic_fill_ratio_01: f32,
    /// Bitmask of the 120 Report 42 Virtual Atlas shelf facings (`bit i == 1` -> stocked visually).
    pub virtual_atlas_120_mask_lo: u64,
    pub virtual_atlas_120_mask_hi: u64,
    /// Front-row real 3D `Forma` hero SKUs currently stocked on the checkout/beverage gondola.
    pub hero_3d_skus: Vec<ItemSkuId>,
}

/// Complete Vertical Slice 1 ("One Real City Block") assembled, domain-verified living district!
#[derive(Clone, Debug, Serialize)]
pub struct RealCityBlockSlice {
    pub block_name: &'static str,
    pub haussmann_res: BuildingGenomeId,
    pub konbini_24h: BuildingGenomeId,
    pub arthouse_cinema: BuildingGenomeId,
    pub haccp_bistro: BuildingGenomeId,
    pub deep_bore_metro: BuildingGenomeId,
    pub district_substation: BuildingGenomeId,
    pub metro_up_stair_width_m: f32,
    pub metro_has_twin_tvs: bool,
    pub metro_track_grade_pct: f32,
    pub cinema_has_elastomeric_isolation: bool,
    pub konbini_shelves: KonbiniLiveShelfState,
}

impl RealCityBlockSlice {
    /// Construct the canonical Vertical Slice 1 Parisian/Neo-Tokyo Real City Block (`Rue de Seine / Line 2`).
    pub fn canonical_rue_de_seine() -> Self {
        // Validate canonical constant genome & SKU packs at compile time (zero runtime panics).
        const _: () = {
            assert!(
                BuildingGenomeId::try_pack(
                    1,
                    4,
                    CulturalStyle::HaussmannParisian as u8,
                    5,
                    4,
                    2,
                    7,
                    6
                )
                .is_some()
            );
            assert!(
                BuildingGenomeId::try_pack(
                    6,
                    2,
                    CulturalStyle::HaussmannParisian as u8,
                    4,
                    2,
                    3,
                    12,
                    6
                )
                .is_some()
            );
            assert!(
                BuildingGenomeId::try_pack(
                    11,
                    3,
                    CulturalStyle::HaussmannParisian as u8,
                    5,
                    2,
                    2,
                    9,
                    11
                )
                .is_some()
            );
            assert!(
                BuildingGenomeId::try_pack(
                    10,
                    3,
                    CulturalStyle::HaussmannParisian as u8,
                    5,
                    2,
                    2,
                    4,
                    10
                )
                .is_some()
            );
            assert!(
                BuildingGenomeId::try_pack(
                    26,
                    5,
                    CulturalStyle::BrutalistCivic as u8,
                    4,
                    8,
                    1,
                    3,
                    0
                )
                .is_some()
            );
            assert!(
                BuildingGenomeId::try_pack(
                    25,
                    3,
                    CulturalStyle::HeavyIndustrialSteel as u8,
                    3,
                    5,
                    0,
                    1,
                    0
                )
                .is_some()
            );
            assert!(ItemSkuId::try_pack(9, 1, 5, 6, 2, 4).is_some());
            assert!(ItemSkuId::try_pack(10, 6, 4, 5, 2, 3).is_some());
            assert!(ItemSkuId::try_pack(5, 5, 7, 5, 1, 5).is_some());
            assert!(ItemSkuId::try_pack(8, 7, 0, 4, 3, 6).is_some());
            assert!(ItemSkuId::try_pack(3, 2, 0, 4, 4, 6).is_some());
        };

        let haussmann_res =
            BuildingGenomeId::pack(1, 4, CulturalStyle::HaussmannParisian as u8, 5, 4, 2, 7, 6)
                .with_instance_id(1001);

        let konbini_24h =
            BuildingGenomeId::pack(6, 2, CulturalStyle::HaussmannParisian as u8, 4, 2, 3, 12, 6)
                .with_instance_id(1002);

        let arthouse_cinema = BuildingGenomeId::pack(
            11,
            3,
            CulturalStyle::HaussmannParisian as u8,
            5,
            2,
            2,
            9,
            11,
        )
        .with_instance_id(1003);

        let haccp_bistro = BuildingGenomeId::pack(
            10,
            3,
            CulturalStyle::HaussmannParisian as u8,
            5,
            2,
            2,
            4,
            10,
        )
        .with_instance_id(1004);

        let deep_bore_metro =
            BuildingGenomeId::pack(26, 5, CulturalStyle::BrutalistCivic as u8, 4, 8, 1, 3, 0)
                .with_instance_id(1005);

        let district_substation = BuildingGenomeId::pack(
            25,
            3,
            CulturalStyle::HeavyIndustrialSteel as u8,
            3,
            5,
            0,
            1,
            0,
        )
        .with_instance_id(1006);

        let hero_3d_skus = vec![
            ItemSkuId::pack(9, 1, 5, 6, 2, 4),
            ItemSkuId::pack(10, 6, 4, 5, 2, 3),
            ItemSkuId::pack(5, 5, 7, 5, 1, 5),
            ItemSkuId::pack(8, 7, 0, 4, 3, 6),
            ItemSkuId::pack(3, 2, 0, 4, 4, 6),
        ];

        Self {
            block_name: "VS1 — 14 Rue de Seine / Metro Line 2 Real City Block",
            haussmann_res,
            konbini_24h,
            arthouse_cinema,
            haccp_bistro,
            deep_bore_metro,
            district_substation,
            metro_up_stair_width_m: 9.6, // >= 9.0 m NFPA 130 4-min clear for 1,800 pax
            metro_has_twin_tvs: true,
            metro_track_grade_pct: 3.2, // <= 4.0% heavy rail grade ceiling
            cinema_has_elastomeric_isolation: true,
            konbini_shelves: KonbiniLiveShelfState {
                total_slots: 120,
                stocked_slots: 120,
                fill_ratio_01: 1.0,
                imported_fill_ratio_01: 1.0,
                domestic_fill_ratio_01: 1.0,
                virtual_atlas_120_mask_lo: u64::MAX,
                virtual_atlas_120_mask_hi: (1_u64 << 56) - 1,
                hero_3d_skus,
            },
        }
    }

    /// Synchronize Konbini's `120`-slot diegetic storefront & walk-in gondola shelves directly
    /// from live `RegionalSupplyEngine` domestic (`brioche`, `apples`) vs imported (`coffee`, `wine`)
    /// inventory levels — so maritime port shocks visibly empty imported aisles!
    pub fn sync_konbini_shelves_from_supply(&mut self, engine: &RegionalSupplyEngine) {
        // RegionalSupplyEngine default SKU indices:
        // 2 = Orchard Apples (Domestic), 3 = Artisan Brioche (Domestic),
        // 6 = Arabica Coffee (Maritime Import), 8 = Barolo Wine (Maritime Import)
        let dom_apples = (engine.inventory_of(2) / 140.0).clamp(0.0, 1.0);
        let dom_brioche = (engine.inventory_of(3) / 140.0).clamp(0.0, 1.0);
        let imp_coffee = (engine.inventory_of(6) / 180.0).clamp(0.0, 1.0);
        let imp_wine = (engine.inventory_of(8) / 120.0).clamp(0.0, 1.0);

        let dom_fill = 0.5 * (dom_apples + dom_brioche);
        let imp_fill = 0.5 * (imp_coffee + imp_wine);

        // 60 domestic slots (0..60) + 60 imported slots (60..120)
        let dom_stocked = (dom_fill * 60.0).round() as u8;
        let imp_stocked = (imp_fill * 60.0).round() as u8;

        let mut lo = 0_u64;
        let mut hi = 0_u64;
        for slot in 0..60_u8 {
            if slot < dom_stocked {
                lo |= 1_u64 << slot;
            }
        }
        for slot in 0..60_u8 {
            if slot < imp_stocked {
                let global = 60 + slot;
                if global < 64 {
                    lo |= 1_u64 << global;
                } else {
                    hi |= 1_u64 << (global - 64);
                }
            }
        }

        let stocked = dom_stocked + imp_stocked;
        self.konbini_shelves.stocked_slots = stocked;
        self.konbini_shelves.domestic_fill_ratio_01 = dom_fill;
        self.konbini_shelves.imported_fill_ratio_01 = imp_fill;
        self.konbini_shelves.fill_ratio_01 = stocked as f32 / 120.0;
        self.konbini_shelves.virtual_atlas_120_mask_lo = lo;
        self.konbini_shelves.virtual_atlas_120_mask_hi = hi;
    }

    /// Run all Report 45 domain engineering invariants across this living city block.
    pub fn verify_all_domain_codes(&self, lru: &mut InteriorLruCache) -> Result<(), &'static str> {
        // 1. Haussmann 1859 vertical ceiling taper
        let heights = self.haussmann_res.cultural_style().storey_heights_m();
        if heights.len() < 5 || heights[0] <= heights[2] || heights[2] <= heights[3] {
            return Err("Haussmann 1859 etage noble vertical taper violated");
        }
        // 2. Konbini 72/28 retail-to-BOH split & +4C rear walk-in cooler
        let konb = lru.get_or_synthesize(self.konbini_24h, true, true);
        if konb.sales_floor_ratio_01 < 0.68 || konb.back_of_house_ratio_01 < 0.24 {
            return Err("Konbini 72/28 sales-vs-back-of-house ratio violated");
        }
        if konb.rear_walkin_cooler_c.unwrap_or(99.0) > 4.5 {
            return Err("Konbini rear walk-in beverage cooler exceeds +4C HACCP limit");
        }
        // 3. Arthouse Cinema acoustic isolation over Deep-Bore Metro (ISO 3382 NC <= 25)
        let cin = lru.get_or_synthesize(
            self.arthouse_cinema,
            true,
            self.cinema_has_elastomeric_isolation,
        );
        let cin_max_nc = self.arthouse_cinema.spec().map_or(25, |s| s.max_nc_rating);
        if cin.acoustic_nc_achieved > cin_max_nc {
            return Err("Arthouse cinema exceeds ISO 3382 NC limit over deep-bore metro");
        }
        // 4. HACCP Bistro clean/dirty non-crossing flow
        let bistro = lru.get_or_synthesize(self.haccp_bistro, false, false);
        if !bistro.haccp_clean_dirty_separated {
            return Err("Bistro violates HACCP clean-plating vs dirty-plonge flow");
        }
        // 5. NFPA 130 Metro stair width, twin TVS & <= 4% grade limit
        let req_stair = metro_required_up_stair_width_m(1_800, 4.0);
        if self.metro_up_stair_width_m < req_stair
            || !self.metro_has_twin_tvs
            || self.metro_track_grade_pct > 4.0
        {
            return Err("Deep-bore metro violates NFPA 130 stair width, TVS, or grade limit");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::supply_network::{SupplyShockConfig, TradeGatewayKind};

    #[test]
    fn vertical_slice_1_real_city_block_passes_all_domain_codes_and_lru_parity() {
        let block = RealCityBlockSlice::canonical_rue_de_seine();
        let mut lru = InteriorLruCache::new(HardwareStreamingProfile::AndroidSd8EliteSustained);

        assert!(block.verify_all_domain_codes(&mut lru).is_ok());
        // Android LRU cap == 3 -> synthesizing 3 interiors fits cleanly; 4th triggers eviction!
        assert_eq!(lru.active_count(), 3);
        assert_eq!(lru.evictions, 0);

        let metro_l3 = lru.get_or_synthesize(block.deep_bore_metro, true, true);
        assert_eq!(
            metro_l3.room_signature,
            block.deep_bore_metro.matched_interior_signature(),
            "L3 interior signature MUST match L1 parallax cubemap signature 1:1"
        );
        assert_eq!(lru.active_count(), 3);
        assert_eq!(lru.evictions, 1);

        // Smooth 6m L1->L2 dither transition check (no discontinuous binary snap!)
        let mid_fade = evaluate_lod_transition(35.0, false, false);
        assert!((mid_fade.l1_to_l2_dither_alpha - 0.5).abs() < 1e-4);
        assert_eq!(
            mid_fade.active_tier,
            BuildingStreamingTier::L2DiegeticStorefront
        );
    }

    #[test]
    fn konbini_120_sku_storefront_shelves_react_diegetically_to_maritime_port_shock() {
        let mut block_calm = RealCityBlockSlice::canonical_rue_de_seine();
        let mut eng_calm = RegionalSupplyEngine::new_default();
        for _ in 0..40 {
            eng_calm.step_day(None);
        }
        block_calm.sync_konbini_shelves_from_supply(&eng_calm);

        let mut block_shock = RealCityBlockSlice::canonical_rue_de_seine();
        let mut eng_shock = RegionalSupplyEngine::new_default();
        let shock = SupplyShockConfig {
            start_day: 5,
            end_day: 35,
            affected_gateway: TradeGatewayKind::MaritimeContainerPort,
            extra_tariff_bps: 3500,
            throughput_multiplier: 0.10, // Severe 90% port blockade!
        };
        for _ in 0..32 {
            eng_shock.step_day(Some(&shock));
        }
        block_shock.sync_konbini_shelves_from_supply(&eng_shock);

        assert!(
            block_shock.konbini_shelves.imported_fill_ratio_01
                < block_calm.konbini_shelves.imported_fill_ratio_01,
            "Severe port blockade must visibly deplete imported Konbini shelf slots ({:.2} vs {:.2})",
            block_shock.konbini_shelves.imported_fill_ratio_01,
            block_calm.konbini_shelves.imported_fill_ratio_01
        );
        // Domestic bakery/orchard shelves remain healthy despite maritime blockade!
        assert!(block_shock.konbini_shelves.domestic_fill_ratio_01 > 0.70);
    }

    #[test]
    fn gpu_indirect_compiler_packs_65k_instances_into_20_draw_calls_under_4_5mb() {
        let desktop = CompiledIndirectFrame::compile_dense_metro_vista(
            HardwareStreamingProfile::DesktopRtx4090,
            50_000,
            800,
            24,
            1_000,
        );
        assert_eq!(desktop.draw_call_count, 20);
        assert!(desktop.instances.len() >= 65_000);
        assert!(
            desktop.total_ssbo_bytes < 4_500_000,
            "Expected < 4.5 MB SSBO for 65k dense city instances, got {} bytes",
            desktop.total_ssbo_bytes
        );

        let mobile = CompiledIndirectFrame::compile_dense_metro_vista(
            HardwareStreamingProfile::AndroidSd8EliteSustained,
            50_000,
            800,
            24,
            1_000,
        );
        // Mobile profile cleanly caps L1 bays (4,800) & L2 storefronts (8) to avoid thermal throttle!
        assert!(mobile.instances.len() < desktop.instances.len());
    }

    #[test]
    fn parametric_facade_variants_span_3840_bijective_states_and_compile_regional_horizon() {
        assert_eq!(TOTAL_PARAMETRIC_FACADE_VARIANTS, 3_840);
        const {
            assert!(TOTAL_PARAMETRIC_FACADE_VARIANTS >= 3_670);
        }
        let mut seen = std::collections::HashSet::with_capacity(TOTAL_PARAMETRIC_FACADE_VARIANTS);
        for idx in 0..(TOTAL_PARAMETRIC_FACADE_VARIANTS as u32) {
            let v = ParametricFacadeVariant::from_linear_index(idx);
            assert_eq!(u32::from(v.linear_index()), idx);
            let word = v.pack_kit_word(107);
            let (kit_id, unpacked) = ParametricFacadeVariant::unpack_kit_word(word);
            assert_eq!(kit_id, 107);
            assert_eq!(unpacked, v);
            assert!(seen.insert(v));
        }
        assert_eq!(seen.len(), 3_840);

        let regional_sample: Vec<RegionalHorizonBuildingInput> = (0..64)
            .map(|i| RegionalHorizonBuildingInput {
                rel_pos: [i as f32 * 14.0, 0.0, -240.0],
                yaw_rad: (i as f32) * 0.17,
                height_m: 9.0 + (i % 6) as f32 * 3.2,
                width_m: 8.5 + (i % 5) as f32 * 2.4,
                dither_fade_01: 1.0,
                genre_idx: (i % 10) as u8,
                storeys: (2 + (i % 5)) as u8,
                style_hash: 0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(i as u64 + 1),
            })
            .collect();
        let compiled = CompiledIndirectFrame::compile_from_regional_horizon(
            HardwareStreamingProfile::DesktopRtx4090,
            &regional_sample,
            120,
            12,
            240,
        );
        assert!(compiled.draw_call_count <= 20);
        assert!(compiled.instances.len() >= 64);
        assert_eq!(compiled.instances[0].pos_scale[2], -240.0);
    }
}
