//! Stream the ground-contact prototypes in one mesh per signed chunk.

use super::super::{Batch, Tint};
use super::{ChunkCoord, Lod, Mesh, Point, Quat, TAU, Vec3, ground, visual_sample};
use crate::scene_kit::FixtureTier;
use std::sync::OnceLock;
use worldgen::{
    ecology::{CoverKind, CoverPatch, HabitatCover},
    regional::{
        BROADER_COVER_REGION_GENERATOR_VERSION, DENSE_HABITAT_COVER_REGION_GENERATOR_VERSION,
    },
};

const ART: &[u8] = include_bytes!("../../../../../assets/kits/geometry/habitat-cover-v135.bin");
const DENSE_ART: &[u8] =
    include_bytes!("../../../../../assets/kits/geometry/habitat-cover-v210.bin");
const NEAR_TRIANGLE_BUDGET: usize = 48_000;
const DETAIL_SAMPLE: u64 = 0xf524_bb34_1a0c_f037;
const VARIANTS: usize = 3;
const LEVELS: usize = 2;
const KINDS: usize = 7;
const STRIDE: usize = 12;
const BROAD_SCALE: f32 = 1.44;
const BROAD_OFFSET: f32 = 0.25;
const DENSE_LITTER_OFFSET: f32 = 0.90;

struct Vertex {
    position: Vec3,
    normal: Vec3,
    tint: Tint,
}

struct Catalog([Vec<Vertex>; KINDS * VARIANTS * LEVELS]);

impl Catalog {
    fn decode(mut data: &[u8], broad: bool) -> Option<Self> {
        let (header, payload) = data.split_at_checked(8)?;
        if header != b"HC35\x07\x03\x02\x0c" {
            return None;
        }
        data = payload;
        let mut forms = std::array::from_fn(|_| Vec::new());
        for form in &mut forms {
            let (size, payload) = data.split_at_checked(2)?;
            let vertex_count = usize::from(u16::from_le_bytes([size[0], size[1]])) * 3;
            let (vertices, tail) = payload.split_at_checked(vertex_count * STRIDE)?;
            data = tail;
            form.reserve_exact(vertex_count);
            for v in vertices.chunks_exact(STRIDE) {
                let position = |i| f32::from(i16::from_le_bytes([v[i], v[i + 1]])) * 0.001;
                let normal = |i: usize| f32::from(v[i] as i8) / 127.0;
                let color = |i: usize| {
                    let s = f32::from(v[i]) / 255.0;
                    // Convert baked 8-bit sRGB cover vertex colors to linear light space.
                    s * s
                };
                let mut p = Vec3::new(position(0), position(2), position(4));
                let mut n = Vec3::new(normal(6), normal(7), normal(8));
                if broad {
                    p.x *= BROAD_SCALE;
                    p.z *= BROAD_SCALE;
                    n.x /= BROAD_SCALE;
                    n.z /= BROAD_SCALE;
                }
                form.push(Vertex {
                    position: p,
                    normal: n.normalize_or_zero(),
                    tint: [color(9), color(10), color(11), 1.0],
                });
            }
        }
        data.is_empty().then_some(Self(forms))
    }

    fn form(&self, kind: CoverKind, variant: u8, detailed: bool) -> &[Vertex] {
        let kind = match kind {
            CoverKind::Bunchgrass => 0,
            CoverKind::Straw => 1,
            CoverKind::Fern => 2,
            CoverKind::LeafLitter => 3,
            CoverKind::Moss => 4,
            CoverKind::Sedge => 5,
            CoverKind::Rush => 6,
        };
        let variant = usize::from(variant) % VARIANTS;
        &self.0[(kind * VARIANTS + variant) * LEVELS + usize::from(!detailed)]
    }
}

pub(crate) fn mesh(
    cover: &HabitatCover,
    coord: ChunkCoord,
    lod: Lod,
    tier: FixtureTier,
    generation_version: u32,
    managed: impl Fn(Point) -> bool,
    terrain_height: impl Fn(f32, f32) -> f32,
) -> Option<Mesh> {
    if cover.patches.is_empty() {
        return None;
    }
    let detailed = lod == Lod::Near && tier == FixtureTier::Detailed;
    if generation_version >= DENSE_HABITAT_COVER_REGION_GENERATOR_VERSION {
        return dense_mesh(cover, coord, detailed, managed, terrain_height);
    }
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    static BROAD_CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = CATALOG
        .get_or_init(|| Catalog::decode(ART, false).expect("original habitat cover catalog"));
    let broad_catalog = (generation_version >= BROADER_COVER_REGION_GENERATOR_VERSION).then(|| {
        BROAD_CATALOG
            .get_or_init(|| Catalog::decode(ART, true).expect("broader habitat cover catalog"))
    });
    let origin = ground(coord.origin());
    let mut batch = Batch::default();
    for patch in cover.patches.iter().filter(|patch| !managed(patch.at)) {
        let broad = broad_catalog
            .filter(|_| !matches!(patch.kind, CoverKind::Moss | CoverKind::LeafLitter));
        // Broader plants still stay within the owned tile at every yaw.
        let offset_scale = if broad.is_some() { BROAD_OFFSET } else { 1.0 };
        append_patch(
            &mut batch,
            patch,
            broad
                .unwrap_or(catalog)
                .form(patch.kind, patch.variant, detailed),
            origin,
            offset_scale,
            &terrain_height,
        );
    }
    finish(batch)
}

fn dense_mesh(
    cover: &HabitatCover,
    coord: ChunkCoord,
    detailed: bool,
    managed: impl Fn(Point) -> bool,
    terrain_height: impl Fn(f32, f32) -> f32,
) -> Option<Mesh> {
    static DENSE_CATALOG: OnceLock<Catalog> = OnceLock::new();
    let catalog = DENSE_CATALOG
        .get_or_init(|| Catalog::decode(DENSE_ART, false).expect("layered habitat cover catalog"));
    let patches: Vec<_> = cover.patches.iter().filter(|p| !managed(p.at)).collect();
    let (detail, vertices) = detail_budget(catalog, &patches, detailed);
    let mut batch = Batch::default();
    batch.positions.reserve_exact(vertices);
    batch.normals.reserve_exact(vertices);
    batch.colors.reserve_exact(vertices);
    let origin = ground(coord.origin());
    for (patch, detailed) in patches.into_iter().zip(detail) {
        let offset_scale = if matches!(patch.kind, CoverKind::Moss | CoverKind::LeafLitter) {
            DENSE_LITTER_OFFSET
        } else {
            BROAD_OFFSET
        };
        append_patch(
            &mut batch,
            patch,
            catalog.form(patch.kind, patch.variant, detailed),
            origin,
            offset_scale,
            &terrain_height,
        );
    }
    finish(batch)
}

fn detail_budget(catalog: &Catalog, patches: &[&CoverPatch], detailed: bool) -> (Vec<bool>, usize) {
    let mut vertices = patches
        .iter()
        .map(|p| catalog.form(p.kind, p.variant, false).len())
        .sum();
    let mut choices = vec![false; patches.len()];
    if detailed {
        // Spend extra vertices by signed root address. Every root keeps at
        // least its light form, even as the camera changes its chunk LOD.
        let mut ranks: Vec<_> = patches
            .iter()
            .enumerate()
            .map(|(index, p)| (visual_sample(DETAIL_SAMPLE, p.at), p.at, index))
            .collect();
        ranks.sort_unstable();
        for (_, _, index) in ranks {
            let p = patches[index];
            let extra = catalog.form(p.kind, p.variant, true).len()
                - catalog.form(p.kind, p.variant, false).len();
            if vertices + extra <= 3 * NEAR_TRIANGLE_BUDGET {
                vertices += extra;
                choices[index] = true;
            }
        }
    }
    (choices, vertices)
}

fn append_patch(
    batch: &mut Batch,
    patch: &CoverPatch,
    vertices: &[Vertex],
    origin: Vec3,
    offset_scale: f32,
    terrain_height: &impl Fn(f32, f32) -> f32,
) {
    let [x, z] = patch
        .offset_mm
        .map(|mm| f32::from(mm) * 0.001 * offset_scale);
    let mut base = ground(patch.at) - origin + Vec3::new(x, 0.0, z);
    base.y = terrain_height(base.x, base.z);
    let yaw = f32::from(patch.variant) * TAU / 256.0;
    let rotate = Quat::from_rotation_y(yaw);
    let scale = 0.92 + 0.11 * f32::from(patch.density);
    for vertex in vertices {
        let local_h = (vertex.position.y * scale / 0.52).clamp(0.0, 1.0);
        // Ground-to-tip normal blend: keep mostly skyward so small tufts integrate smoothly
        // into sunlit terrain rather than producing harsh dark speckles.
        let blade_n = rotate * vertex.normal;
        let normal = Vec3::Y.lerp(blade_n, local_h * 0.32).normalize_or(Vec3::Y);
        // Keep natural shaded root-to-tip AO so ground-cover tufts harmonize with meadow
        // carpet and terrain rather than popping as over-bright pastel star cutouts.
        let tip_t = (vertex.position.y * scale / 0.28).clamp(0.0, 1.0);
        let ao = 0.56 + 0.40 * tip_t;
        let warm_r = 0.84 + 0.16 * tip_t;
        let warm_g = 0.88 + 0.14 * tip_t;
        let warm_b = 0.62 + 0.08 * tip_t;
        let mut tint = vertex.tint;
        if patch.kind == CoverKind::LeafLitter {
            tint[0] = (tint[0].max(0.10) * ao * 0.96).min(1.0);
            tint[1] = (tint[1].max(0.08) * ao * 0.88).min(1.0);
            tint[2] = (tint[2].max(0.04) * ao * 0.78).min(1.0);
        } else {
            tint[0] = (tint[0].max(0.07) * ao * warm_r).min(1.0);
            tint[1] = (tint[1].max(0.10) * ao * warm_g).min(1.0);
            tint[2] = (tint[2].max(0.04) * ao * warm_b).min(1.0);
        }
        batch
            .positions
            .push((base + rotate * (vertex.position * scale)).to_array());
        batch.normals.push(normal.to_array());
        batch.colors.push(tint);
    }
}

/// Convert a palette sRGB tint into a luma-normalized linear multiplier around neutral AO so
/// textured `FieldAssets::botanical` cards (`prairie-understory-Diffuse.ktx2`) preserve vibrant
/// species chroma without double-multiplying linear texture albedo into black silhouettes.
pub(super) fn botanical_card_vertex_tint(srgb: [f32; 3], ao: f32) -> [f32; 4] {
    let luma = (0.2126 * srgb[0] + 0.7152 * srgb[1] + 0.0722 * srgb[2]).max(0.18);
    let norm = [srgb[0] / luma, srgb[1] / luma, srgb[2] / luma];
    [
        ((1.0 + (norm[0] - 1.0) * 0.38).clamp(0.76, 1.18)) * ao,
        ((1.0 + (norm[1] - 1.0) * 0.38).clamp(0.76, 1.18)) * ao,
        ((1.0 + (norm[2] - 1.0) * 0.38).clamp(0.72, 1.16)) * ao,
        1.0,
    ]
}

/// Build crossed alpha-masked botanical meadow cards mapped to `prairie-understory-Diffuse.ktx2`
/// (`AlphaMode::Mask(0.45)`) instead of untextured opaque triangular shard meshes.
pub(crate) fn botanical_card_mesh(
    cover: &HabitatCover,
    coord: ChunkCoord,
    lod: Lod,
    season: sandbox_world::Season,
    managed: impl Fn(Point) -> bool,
    terrain_height: impl Fn(f32, f32) -> f32,
) -> Option<Mesh> {
    if cover.patches.is_empty() || lod == Lod::Far {
        return None;
    }
    let pal = super::seasonal_turf_palette(season);
    let origin = ground(coord.origin());
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut uv_b: Vec<[f32; 2]> = Vec::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    for patch in cover.patches.iter().filter(|p| !managed(p.at)) {
        if lod == Lod::Mid && !patch.variant.is_multiple_of(2) {
            continue;
        }
        let offset_scale = if matches!(patch.kind, CoverKind::Moss | CoverKind::LeafLitter) {
            DENSE_LITTER_OFFSET
        } else {
            BROAD_OFFSET
        };
        let [ox, oz] = patch
            .offset_mm
            .map(|mm| f32::from(mm) * 0.001 * offset_scale);
        let mut base = ground(patch.at) - origin + Vec3::new(ox, 0.0, oz);
        base.y = terrain_height(base.x, base.z) - 0.008;

        let (cell, width, height, root_rgb, tip_rgb) = match patch.kind {
            CoverKind::Bunchgrass => (0usize, 0.56, 0.34, pal.cool_root, pal.cool_tip),
            CoverKind::Straw => (0, 0.52, 0.30, pal.warm_root, pal.warm_tip),
            CoverKind::Sedge => (0, 0.60, 0.38, pal.cool_root, pal.warm_tip),
            CoverKind::Rush => (2, 0.58, 0.46, pal.cool_root, pal.cool_tip),
            CoverKind::Fern => (3, 0.64, 0.36, pal.forest_root, pal.forest_tip),
            CoverKind::Moss => (3, 0.44, 0.16, pal.forest_root, pal.cool_root),
            CoverKind::LeafLitter => (3, 0.42, 0.14, [0.36, 0.29, 0.20], [0.46, 0.38, 0.26]),
        };
        let dens = 0.86 + 0.10 * f32::from(patch.density);
        let half_w = width * dens * 0.5;
        let h = height * dens;
        let left = (cell % 2) as f32 * 0.5 + 0.0015;
        let top = (cell / 2) as f32 * 0.5 + 0.0015;
        let yaw = f32::from(patch.variant) * TAU / 256.0;
        let root_c = botanical_card_vertex_tint(root_rgb, 0.64);
        let tip_c = botanical_card_vertex_tint(tip_rgb, 1.04);

        for angle in [yaw, yaw + std::f32::consts::FRAC_PI_2] {
            let side = Vec3::new(angle.cos(), 0.0, angle.sin()) * half_w;
            let start = positions.len() as u32;
            positions.extend([
                (base - side).to_array(),
                (base + side).to_array(),
                (base + side + Vec3::Y * h).to_array(),
                (base - side + Vec3::Y * h).to_array(),
            ]);
            normals.extend([[0.0, 1.0, 0.0]; 4]);
            colors.extend([root_c, root_c, tip_c, tip_c]);
            uvs.extend([
                [left, top + 0.497],
                [left + 0.497, top + 0.497],
                [left + 0.497, top],
                [left, top],
            ]);
            let sway_top = (h / 0.45).clamp(0.25, 1.0);
            uv_b.extend([[0.0, 0.0], [0.0, 0.0], [sway_top, h], [sway_top, h]]);
            indices.extend([start, start + 1, start + 2, start, start + 2, start + 3]);
        }
    }

    if indices.is_empty() {
        return None;
    }
    Some(
        Mesh::new(
            bevy::mesh::PrimitiveTopology::TriangleList,
            bevy::asset::RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, uv_b)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(bevy::mesh::Indices::U32(indices)),
    )
}

fn finish(mut batch: Batch) -> Option<Mesh> {
    batch.indices.extend(0..batch.positions.len() as u32);
    if batch.indices.is_empty() {
        return None;
    }
    let min_y = batch
        .positions
        .iter()
        .fold(f32::INFINITY, |m, p| m.min(p[1]));
    let uv_b: Vec<[f32; 2]> = batch
        .positions
        .iter()
        .map(|p| [((p[1] - min_y) / 0.45).clamp(0.0, 1.0), 0.0])
        .collect();
    Some(
        batch
            .into_mesh()
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv_b.clone())
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, uv_b),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_authored_shapes_fit_the_same_ground_contact_in_both_detail_levels() {
        let catalog = Catalog::decode(ART, false).expect("complete catalog");
        assert!(Catalog::decode(&ART[..ART.len() - 1], false).is_none());
        for forms in catalog.0.chunks_exact(LEVELS) {
            assert!(forms[0].len() > forms[1].len());
            for vertices in forms {
                assert!(!vertices.is_empty());
                assert!(vertices.iter().any(|v| v.position.y == 0.0));
                for vertex in vertices {
                    assert!(vertex.position.y >= 0.0 && vertex.position.y <= 0.52);
                    assert!(vertex.position.x.hypot(vertex.position.z) <= 0.31);
                    assert!((vertex.normal.length_squared() - 1.0).abs() < 0.000_01);
                }
            }
        }
    }

    #[test]
    fn cover_samples_the_visible_offset_root_once() {
        use bevy::mesh::VertexAttributeValues;
        use std::cell::Cell;
        use worldgen::ecology::CoverPatch;

        let coord = ChunkCoord::new(2, -3);
        let origin = coord.origin();
        let patch = CoverPatch {
            at: Point::new(origin.x + 4, origin.y + 6),
            offset_mm: [180, -100],
            kind: CoverKind::Sedge,
            variant: 2,
            density: 2,
        };
        let managed = Point::new(patch.at.x + 1, patch.at.y);
        let cover = HabitatCover {
            patches: vec![
                patch,
                CoverPatch {
                    at: managed,
                    ..patch
                },
            ],
        };
        let sampled = Cell::new(None);
        let mesh = mesh(
            &cover,
            coord,
            Lod::Near,
            FixtureTier::Detailed,
            BROADER_COVER_REGION_GENERATOR_VERSION,
            |p| p == managed,
            |x, z| {
                assert!(sampled.replace(Some([x, z])).is_none());
                2.75
            },
        )
        .unwrap();

        let [x, z] = sampled.get().unwrap();
        assert!((x - 4.045).abs() < 0.000_01 && (z - 5.975).abs() < 0.000_01);
        let Some(VertexAttributeValues::Float32x3(vertices)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("missing cover positions");
        };
        assert!(vertices.iter().all(|p| p[1] >= 2.75));
        assert!(vertices.iter().any(|p| p[1] == 2.75));
    }

    #[test]
    fn dense_forms_keep_root_clearance_for_every_yaw() {
        let dense = Catalog::decode(DENSE_ART, false).unwrap();
        for (index, forms) in dense.0.chunks_exact(LEVELS).enumerate() {
            let family = index / VARIANTS;
            let outer_offset = if matches!(family, 3 | 4) {
                0.180 * DENSE_LITTER_OFFSET
            } else {
                0.180 * BROAD_OFFSET
            };
            let outer_offset = outer_offset * std::f32::consts::SQRT_2;
            assert!(forms[0].len() > forms[1].len());
            for form in forms {
                assert!(form.iter().any(|v| v.position.y == 0.0));
                for v in form {
                    assert!((0.0..=0.52).contains(&v.position.y));
                    assert!(v.position.x.hypot(v.position.z) + outer_offset < 0.5);
                    assert!((v.normal.length_squared() - 1.0).abs() < 0.000_01);
                }
            }
        }
    }

    #[test]
    fn dense_near_budget_keeps_every_root_and_reuses_signed_detail_choices() {
        use std::collections::BTreeSet;
        use worldgen::CHUNK_SIZE;
        let coord = ChunkCoord::new(-43, 8);
        let catalog = Catalog::decode(DENSE_ART, false).unwrap();
        let origin = coord.origin();
        let patches: Vec<_> = (0..CHUNK_SIZE)
            .flat_map(|z| {
                (0..CHUNK_SIZE).map(move |x| CoverPatch {
                    at: Point::new(origin.x + x, origin.y + z),
                    offset_mm: [180, -180],
                    kind: CoverKind::Fern,
                    variant: 0,
                    density: 3,
                })
            })
            .collect();
        let ordered: Vec<_> = patches.iter().collect();
        let reverse: Vec<_> = patches.iter().rev().collect();
        let selected = |roots: &[&CoverPatch], choices: Vec<bool>| -> BTreeSet<Point> {
            roots
                .iter()
                .zip(choices)
                .filter_map(|(p, detail)| detail.then_some(p.at))
                .collect()
        };
        let (levels, near_vertices) = detail_budget(&catalog, &ordered, true);
        let (reversed, reverse_vertices) = detail_budget(&catalog, &reverse, true);
        let (light, light_vertices) = detail_budget(&catalog, &ordered, false);
        let admitted = selected(&ordered, levels);
        assert!(!admitted.is_empty() && admitted.len() < patches.len());
        assert_eq!(selected(&reverse, reversed), admitted);
        assert_eq!(near_vertices, reverse_vertices);
        assert!(near_vertices <= 3 * NEAR_TRIANGLE_BUDGET);
        assert!(light.iter().all(|&detail| !detail));
        assert_eq!(light_vertices, 3 * 55 * patches.len());

        let cover = HabitatCover { patches };
        let roots = std::cell::Cell::new(0);
        let mesh = mesh(
            &cover,
            coord,
            Lod::Near,
            FixtureTier::Detailed,
            DENSE_HABITAT_COVER_REGION_GENERATOR_VERSION,
            |_| false,
            |_, _| {
                roots.set(roots.get() + 1);
                1.0
            },
        )
        .unwrap();
        assert_eq!(roots.get(), cover.patches.len());
        assert_eq!(mesh.count_vertices(), near_vertices);
        assert!(mesh.attribute(Mesh::ATTRIBUTE_UV_0).is_some());
        assert!(mesh.attribute(Mesh::ATTRIBUTE_UV_1).is_some());
    }

    #[test]
    fn wider_crowns_fit_the_owned_tile_at_either_detail_level() {
        let original = Catalog::decode(ART, false).unwrap();
        let broader = Catalog::decode(ART, true).unwrap();
        for (before, after) in original.0.iter().zip(&broader.0) {
            assert_eq!(before.len(), after.len());
            for (a, b) in before.iter().zip(after) {
                assert_eq!(a.position.y, b.position.y);
                assert_eq!(a.tint, b.tint);
                assert!(b.position.x.hypot(b.position.z) + 0.180 * BROAD_OFFSET < 0.5);
                assert!((b.normal.length_squared() - 1.0).abs() < 0.000_01);
            }
        }
    }

    #[test]
    fn botanical_card_mesh_preserves_luminous_neutral_ao_without_double_tinting() {
        let coord = ChunkCoord::new(0, 0);
        let origin = coord.origin();
        let cover = HabitatCover {
            patches: vec![
                CoverPatch {
                    at: origin,
                    offset_mm: [0, 0],
                    kind: CoverKind::Bunchgrass,
                    variant: 1,
                    density: 2,
                },
                CoverPatch {
                    at: Point::new(origin.x + 1, origin.y),
                    offset_mm: [0, 0],
                    kind: CoverKind::Fern,
                    variant: 2,
                    density: 3,
                },
            ],
        };
        let mesh = botanical_card_mesh(
            &cover,
            coord,
            Lod::Near,
            sandbox_world::Season::Summer,
            |_| false,
            |_, _| 0.0,
        )
        .expect("botanical card mesh");
        let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
            mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("expected Float32x4 ATTRIBUTE_COLOR");
        };
        assert!(!colors.is_empty());
        for c in colors {
            let luma = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            assert!(
                luma >= 0.48,
                "botanical card vertex tint {c:?} (luma={luma:.3}) must not double-crush textured foliage into black silhouettes"
            );
        }
    }
}
