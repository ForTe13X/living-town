//! `v30` Tier-2 Million-SKU Virtual Label Atlas Batcher (`Report 42` Phase 2).
//!
//! Packs **1,000+ distinct retail SKU facings** (cartons, boxes, tins, chilled cans, bottles,
//! jars) across grocery gondolas and illuminated `+4°C` beverage coolers into **1 single GPU
//! `Mesh` (1 draw call!)** bound to the `2048×2048` BC7-sRGB `120`-SKU Virtual Label Atlas
//! (`kits/surfaces/sku_label_atlas_120-Diffuse.ktx2`) and its matching per-tier metallic gold-foil
//! ARM map (`kits/surfaces/sku_label_atlas_120-arm.ktx2`).
//!
//! Directly coupled to [`sandbox_world::city_block_slice::KonbiniShelfState`]: when a maritime
//! port blockade depletes imported slots in `RegionalSupplyEngine`, the corresponding SKU facings
//! honestly vanish from the shelf, leaving visible empty retail gaps.

use std::f32::consts::TAU;

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use sandbox_world::city_block_slice::KonbiniLiveShelfState;

/// Asset paths for the GPU-compressed `120`-SKU virtual label atlas (`8 cols × 15 rows`).
pub const SKU_ATLAS_DIFFUSE_PATH: &str = "kits/surfaces/sku_label_atlas_120-Diffuse.ktx2";
pub const SKU_ATLAS_ARM_PATH: &str = "kits/surfaces/sku_label_atlas_120-arm.ktx2";

pub const SKU_ATLAS_COLS: u8 = 8;
pub const SKU_ATLAS_ROWS: u8 = 15;

/// Physical retail container silhouette packed into the single-draw-call GPU mesh.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SkuShape {
    /// Retail carton, cereal/tea/biscuit box, or packaged goods (`6`-face prism).
    BoxCarton,
    /// Coffee tin, chilled beverage can, or gourmet preserve cylinder (`8`-sided drum).
    CylinderCanTin,
    /// Tall wine/sake/craft soda/oil bottle with shoulder & neck (`8`-sided stepped profile).
    TallBottle,
    /// Slim upright book, culinary monograph, record sleeve, or media case with recessed page block.
    FlatBookMedia,
    /// Multi-layer folded garment, coat, towel, or bed-linen textile stack.
    FoldedTextileStack,
    /// Wide-mouth apothecary/preserve jar, flour sack, or tapered dry-pantry pouch.
    JarPouchSack,
    /// Open slatted display crate/tray filled with fresh produce, pastries, or cut flowers.
    ProduceCrateTray,
    /// Rigid backing-card blister/box pack for hardware tools, bulbs, batteries, or cookware.
    ToolHardwarePack,
}

/// Single SKU facing placement queued into [`SkuAtlasBatch`].
#[derive(Clone, Copy, Debug)]
pub struct SkuPlacement {
    /// Shelf contact bottom-center position in scene-local coordinates (`y` = shelf surface!).
    pub base_center: Vec3,
    /// Metric dimensions `(width_x, height_y, depth_z)` in meters.
    pub size: Vec3,
    /// Facing yaw around `+Y` (radians; `0.0` faces `+Z`).
    pub yaw: f32,
    /// Atlas slot index in `0..120` (maps `col = slot % 8`, `row = (slot / 8) % 15`).
    pub atlas_slot: u8,
    pub shape: SkuShape,
}

/// CPU geometry builder that merges hundreds or thousands of distinct SKU containers into
/// **1 single indexed triangle `Mesh`** with per-SKU UV subrects into the `120`-SKU atlas and
/// zero-VRAM vertex-color brand tint modulation (`Mesh::ATTRIBUTE_COLOR`).
#[derive(Default, Debug)]
pub struct SkuAtlasBatch {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
    sku_count: usize,
}

impl SkuAtlasBatch {
    pub fn with_capacity_skus(expected_skus: usize) -> Self {
        Self {
            positions: Vec::with_capacity(expected_skus * 24),
            normals: Vec::with_capacity(expected_skus * 24),
            uvs: Vec::with_capacity(expected_skus * 24),
            colors: Vec::with_capacity(expected_skus * 24),
            indices: Vec::with_capacity(expected_skus * 36),
            sku_count: 0,
        }
    }

    #[cfg(test)]
    pub fn sku_count(&self) -> usize {
        self.sku_count
    }

    #[cfg(test)]
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Compute the texel-safe UV rectangle `(u0, v0, u1, v1)` for `atlas_slot` (`0..120`).
    #[inline]
    pub fn cell_uv(atlas_slot: u8) -> (f32, f32, f32, f32) {
        let slot = atlas_slot % (SKU_ATLAS_COLS * SKU_ATLAS_ROWS);
        let col = (slot % SKU_ATLAS_COLS) as f32;
        let row = (slot / SKU_ATLAS_COLS) as f32;
        let pad_u = 0.0025;
        let pad_v = 0.0022;
        let u0 = col / SKU_ATLAS_COLS as f32 + pad_u;
        let u1 = (col + 1.0) / SKU_ATLAS_COLS as f32 - pad_u;
        let v0 = row / SKU_ATLAS_ROWS as f32 + pad_v;
        let v1 = (row + 1.0) / SKU_ATLAS_ROWS as f32 - pad_v;
        (u0, v0, u1, v1)
    }

    /// Tiny UV sample inside the top colored provenance header band of `atlas_slot`, used for
    /// box tops, bottoms, sides, and bottle caps so every container has a cohesive palette.
    #[inline]
    fn header_uv(atlas_slot: u8) -> (f32, f32, f32, f32) {
        let (u0, v0, u1, v1) = Self::cell_uv(atlas_slot);
        let h = v1 - v0;
        (
            u0 + (u1 - u0) * 0.08,
            v0 + h * 0.03,
            u0 + (u1 - u0) * 0.20,
            v0 + h * 0.11,
        )
    }

    #[inline]
    fn mul_tint(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
        [a[0] * b[0], a[1] * b[1], a[2] * b[2], a[3] * b[3]]
    }

    /// Push one SKU facing into the batch with neutral white tint (`base_center.y` = shelf contact).
    #[allow(dead_code)]
    pub fn push(&mut self, item: SkuPlacement) {
        self.push_tinted(item, [1.0, 1.0, 1.0, 1.0]);
    }

    /// Push one SKU facing modulated by a linear RGBA vertex tint (`0 B` extra texture VRAM).
    pub fn push_tinted(&mut self, item: SkuPlacement, tint: [f32; 4]) {
        match item.shape {
            SkuShape::BoxCarton => self.push_box(item, tint),
            SkuShape::CylinderCanTin => self.push_cylinder(item, false, tint),
            SkuShape::TallBottle => self.push_cylinder(item, true, tint),
            SkuShape::FlatBookMedia => self.push_flat_book_media(item, tint),
            SkuShape::FoldedTextileStack => self.push_folded_textile_stack(item, tint),
            SkuShape::JarPouchSack => self.push_jar_pouch_sack(item, tint),
            SkuShape::ProduceCrateTray => self.push_produce_crate_tray(item, tint),
            SkuShape::ToolHardwarePack => self.push_tool_hardware_pack(item, tint),
        }
        self.sku_count += 1;
    }

    /// Return true if bit `slot` (`0..120`) is stocked in [`KonbiniLiveShelfState`].
    #[inline]
    pub fn is_slot_stocked(shelf_state: &KonbiniLiveShelfState, atlas_slot: u8) -> bool {
        let slot = (atlas_slot % 120) as u32;
        if slot < 64 {
            (shelf_state.virtual_atlas_120_mask_lo & (1u64 << slot)) != 0
        } else {
            (shelf_state.virtual_atlas_120_mask_hi & (1u64 << (slot - 64))) != 0
        }
    }

    /// Push one SKU facing ONLY if `shelf_state`'s 120-bit virtual atlas mask marks `slot` stocked.
    pub fn push_if_stocked(
        &mut self,
        item: SkuPlacement,
        shelf_state: &KonbiniLiveShelfState,
    ) -> bool {
        self.push_if_stocked_tinted(item, [1.0, 1.0, 1.0, 1.0], shelf_state)
    }

    /// Tinted variant of [`Self::push_if_stocked`].
    pub fn push_if_stocked_tinted(
        &mut self,
        item: SkuPlacement,
        tint: [f32; 4],
        shelf_state: &KonbiniLiveShelfState,
    ) -> bool {
        if !Self::is_slot_stocked(shelf_state, item.atlas_slot) {
            return false;
        }
        self.push_tinted(item, tint);
        true
    }

    /// Compute the visible facing count (`0..=3`) for a shelf slot from its live fill ratio (`0..1`).
    /// Empty slots (`<= 0.01`) honestly yield `0` facings so depleted retail shelves show real gaps.
    #[inline]
    pub fn live_facing_count(fill_01: f32) -> usize {
        if !fill_01.is_finite() || fill_01 <= 0.01 {
            return 0;
        }
        ((fill_01.clamp(0.0, 1.0) * 3.0).ceil() as usize).clamp(1, 3)
    }

    /// Decode packed `ItemSkuId` bits (`hs_family`, `varietal`, `pack`) into a realistic metric
    /// retail silhouette, size, family-grouped atlas slot (`0..120`), and subtle linear brand tint.
    pub fn decode_pod_visual(
        packed_sku_bits: u32,
        domain_u8: u8,
        tile_idx: u16,
    ) -> (SkuShape, Vec3, u8, [f32; 4]) {
        if packed_sku_bits == 0 {
            let shape = match (domain_u8, tile_idx % 3) {
                (0 | 2, 1) => SkuShape::TallBottle,
                (0 | 2 | 4, 2) => SkuShape::CylinderCanTin,
                _ => SkuShape::BoxCarton,
            };
            let size = match shape {
                SkuShape::TallBottle => Vec3::new(0.095, 0.27, 0.095),
                SkuShape::CylinderCanTin => Vec3::new(0.11, 0.19, 0.11),
                _ => Vec3::new(0.16, 0.22, 0.12),
            };
            return (shape, size, (tile_idx % 120) as u8, [1.0, 1.0, 1.0, 1.0]);
        }

        let hs_family = (packed_sku_bits & 0x3F) as u8;
        let varietal = ((packed_sku_bits >> 6) & 0x1F) as u8;
        let pack = ((packed_sku_bits >> 19) & 0x0F) as u8;
        let pack_scale = 0.92 + f32::from(pack % 4) * 0.06;

        let (shape, base_size, base_srgb): (SkuShape, Vec3, [f32; 3]) = match hs_family {
            // Butcher meat, poultry, chilled fish & seafood
            0 | 1 | 34 | 35 => {
                if (hs_family == 1 || hs_family == 35) && pack % 3 == 2 {
                    (
                        SkuShape::CylinderCanTin,
                        Vec3::new(0.115, 0.125, 0.115),
                        [0.86, 0.93, 0.98],
                    )
                } else {
                    (
                        SkuShape::ProduceCrateTray,
                        Vec3::new(0.19, 0.11, 0.14),
                        [0.98, 0.87, 0.84],
                    )
                }
            }
            // Dairy, butter, cheese & fresh milk
            2 | 32 => {
                if hs_family == 32 || pack.is_multiple_of(2) {
                    (
                        SkuShape::TallBottle,
                        Vec3::new(0.092, 0.255, 0.092),
                        [0.94, 0.97, 1.00],
                    )
                } else {
                    (
                        SkuShape::BoxCarton,
                        Vec3::new(0.15, 0.16, 0.11),
                        [1.00, 0.97, 0.86],
                    )
                }
            }
            // Orchard fruit, citrus & fresh vegetables
            3 | 4 | 36 => (
                SkuShape::ProduceCrateTray,
                Vec3::new(0.21, 0.135, 0.155),
                match hs_family {
                    3 => [0.99, 0.88, 0.82],
                    4 => [1.00, 0.93, 0.80],
                    _ => [0.85, 0.98, 0.84],
                },
            ),
            // Coffee, tea, chocolate & cocoa
            5 | 7 => {
                if pack.is_multiple_of(2) {
                    (
                        SkuShape::CylinderCanTin,
                        Vec3::new(0.11, 0.185, 0.11),
                        [0.95, 0.89, 0.82],
                    )
                } else {
                    (
                        SkuShape::JarPouchSack,
                        Vec3::new(0.13, 0.21, 0.11),
                        [0.92, 0.88, 0.83],
                    )
                }
            }
            // Grain, flour, dry pasta & pantry staples
            6 | 33 | 37 => {
                if hs_family == 37 && pack.is_multiple_of(2) {
                    (
                        SkuShape::BoxCarton,
                        Vec3::new(0.13, 0.24, 0.085),
                        [0.97, 0.94, 0.85],
                    )
                } else {
                    (
                        SkuShape::JarPouchSack,
                        Vec3::new(0.145, 0.225, 0.125),
                        [0.98, 0.94, 0.86],
                    )
                }
            }
            // Bakery, brioche, snacks & pastries
            8 | 39 => {
                if pack.is_multiple_of(3) {
                    (
                        SkuShape::ProduceCrateTray,
                        Vec3::new(0.20, 0.125, 0.145),
                        [1.00, 0.94, 0.84],
                    )
                } else {
                    (
                        SkuShape::BoxCarton,
                        Vec3::new(0.17, 0.16, 0.13),
                        [0.99, 0.92, 0.87],
                    )
                }
            }
            // Wines, spirits, craft sodas, juices & olive oil
            9 | 10 | 38 | 40 => {
                if hs_family == 38 && pack % 3 == 2 {
                    (
                        SkuShape::CylinderCanTin,
                        Vec3::new(0.082, 0.165, 0.082),
                        [0.94, 0.98, 0.90],
                    )
                } else {
                    let rgb = match hs_family {
                        9 => [0.95, 0.84, 0.86],
                        10 => [0.98, 0.90, 0.80],
                        40 => [0.89, 0.96, 0.83],
                        _ => [0.90, 0.96, 0.99],
                    };
                    (SkuShape::TallBottle, Vec3::new(0.088, 0.275, 0.088), rgb)
                }
            }
            // Printed books, monographs, audio electronics, art & board games
            19 | 54 | 55 => {
                if hs_family == 55 && pack % 3 == 2 {
                    (
                        SkuShape::BoxCarton,
                        Vec3::new(0.18, 0.19, 0.11),
                        [0.94, 0.92, 0.99],
                    )
                } else {
                    let w = if hs_family == 19 { 0.068 } else { 0.105 };
                    (
                        SkuShape::FlatBookMedia,
                        Vec3::new(w, 0.235, 0.165),
                        match hs_family {
                            19 => [0.98, 0.93, 0.86],
                            54 => [0.86, 0.91, 0.98],
                            _ => [0.96, 0.89, 0.95],
                        },
                    )
                }
            }
            // Apparel, winter coats, footwear, rain accessories & linens
            12 | 45..=48 => {
                if hs_family == 46 && pack.is_multiple_of(2) {
                    (
                        SkuShape::BoxCarton,
                        Vec3::new(0.18, 0.13, 0.14),
                        [0.95, 0.92, 0.87],
                    )
                } else {
                    (
                        SkuShape::FoldedTextileStack,
                        Vec3::new(0.195, 0.155, 0.155),
                        match hs_family {
                            45 => [0.86, 0.90, 0.96],
                            47 => [0.96, 0.86, 0.88],
                            48 => [0.97, 0.96, 0.92],
                            _ => [0.92, 0.95, 0.90],
                        },
                    )
                }
            }
            // Bar soap, tissue, OTC pharmacy, bandages & cold medicine
            29..=31 | 41 => {
                if matches!(hs_family, 31 | 41) && pack % 2 == 1 {
                    (
                        SkuShape::JarPouchSack,
                        Vec3::new(0.105, 0.18, 0.105),
                        [0.98, 0.91, 0.92],
                    )
                } else {
                    (
                        SkuShape::BoxCarton,
                        Vec3::new(0.145, 0.195, 0.11),
                        match hs_family {
                            29 => [0.89, 0.97, 0.93],
                            30 => [0.96, 0.98, 1.00],
                            _ => [0.99, 0.91, 0.91],
                        },
                    )
                }
            }
            // Shampoo, laundry detergent & skincare/oral care
            42..=44 => {
                if hs_family == 44 && pack.is_multiple_of(2) {
                    (
                        SkuShape::JarPouchSack,
                        Vec3::new(0.115, 0.155, 0.115),
                        [0.95, 0.92, 0.99],
                    )
                } else {
                    (
                        SkuShape::TallBottle,
                        Vec3::new(0.105, 0.24, 0.095),
                        if hs_family == 43 {
                            [0.86, 0.95, 1.00]
                        } else {
                            [0.89, 0.98, 0.96]
                        },
                    )
                }
            }
            // Paints & adhesives -> tin can; tools, electrical, batteries, cookware & industrial
            52 => (
                SkuShape::CylinderCanTin,
                Vec3::new(0.135, 0.185, 0.135),
                [0.98, 0.93, 0.85],
            ),
            11 | 14..=17 | 20..=28 | 49..=51 | 53 => (
                SkuShape::ToolHardwarePack,
                Vec3::new(0.16, 0.22, 0.105),
                match hs_family {
                    50 | 51 => [0.99, 0.95, 0.84],
                    53 => [0.88, 0.89, 0.92],
                    _ => [0.90, 0.94, 0.96],
                },
            ),
            // Cut flowers & houseplants
            56 => (
                SkuShape::ProduceCrateTray,
                Vec3::new(0.18, 0.22, 0.145),
                [0.99, 0.88, 0.93],
            ),
            // Garden seeds, potting soil & planter supplies
            57 => (
                SkuShape::JarPouchSack,
                Vec3::new(0.15, 0.21, 0.12),
                [0.87, 0.96, 0.85],
            ),
            // Bone china tableware & furniture hardware boxes (13, 18, fallback)
            _ => (
                SkuShape::BoxCarton,
                Vec3::new(0.16, 0.20, 0.12),
                [0.96, 0.94, 0.90],
            ),
        };

        // Subtle per-varietal brand shift (`+-7%` channel drift) keeping label legibility crisp.
        let v_r = ((varietal % 5) as f32 - 2.0) * 0.032;
        let v_g = (((varietal / 5) % 5) as f32 - 2.0) * 0.028;
        let v_b = (((varietal.wrapping_mul(3)) % 5) as f32 - 2.0) * 0.032;
        let srgb = Color::srgb(
            (base_srgb[0] + v_r).clamp(0.76, 1.00),
            (base_srgb[1] + v_g).clamp(0.76, 1.00),
            (base_srgb[2] + v_b).clamp(0.76, 1.00),
        )
        .to_linear();
        let tint = [srgb.red, srgb.green, srgb.blue, 1.0];

        // Family-grouped atlas slot in `0..120` so neighboring shelf facings read cohesively.
        let family_slot = ((usize::from(hs_family) * 2 + usize::from(varietal % 4)) % 120) as u8;
        let size = Vec3::new(
            (base_size.x * pack_scale).clamp(0.055, 0.22),
            (base_size.y * pack_scale).clamp(0.095, 0.29),
            (base_size.z * pack_scale).clamp(0.070, 0.175),
        );
        (shape, size, family_slot, tint)
    }

    /// Unified 3D SKU shelf emitter shared across `DefaultTownSkuAtlas` custody pods and
    /// `KonbiniLiveShelfState` supply-shock masks. Returns the number of stocked facings pushed.
    pub fn push_live_shelf_pod(
        &mut self,
        pod: &worldgen::SkuShelfInstancePod,
        shelf_origin: Vec3,
        shelf_rot: Quat,
        yaw: f32,
        live_fill_scale_01: f32,
        shelf_mask: Option<&KonbiniLiveShelfState>,
    ) -> usize {
        let raw_fill = if pod.yaw_elev_fill_cold[2].is_finite() {
            pod.yaw_elev_fill_cold[2].clamp(0.0, 1.0)
        } else {
            0.0
        };
        let scale = if live_fill_scale_01.is_finite() {
            live_fill_scale_01.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let facings = Self::live_facing_count(raw_fill * scale);
        if facings == 0 {
            return 0;
        }
        let tile_idx = (pod.packed_meta[1] & 0xFFFF) as u16;
        let domain_u8 = ((pod.packed_meta[1] >> 16) & 0xFF) as u8;
        let (shape, item_size, base_slot, tint) =
            Self::decode_pod_visual(pod.packed_meta[0], domain_u8, tile_idx);
        let pitch = (item_size.x + 0.04).clamp(0.14, 0.23);
        let mut pushed = 0usize;
        for f_i in 0..facings {
            let fx_off = (f_i as f32 - (facings as f32 - 1.0) * 0.5) * pitch;
            let base_pos = shelf_origin + shelf_rot * Vec3::new(fx_off, 0.0, 0.0);
            let slot_u8 = ((usize::from(base_slot) + f_i * 7) % 120) as u8;
            let placement = SkuPlacement {
                base_center: base_pos,
                size: item_size,
                yaw,
                atlas_slot: slot_u8,
                shape,
            };
            let ok = match shelf_mask {
                Some(mask) => self.push_if_stocked_tinted(placement, tint, mask),
                None => {
                    self.push_tinted(placement, tint);
                    true
                }
            };
            if ok {
                pushed += 1;
            }
        }
        pushed
    }

    #[inline]
    fn xform(base: Vec3, yaw: f32, local: Vec3) -> [f32; 3] {
        let (s, c) = yaw.sin_cos();
        let rx = local.x * c + local.z * s;
        let rz = -local.x * s + local.z * c;
        [base.x + rx, base.y + local.y, base.z + rz]
    }

    #[inline]
    fn xform_n(yaw: f32, n: Vec3) -> [f32; 3] {
        let (s, c) = yaw.sin_cos();
        let rx = n.x * c + n.z * s;
        let rz = -n.x * s + n.z * c;
        [rx, n.y, rz]
    }

    #[allow(clippy::too_many_arguments)]
    fn push_quad(
        &mut self,
        base: Vec3,
        yaw: f32,
        p0: Vec3,
        p1: Vec3,
        p2: Vec3,
        p3: Vec3,
        n: Vec3,
        uv: (f32, f32, f32, f32),
        color: [f32; 4],
    ) {
        let idx = self.positions.len() as u32;
        let (u0, v0, u1, v1) = uv;
        let wn = Self::xform_n(yaw, n);
        // p0 = bottom-left, p1 = bottom-right, p2 = top-right, p3 = top-left
        self.positions.push(Self::xform(base, yaw, p0));
        self.positions.push(Self::xform(base, yaw, p1));
        self.positions.push(Self::xform(base, yaw, p2));
        self.positions.push(Self::xform(base, yaw, p3));
        for _ in 0..4 {
            self.normals.push(wn);
            self.colors.push(color);
        }
        // Image UV v=0 is top, v=1 is bottom
        self.uvs.push([u0, v1]);
        self.uvs.push([u1, v1]);
        self.uvs.push([u1, v0]);
        self.uvs.push([u0, v0]);
        self.indices
            .extend_from_slice(&[idx, idx + 1, idx + 2, idx, idx + 2, idx + 3]);
    }

    #[allow(clippy::too_many_arguments)]
    fn push_local_box(
        &mut self,
        base: Vec3,
        yaw: f32,
        offset: Vec3,
        size: Vec3,
        label_uv: (f32, f32, f32, f32),
        trim_uv: (f32, f32, f32, f32),
        front_color: [f32; 4],
        trim_color: [f32; 4],
    ) {
        let hx = size.x * 0.5;
        let y0 = offset.y;
        let y1 = offset.y + size.y;
        let hz = size.z * 0.5;
        let cx = offset.x;
        let cz = offset.z;

        // +Z Front
        self.push_quad(
            base,
            yaw,
            Vec3::new(cx - hx, y0, cz + hz),
            Vec3::new(cx + hx, y0, cz + hz),
            Vec3::new(cx + hx, y1, cz + hz),
            Vec3::new(cx - hx, y1, cz + hz),
            Vec3::Z,
            label_uv,
            front_color,
        );
        // -Z Back
        self.push_quad(
            base,
            yaw,
            Vec3::new(cx + hx, y0, cz - hz),
            Vec3::new(cx - hx, y0, cz - hz),
            Vec3::new(cx - hx, y1, cz - hz),
            Vec3::new(cx + hx, y1, cz - hz),
            Vec3::NEG_Z,
            label_uv,
            front_color,
        );
        // +X Right
        self.push_quad(
            base,
            yaw,
            Vec3::new(cx + hx, y0, cz + hz),
            Vec3::new(cx + hx, y0, cz - hz),
            Vec3::new(cx + hx, y1, cz - hz),
            Vec3::new(cx + hx, y1, cz + hz),
            Vec3::X,
            trim_uv,
            trim_color,
        );
        // -X Left
        self.push_quad(
            base,
            yaw,
            Vec3::new(cx - hx, y0, cz - hz),
            Vec3::new(cx - hx, y0, cz + hz),
            Vec3::new(cx - hx, y1, cz + hz),
            Vec3::new(cx - hx, y1, cz - hz),
            Vec3::NEG_X,
            trim_uv,
            trim_color,
        );
        // +Y Top
        self.push_quad(
            base,
            yaw,
            Vec3::new(cx - hx, y1, cz + hz),
            Vec3::new(cx + hx, y1, cz + hz),
            Vec3::new(cx + hx, y1, cz - hz),
            Vec3::new(cx - hx, y1, cz - hz),
            Vec3::Y,
            trim_uv,
            trim_color,
        );
    }

    fn push_box(&mut self, item: SkuPlacement, tint: [f32; 4]) {
        let label_uv = Self::cell_uv(item.atlas_slot);
        let trim_uv = Self::header_uv(item.atlas_slot);
        self.push_local_box(
            item.base_center,
            item.yaw,
            Vec3::ZERO,
            item.size,
            label_uv,
            trim_uv,
            tint,
            tint,
        );
    }

    fn push_flat_book_media(&mut self, item: SkuPlacement, tint: [f32; 4]) {
        let label_uv = Self::cell_uv(item.atlas_slot);
        let trim_uv = Self::header_uv(item.atlas_slot);
        let page_tint = Self::mul_tint(tint, [0.96, 0.93, 0.85, 1.0]);
        let cover_thick = (item.size.x * 0.16).clamp(0.008, 0.018);
        // Inner recessed cream page block
        self.push_local_box(
            item.base_center,
            item.yaw,
            Vec3::new(0.0, 0.006, 0.0),
            Vec3::new(
                (item.size.x - cover_thick * 1.4).max(0.02),
                (item.size.y - 0.012).max(0.06),
                (item.size.z - 0.014).max(0.05),
            ),
            trim_uv,
            trim_uv,
            page_tint,
            page_tint,
        );
        // Outer hardbound spine + boards facing +Z/-Z
        self.push_local_box(
            item.base_center,
            item.yaw,
            Vec3::new(-item.size.x * 0.5 + cover_thick * 0.5, 0.0, 0.0),
            Vec3::new(cover_thick, item.size.y, item.size.z),
            label_uv,
            trim_uv,
            tint,
            tint,
        );
        self.push_local_box(
            item.base_center,
            item.yaw,
            Vec3::new(item.size.x * 0.5 - cover_thick * 0.5, 0.0, 0.0),
            Vec3::new(cover_thick, item.size.y, item.size.z),
            label_uv,
            trim_uv,
            tint,
            tint,
        );
        // Spine wrap bridge across +Z edge so aisle view shows crisp printed book spine
        self.push_local_box(
            item.base_center,
            item.yaw,
            Vec3::new(0.0, 0.0, item.size.z * 0.5 - cover_thick * 0.5),
            Vec3::new(item.size.x, item.size.y, cover_thick),
            label_uv,
            trim_uv,
            tint,
            tint,
        );
    }

    fn push_folded_textile_stack(&mut self, item: SkuPlacement, tint: [f32; 4]) {
        let label_uv = Self::cell_uv(item.atlas_slot);
        let trim_uv = Self::header_uv(item.atlas_slot);
        let shades = [0.90_f32, 0.96, 1.03];
        let layer_h = item.size.y / shades.len() as f32;
        for (i, shade) in shades.into_iter().enumerate() {
            let fi = i as f32;
            let layer_tint = Self::mul_tint(tint, [shade, shade, shade, 1.0]);
            let inset = fi * 0.008;
            let shift_x = if i == 1 { 0.007 } else { -0.004 * fi };
            let shift_z = if i == 1 { -0.006 } else { 0.004 * fi };
            self.push_local_box(
                item.base_center,
                item.yaw,
                Vec3::new(shift_x, fi * layer_h, shift_z),
                Vec3::new(
                    (item.size.x - inset).max(0.06),
                    layer_h * 0.94,
                    (item.size.z - inset).max(0.06),
                ),
                label_uv,
                trim_uv,
                layer_tint,
                layer_tint,
            );
        }
    }

    fn push_jar_pouch_sack(&mut self, item: SkuPlacement, tint: [f32; 4]) {
        let r = (item.size.x.min(item.size.z)) * 0.5;
        let h = item.size.y;
        let segs = 8usize;
        let (u0, v0, u1, v1) = Self::cell_uv(item.atlas_slot);
        let trim_uv = Self::header_uv(item.atlas_slot);
        let lid_tint = Self::mul_tint(tint, [0.88, 0.86, 0.82, 1.0]);
        let profile = [
            (0.0, r * 0.84),
            (h * 0.22, r * 1.00),
            (h * 0.68, r * 0.96),
            (h * 0.84, r * 0.72),
            (h, r * 0.78),
        ];
        for (ring_i, pair) in profile.windows(2).enumerate() {
            let (y0, r0) = pair[0];
            let (y1, r1) = pair[1];
            let is_body = ring_i == 1;
            let ring_tint = if ring_i >= 3 { lid_tint } else { tint };
            for s in 0..segs {
                let a0 = (s as f32 / segs as f32) * TAU;
                let a1 = ((s + 1) as f32 / segs as f32) * TAU;
                let (s0, c0) = a0.sin_cos();
                let (s1, c1) = a1.sin_cos();
                let nm = Vec3::new((s0 + s1) * 0.5, (r0 - r1) * 0.5, (c0 + c1) * 0.5)
                    .normalize_or_zero();
                let uv = if is_body {
                    let su0 = u0 + (u1 - u0) * ((s % 4) as f32 / 4.0);
                    let su1 = u0 + (u1 - u0) * (((s % 4) + 1) as f32 / 4.0);
                    (su0, v0, su1, v1)
                } else {
                    trim_uv
                };
                self.push_quad(
                    item.base_center,
                    item.yaw,
                    Vec3::new(r0 * s0, y0, r0 * c0),
                    Vec3::new(r0 * s1, y0, r0 * c1),
                    Vec3::new(r1 * s1, y1, r1 * c1),
                    Vec3::new(r1 * s0, y1, r1 * c0),
                    nm,
                    uv,
                    ring_tint,
                );
            }
        }
        // Top jar lid / pinched sack cap
        let top_r = profile[4].1;
        let idx = self.positions.len() as u32;
        let (tu0, tv0, tu1, tv1) = trim_uv;
        let tc = [(tu0 + tu1) * 0.5, (tv0 + tv1) * 0.5];
        self.positions.push(Self::xform(
            item.base_center,
            item.yaw,
            Vec3::new(0.0, h, 0.0),
        ));
        self.normals.push([0.0, 1.0, 0.0]);
        self.uvs.push(tc);
        self.colors.push(lid_tint);
        for s in 0..segs {
            let a = (s as f32 / segs as f32) * TAU;
            let (sa, ca) = a.sin_cos();
            self.positions.push(Self::xform(
                item.base_center,
                item.yaw,
                Vec3::new(top_r * sa, h, top_r * ca),
            ));
            self.normals.push([0.0, 1.0, 0.0]);
            self.uvs.push(tc);
            self.colors.push(lid_tint);
        }
        for s in 0..segs as u32 {
            let next = 1 + ((s + 1) % segs as u32);
            self.indices
                .extend_from_slice(&[idx, idx + 1 + s, idx + next]);
        }
    }

    fn push_produce_crate_tray(&mut self, item: SkuPlacement, tint: [f32; 4]) {
        let label_uv = Self::cell_uv(item.atlas_slot);
        let trim_uv = Self::header_uv(item.atlas_slot);
        let tray_h = item.size.y * 0.46;
        let crate_tint = [0.84, 0.74, 0.58, 1.0];
        // Low display tray rim box
        self.push_local_box(
            item.base_center,
            item.yaw,
            Vec3::ZERO,
            Vec3::new(item.size.x, tray_h, item.size.z),
            label_uv,
            trim_uv,
            crate_tint,
            crate_tint,
        );
        // Three heaped fresh produce / bakery / floral mounds rising above tray lip
        let mound_h = item.size.y * 0.56;
        let mound_w = item.size.x * 0.30;
        let mound_d = item.size.z * 0.68;
        for (mi, fx) in [-0.28_f32, 0.0, 0.28].into_iter().enumerate() {
            let extra_h = if mi == 1 { 1.08 } else { 0.92 };
            let shade = [0.95_f32, 1.04, 0.92][mi];
            let mtint = Self::mul_tint(tint, [shade, shade, shade, 1.0]);
            self.push_local_box(
                item.base_center,
                item.yaw,
                Vec3::new(
                    item.size.x * fx,
                    tray_h * 0.72,
                    if mi == 1 { 0.008 } else { -0.006 },
                ),
                Vec3::new(mound_w, mound_h * extra_h, mound_d),
                trim_uv,
                trim_uv,
                mtint,
                mtint,
            );
        }
    }

    fn push_tool_hardware_pack(&mut self, item: SkuPlacement, tint: [f32; 4]) {
        let label_uv = Self::cell_uv(item.atlas_slot);
        let trim_uv = Self::header_uv(item.atlas_slot);
        let card_d = (item.size.z * 0.26).clamp(0.016, 0.032);
        let blister_d = (item.size.z - card_d).max(0.04);
        let metal_tint = Self::mul_tint(tint, [0.84, 0.88, 0.93, 1.0]);
        // Rigid printed backing card with header hang-tab
        self.push_local_box(
            item.base_center,
            item.yaw,
            Vec3::new(0.0, 0.0, -item.size.z * 0.5 + card_d * 0.5),
            Vec3::new(item.size.x, item.size.y, card_d),
            label_uv,
            trim_uv,
            tint,
            tint,
        );
        // Protruding molded front housing / blister case
        self.push_local_box(
            item.base_center,
            item.yaw,
            Vec3::new(0.0, 0.0, item.size.z * 0.5 - blister_d * 0.5),
            Vec3::new(item.size.x * 0.80, item.size.y * 0.66, blister_d),
            label_uv,
            trim_uv,
            metal_tint,
            metal_tint,
        );
        // Raised central tool/bulb boss silhouette
        self.push_local_box(
            item.base_center,
            item.yaw,
            Vec3::new(0.0, item.size.y * 0.66, item.size.z * 0.14),
            Vec3::new(item.size.x * 0.34, item.size.y * 0.22, blister_d * 0.65),
            trim_uv,
            trim_uv,
            metal_tint,
            metal_tint,
        );
    }

    fn push_cylinder(&mut self, item: SkuPlacement, bottle_neck: bool, tint: [f32; 4]) {
        let r = (item.size.x.min(item.size.z)) * 0.5;
        let h = item.size.y;
        let body_h = if bottle_neck { h * 0.66 } else { h };
        let segs = 8usize;
        let (u0, v0, u1, v1) = Self::cell_uv(item.atlas_slot);
        let trim_uv = Self::header_uv(item.atlas_slot);

        // Main cylindrical label body
        for s in 0..segs {
            let a0 = (s as f32 / segs as f32) * TAU;
            let a1 = ((s + 1) as f32 / segs as f32) * TAU;
            let (s0, c0) = a0.sin_cos();
            let (s1, c1) = a1.sin_cos();
            let p0 = Vec3::new(r * s0, 0.0, r * c0);
            let p1 = Vec3::new(r * s1, 0.0, r * c1);
            let p2 = Vec3::new(r * s1, body_h, r * c1);
            let p3 = Vec3::new(r * s0, body_h, r * c0);
            let nm = Vec3::new((s0 + s1) * 0.5, 0.0, (c0 + c1) * 0.5).normalize_or_zero();
            // Wrap front half across full SKU label so label is legible straight-on
            let su0 = u0 + (u1 - u0) * ((s % 4) as f32 / 4.0);
            let su1 = u0 + (u1 - u0) * (((s % 4) + 1) as f32 / 4.0);
            self.push_quad(
                item.base_center,
                item.yaw,
                p0,
                p1,
                p2,
                p3,
                nm,
                (su0, v0, su1, v1),
                tint,
            );
        }

        if bottle_neck {
            let neck_r = r * 0.36;
            let shoulder_h = h * 0.80;
            for s in 0..segs {
                let a0 = (s as f32 / segs as f32) * TAU;
                let a1 = ((s + 1) as f32 / segs as f32) * TAU;
                let (s0, c0) = a0.sin_cos();
                let (s1, c1) = a1.sin_cos();
                let nm = Vec3::new((s0 + s1) * 0.5, 0.35, (c0 + c1) * 0.5).normalize_or_zero();
                // Shoulder taper
                self.push_quad(
                    item.base_center,
                    item.yaw,
                    Vec3::new(r * s0, body_h, r * c0),
                    Vec3::new(r * s1, body_h, r * c1),
                    Vec3::new(neck_r * s1, shoulder_h, neck_r * c1),
                    Vec3::new(neck_r * s0, shoulder_h, neck_r * c0),
                    nm,
                    trim_uv,
                    tint,
                );
                // Neck + foil capsule
                let nm_neck = Vec3::new((s0 + s1) * 0.5, 0.0, (c0 + c1) * 0.5).normalize_or_zero();
                self.push_quad(
                    item.base_center,
                    item.yaw,
                    Vec3::new(neck_r * s0, shoulder_h, neck_r * c0),
                    Vec3::new(neck_r * s1, shoulder_h, neck_r * c1),
                    Vec3::new(neck_r * s1, h, neck_r * c1),
                    Vec3::new(neck_r * s0, h, neck_r * c0),
                    nm_neck,
                    trim_uv,
                    tint,
                );
            }
            // Top cork/cap disc
            let idx = self.positions.len() as u32;
            let (tu0, tv0, tu1, tv1) = trim_uv;
            let tc = [(tu0 + tu1) * 0.5, (tv0 + tv1) * 0.5];
            self.positions.push(Self::xform(
                item.base_center,
                item.yaw,
                Vec3::new(0.0, h, 0.0),
            ));
            self.normals.push([0.0, 1.0, 0.0]);
            self.uvs.push(tc);
            self.colors.push(tint);
            for s in 0..segs {
                let a = (s as f32 / segs as f32) * TAU;
                let (sa, ca) = a.sin_cos();
                self.positions.push(Self::xform(
                    item.base_center,
                    item.yaw,
                    Vec3::new(neck_r * sa, h, neck_r * ca),
                ));
                self.normals.push([0.0, 1.0, 0.0]);
                self.uvs.push(tc);
                self.colors.push(tint);
            }
            for s in 0..segs as u32 {
                let next = 1 + ((s + 1) % segs as u32);
                self.indices
                    .extend_from_slice(&[idx, idx + 1 + s, idx + next]);
            }
        } else {
            // Flat tin/can lid
            let idx = self.positions.len() as u32;
            let (tu0, tv0, tu1, tv1) = trim_uv;
            let tc = [(tu0 + tu1) * 0.5, (tv0 + tv1) * 0.5];
            self.positions.push(Self::xform(
                item.base_center,
                item.yaw,
                Vec3::new(0.0, body_h, 0.0),
            ));
            self.normals.push([0.0, 1.0, 0.0]);
            self.uvs.push(tc);
            self.colors.push(tint);
            for s in 0..segs {
                let a = (s as f32 / segs as f32) * TAU;
                let (sa, ca) = a.sin_cos();
                self.positions.push(Self::xform(
                    item.base_center,
                    item.yaw,
                    Vec3::new(r * sa, body_h, r * ca),
                ));
                self.normals.push([0.0, 1.0, 0.0]);
                self.uvs.push(tc);
                self.colors.push(tint);
            }
            for s in 0..segs as u32 {
                let next = 1 + ((s + 1) % segs as u32);
                self.indices
                    .extend_from_slice(&[idx, idx + 1 + s, idx + next]);
            }
        }
    }

    /// Finalize into a single GPU-ready `Mesh` (`1` draw call regardless of SKU count!).
    pub fn build_mesh(self) -> Option<Mesh> {
        if self.positions.is_empty() {
            return None;
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        mesh.insert_indices(Indices::U32(self.indices));
        Some(mesh)
    }
}

/// Create the single shared PBR material bound to the `2048×2048` BC7 `120`-SKU Virtual Label
/// Atlas + `1024×1024` per-tier metallic gold-foil ARM map.
pub fn build_sku_atlas_material(
    asset_server: &AssetServer,
    materials: &mut Assets<StandardMaterial>,
) -> Handle<StandardMaterial> {
    let diffuse: Handle<Image> = asset_server.load(SKU_ATLAS_DIFFUSE_PATH);
    let arm: Handle<Image> = asset_server.load(SKU_ATLAS_ARM_PATH);
    materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(diffuse),
        metallic: 1.0,
        perceptual_roughness: 1.0,
        metallic_roughness_texture: Some(arm.clone()),
        occlusion_texture: Some(arm),
        ..default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandbox_world::city_block_slice::RealCityBlockSlice;
    use sandbox_world::supply_network::RegionalSupplyEngine;

    #[test]
    fn sku_atlas_batches_1200_facings_into_single_draw_call_and_respects_supply_depletion() {
        let mut block = RealCityBlockSlice::canonical_rue_de_seine();
        let mut supply = RegionalSupplyEngine::new_default();
        supply.step_day(None);
        block.sync_konbini_shelves_from_supply(&supply);
        let shelf_full = block.konbini_shelves.clone();
        assert!(shelf_full.stocked_slots >= 100);

        let mut batch = SkuAtlasBatch::with_capacity_skus(1_200);
        let shapes = [
            SkuShape::BoxCarton,
            SkuShape::CylinderCanTin,
            SkuShape::TallBottle,
            SkuShape::FlatBookMedia,
            SkuShape::FoldedTextileStack,
            SkuShape::JarPouchSack,
            SkuShape::ProduceCrateTray,
            SkuShape::ToolHardwarePack,
        ];
        for i in 0..1_200usize {
            let slot = (i % 120) as u8;
            let row = (i / 30) as f32;
            let col = (i % 30) as f32;
            batch.push_if_stocked(
                SkuPlacement {
                    base_center: Vec3::new(col * 0.14, 0.5 + (row % 5.0) * 0.35, (row / 5.0) * 1.2),
                    size: Vec3::new(0.10, 0.22, 0.08),
                    yaw: 0.0,
                    atlas_slot: slot,
                    shape: shapes[i % shapes.len()],
                },
                &shelf_full,
            );
        }

        assert!(
            batch.sku_count() >= 1_000,
            "expected >=1,000 stocked facings, got {}",
            batch.sku_count()
        );
        let tris = batch.triangle_count();
        let mesh = batch.build_mesh().expect("single merged SKU mesh");
        assert!(tris > 10_000);
        assert!(mesh.attribute(Mesh::ATTRIBUTE_UV_0).is_some());
        assert!(mesh.attribute(Mesh::ATTRIBUTE_COLOR).is_some());
        assert_eq!(
            mesh.attribute(Mesh::ATTRIBUTE_POSITION).map(|a| a.len()),
            mesh.attribute(Mesh::ATTRIBUTE_COLOR).map(|a| a.len())
        );

        // Now verify empty/depleted bitmask slots are skipped cleanly
        let mut shelf_depleted = shelf_full;
        shelf_depleted.virtual_atlas_120_mask_lo = 0;
        let mut half_batch = SkuAtlasBatch::with_capacity_skus(120);
        for s in 0..120u8 {
            half_batch.push_if_stocked(
                SkuPlacement {
                    base_center: Vec3::new(s as f32 * 0.12, 0.8, 0.0),
                    size: Vec3::new(0.09, 0.20, 0.08),
                    yaw: 0.0,
                    atlas_slot: s,
                    shape: SkuShape::BoxCarton,
                },
                &shelf_depleted,
            );
        }
        assert!(half_batch.sku_count() <= 56);
    }

    #[test]
    fn push_live_shelf_pod_reflects_live_fill_and_empty_depletion_honestly() {
        let make_pod = |fill_01: f32, tile_idx: u16| worldgen::SkuShelfInstancePod {
            pos_scale: [0.0, 0.0, 0.0, 1.0],
            yaw_elev_fill_cold: [0.0, 1.0, fill_01, 0.0],
            atlas_uv_rect: [0.0, 0.0, 0.125, 0.066],
            packed_meta: [1, u32::from(tile_idx), 42, 0],
        };
        let mut batch = SkuAtlasBatch::with_capacity_skus(12);
        assert_eq!(
            batch.push_live_shelf_pod(
                &make_pod(1.0, 3),
                Vec3::ZERO,
                Quat::IDENTITY,
                0.0,
                1.0,
                None
            ),
            3
        );
        assert_eq!(
            batch.push_live_shelf_pod(
                &make_pod(0.5, 4),
                Vec3::ZERO,
                Quat::IDENTITY,
                0.0,
                1.0,
                None
            ),
            2
        );
        assert_eq!(
            batch.push_live_shelf_pod(
                &make_pod(0.2, 5),
                Vec3::ZERO,
                Quat::IDENTITY,
                0.0,
                1.0,
                None
            ),
            1
        );
        assert_eq!(
            batch.push_live_shelf_pod(
                &make_pod(0.0, 6),
                Vec3::ZERO,
                Quat::IDENTITY,
                0.0,
                1.0,
                None
            ),
            0
        );
        assert_eq!(
            batch.push_live_shelf_pod(
                &make_pod(1.0, 7),
                Vec3::ZERO,
                Quat::IDENTITY,
                0.0,
                0.0,
                None
            ),
            0
        );
        assert_eq!(batch.sku_count(), 6);
    }

    #[test]
    fn decode_pod_visual_covers_all_eight_shapes_and_58_hs_families_with_vertex_tints() {
        let mut seen_shapes = Vec::new();
        let mut batch = SkuAtlasBatch::with_capacity_skus(64);
        for hs in 0..58u8 {
            for pack in 0..3u8 {
                let sku = worldgen::sku_catalog::ItemSkuId::pack(hs, (hs % 13) + 1, 0, 1, pack, 0);
                let (shape, size, slot, tint) =
                    SkuAtlasBatch::decode_pod_visual(sku.0 as u32, hs % 6, u16::from(hs));
                if !seen_shapes.contains(&shape) {
                    seen_shapes.push(shape);
                }
                assert!(size.x > 0.04 && size.y > 0.08 && size.z > 0.05);
                assert!(slot < 120);
                assert!(tint.iter().all(|c| c.is_finite() && *c > 0.0));
                if pack == 0 {
                    let pod = worldgen::SkuShelfInstancePod {
                        pos_scale: [0.0, 0.0, 0.0, 1.0],
                        yaw_elev_fill_cold: [0.0, 1.0, 0.65, 0.0],
                        atlas_uv_rect: [0.0, 0.0, 0.125, 0.066],
                        packed_meta: [sku.0 as u32, u32::from(hs), 100 + u32::from(hs), 0],
                    };
                    batch.push_live_shelf_pod(
                        &pod,
                        Vec3::new(f32::from(hs) * 0.35, 0.8, 0.0),
                        Quat::IDENTITY,
                        0.0,
                        1.0,
                        None,
                    );
                }
            }
        }
        assert_eq!(seen_shapes.len(), 8, "all 8 SkuShapes must be exercised");
        let mesh = batch
            .build_mesh()
            .expect("single merged mesh for 58 HS families");
        let pos_len = mesh.attribute(Mesh::ATTRIBUTE_POSITION).map(|a| a.len());
        let nrm_len = mesh.attribute(Mesh::ATTRIBUTE_NORMAL).map(|a| a.len());
        let uv_len = mesh.attribute(Mesh::ATTRIBUTE_UV_0).map(|a| a.len());
        let col_len = mesh.attribute(Mesh::ATTRIBUTE_COLOR).map(|a| a.len());
        assert_eq!(pos_len, nrm_len);
        assert_eq!(pos_len, uv_len);
        assert_eq!(pos_len, col_len);
    }
}
