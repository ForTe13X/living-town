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
    /// Retail carton, cereal/tea/biscuit box, or artisanal book (`6`-face prism).
    BoxCarton,
    /// Coffee tin, chilled beverage can, or gourmet preserve cylinder (`8`-sided drum).
    CylinderCanTin,
    /// Tall wine/sake/craft soda bottle with shoulder & neck (`8`-sided stepped profile).
    TallBottle,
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
/// **1 single indexed triangle `Mesh`** with per-SKU UV subrects into the `120`-SKU atlas.
#[derive(Default, Debug)]
pub struct SkuAtlasBatch {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
    sku_count: usize,
}

impl SkuAtlasBatch {
    pub fn with_capacity_skus(expected_skus: usize) -> Self {
        Self {
            positions: Vec::with_capacity(expected_skus * 24),
            normals: Vec::with_capacity(expected_skus * 24),
            uvs: Vec::with_capacity(expected_skus * 24),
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

    /// Push one SKU facing into the batch (grounded cleanly on `base_center.y`).
    pub fn push(&mut self, item: SkuPlacement) {
        match item.shape {
            SkuShape::BoxCarton => self.push_box(item),
            SkuShape::CylinderCanTin => self.push_cylinder(item, false),
            SkuShape::TallBottle => self.push_cylinder(item, true),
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
        if !Self::is_slot_stocked(shelf_state, item.atlas_slot) {
            return false;
        }
        self.push(item);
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
        let shape = match (domain_u8, tile_idx % 3) {
            (0 | 2, 1) => SkuShape::TallBottle,
            (0 | 2 | 4, 2) => SkuShape::CylinderCanTin,
            _ => SkuShape::BoxCarton,
        };
        let item_size = match shape {
            SkuShape::TallBottle => Vec3::new(0.095, 0.27, 0.095),
            SkuShape::CylinderCanTin => Vec3::new(0.11, 0.19, 0.11),
            SkuShape::BoxCarton => Vec3::new(0.16, 0.22, 0.12),
        };
        let mut pushed = 0usize;
        for f_i in 0..facings {
            let fx_off = (f_i as f32 - (facings as f32 - 1.0) * 0.5) * 0.22;
            let base_pos = shelf_origin + shelf_rot * Vec3::new(fx_off, 0.0, 0.0);
            let slot_u8 = ((usize::from(tile_idx) + f_i * 7) % 120) as u8;
            let placement = SkuPlacement {
                base_center: base_pos,
                size: item_size,
                yaw,
                atlas_slot: slot_u8,
                shape,
            };
            let ok = match shelf_mask {
                Some(mask) => self.push_if_stocked(placement, mask),
                None => {
                    self.push(placement);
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
        }
        // Image UV v=0 is top, v=1 is bottom
        self.uvs.push([u0, v1]);
        self.uvs.push([u1, v1]);
        self.uvs.push([u1, v0]);
        self.uvs.push([u0, v0]);
        self.indices
            .extend_from_slice(&[idx, idx + 1, idx + 2, idx, idx + 2, idx + 3]);
    }

    fn push_box(&mut self, item: SkuPlacement) {
        let hx = item.size.x * 0.5;
        let hy = item.size.y;
        let hz = item.size.z * 0.5;
        let label_uv = Self::cell_uv(item.atlas_slot);
        let trim_uv = Self::header_uv(item.atlas_slot);

        // +Z Front Label (full crisp SKU cell!)
        self.push_quad(
            item.base_center,
            item.yaw,
            Vec3::new(-hx, 0.0, hz),
            Vec3::new(hx, 0.0, hz),
            Vec3::new(hx, hy, hz),
            Vec3::new(-hx, hy, hz),
            Vec3::Z,
            label_uv,
        );
        // -Z Back Label (full crisp SKU cell — readable from rear aisle of double-sided gondolas!)
        self.push_quad(
            item.base_center,
            item.yaw,
            Vec3::new(hx, 0.0, -hz),
            Vec3::new(-hx, 0.0, -hz),
            Vec3::new(-hx, hy, -hz),
            Vec3::new(hx, hy, -hz),
            Vec3::NEG_Z,
            label_uv,
        );
        // +X Right side
        self.push_quad(
            item.base_center,
            item.yaw,
            Vec3::new(hx, 0.0, hz),
            Vec3::new(hx, 0.0, -hz),
            Vec3::new(hx, hy, -hz),
            Vec3::new(hx, hy, hz),
            Vec3::X,
            trim_uv,
        );
        // -X Left side
        self.push_quad(
            item.base_center,
            item.yaw,
            Vec3::new(-hx, 0.0, -hz),
            Vec3::new(-hx, 0.0, hz),
            Vec3::new(-hx, hy, hz),
            Vec3::new(-hx, hy, -hz),
            Vec3::NEG_X,
            trim_uv,
        );
        // +Y Top lid
        self.push_quad(
            item.base_center,
            item.yaw,
            Vec3::new(-hx, hy, hz),
            Vec3::new(hx, hy, hz),
            Vec3::new(hx, hy, -hz),
            Vec3::new(-hx, hy, -hz),
            Vec3::Y,
            trim_uv,
        );
    }

    fn push_cylinder(&mut self, item: SkuPlacement, bottle_neck: bool) {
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
                    shape: shapes[i % 3],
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
}
