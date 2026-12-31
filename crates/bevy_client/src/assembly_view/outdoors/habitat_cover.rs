//! Ground cover follows the soil. Upright plants share the prairie atlas.
use super::{ChunkCoord, Lod, Point, TAU, Vec3, batched_cards::CardBatch, ground};
use worldgen::ecology::{CoverKind, CoverPatch, HabitatCover};

const BROAD_OFFSET: f32 = 0.25;
const DENSE_LITTER_OFFSET: f32 = 0.90;
/// Moss cushions and fallen leaves rest on the triangle under each corner.
/// Use the grass batch with zero bend and rise. These patches neither catch
/// the wind nor need a second masked pass for four vertical triangles.
pub(super) fn append_floor(
    meadow: &mut super::swath::Meadow<'_>,
    patches: &[CoverPatch],
    coord: ChunkCoord,
    lod: Lod,
    open: impl Fn(i32, i32) -> bool,
    height: impl Fn(f32, f32) -> f32,
) {
    let origin = coord.origin();
    for patch in patches {
        if lod == Lod::Far || lod == Lod::Mid && !patch.variant.is_multiple_of(2) {
            continue;
        }
        let (x, z) = (patch.at.x - origin.x, patch.at.y - origin.y);
        if !open(x, z) || meadow.mask.is_excluded_point(patch.at) {
            continue;
        }
        let [dx, dz] = patch
            .offset_mm
            .map(|mm| f32::from(mm) * 0.001 * DENSE_LITTER_OFFSET);
        let base = Vec3::new(x as f32 + dx, 0., z as f32 + dz);
        let (sin, cos) = (f32::from(patch.variant) * TAU / 256.).sin_cos();
        let along = Vec3::new(cos, 0., sin);
        let side = along.cross(Vec3::Y);
        let vigor = f32::from(patch.density.min(4)) * 0.25;
        // At most 0.24 m from the surveyed offset, including diagonal corners.
        let (rim, peak, radius, aspect, lift) = match patch.kind {
            CoverKind::Moss => (
                [0.18, 0.24, 0.095],
                [0.36, 0.43, 0.17],
                0.165 + vigor * 0.075,
                0.82,
                0.025 + vigor * 0.034,
            ),
            CoverKind::LeafLitter => (
                [0.31, 0.19, 0.09],
                [0.54, 0.38, 0.14],
                0.091 + vigor * 0.05,
                0.45,
                0.016,
            ),
            _ => continue,
        };
        let axes = [
            along,
            -side * aspect,
            -along * 0.72,
            side * aspect,
            Vec3::ZERO,
        ];
        let points = axes.map(|axis| base + axis * radius);
        if points
            .iter()
            .any(|p| meadow.mask.is_excluded_local(p.x, p.z))
        {
            continue;
        }
        let first = meadow.batch.positions.len() as u32;
        for (i, (p, axis)) in points.into_iter().zip(axes).enumerate() {
            let high = i == 4;
            let y = height(p.x, p.z) + if high { lift } else { 0.002 };
            meadow.batch.positions.push([p.x, y, p.z]);
            meadow
                .batch
                .normals
                .push((Vec3::Y + 0.36 * axis).normalize().to_array());
            meadow.batch.colors.push(super::color(
                if high { peak } else { rim },
                0.82 + 0.18 * vigor,
            ));
            meadow.wind.push([0., 0.]);
        }
        for i in 0..4 {
            meadow
                .batch
                .indices
                .extend([first + 4, first + i, first + (i + 1) % 4]);
        }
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

/// Append unclaimed habitat patches to the chunk's prairie atlas batch.
pub(super) fn append_cards(
    cards: &mut CardBatch,
    cover: &HabitatCover,
    coord: ChunkCoord,
    lod: Lod,
    season: sandbox_world::Season,
    managed: impl Fn(Point) -> bool,
    terrain_height: impl Fn(f32, f32) -> f32,
) {
    if cover.patches.is_empty() || lod == Lod::Far {
        return;
    }
    let pal = super::seasonal_turf_palette(season);
    let origin = ground(coord.origin());
    for patch in cover.patches.iter().filter(|p| !managed(p.at)) {
        if lod == Lod::Mid && !patch.variant.is_multiple_of(2) {
            continue;
        }
        let [ox, oz] = patch
            .offset_mm
            .map(|mm| f32::from(mm) * 0.001 * BROAD_OFFSET);
        let mut base = ground(patch.at) - origin + Vec3::new(ox, 0.0, oz);
        base.y = terrain_height(base.x, base.z) - 0.008;

        let (cell, width, height, root_rgb, tip_rgb) = match patch.kind {
            CoverKind::Bunchgrass => (0usize, 0.56, 0.34, pal.cool_root, pal.cool_tip),
            CoverKind::Straw => (0, 0.52, 0.30, pal.warm_root, pal.warm_tip),
            CoverKind::Sedge => (0, 0.60, 0.38, pal.cool_root, pal.warm_tip),
            CoverKind::Rush => (2, 0.58, 0.46, pal.cool_root, pal.cool_tip),
            CoverKind::Fern => (
                super::batched_cards::FERN,
                0.64,
                0.36,
                pal.forest_root,
                pal.forest_tip,
            ),
            CoverKind::Moss | CoverKind::LeafLitter => continue,
        };
        let dens = 0.86 + 0.10 * f32::from(patch.density);
        let yaw = f32::from(patch.variant) * TAU / 256.0;
        cards.patch(
            cell,
            base,
            yaw,
            [width * dens, height * dens],
            [
                botanical_card_vertex_tint(root_rgb, 0.64),
                botanical_card_vertex_tint(
                    tip_rgb,
                    if patch.kind == CoverKind::Fern {
                        0.75
                    } else {
                        1.04
                    },
                ),
            ],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::{Mesh, VertexAttributeValues};

    // The two original close-up catalogues are still shipped as authoring
    // assets. Check the files here, without linking them into the client.
    const ART: &[u8] = include_bytes!("../../../../../assets/kits/geometry/habitat-cover-v135.bin");
    const DENSE_ART: &[u8] =
        include_bytes!("../../../../../assets/kits/geometry/habitat-cover-v210.bin");
    const VARIANTS: usize = 3;
    const LEVELS: usize = 2;
    const KINDS: usize = 7;
    const STRIDE: usize = 12;
    const BROAD_SCALE: f32 = 1.44;

    struct Vertex {
        position: Vec3,
        normal: Vec3,
        tint: [f32; 4],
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
    }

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
        use std::cell::Cell;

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
        let mut cards = CardBatch::default();
        append_cards(
            &mut cards,
            &cover,
            coord,
            Lod::Near,
            sandbox_world::Season::Summer,
            |p| p == managed,
            |x, z| {
                assert!(sampled.replace(Some([x, z])).is_none());
                2.75
            },
        );
        let mesh = cards.into_mesh();

        let [x, z] = sampled.get().unwrap();
        assert!((x - 4.045).abs() < 0.000_01 && (z - 5.975).abs() < 0.000_01);
        let Some(VertexAttributeValues::Float32x3(vertices)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("missing cover positions");
        };
        assert_eq!(vertices.len(), 8);
        for face in vertices.chunks_exact(4) {
            let root = Vec3::from_array(face[0]).midpoint(Vec3::from_array(face[1]));
            assert!(root.distance(Vec3::new(x, 2.75 - 0.008, z)) < 0.00001);
            assert!(face[2][1] > 2.75 && face[3][1] > 2.75);
        }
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
    fn grounded_patches_share_the_slope_without_wind_or_a_second_fern() {
        use super::super::{
            Batch, EXCLUSION_ANY_HARD, FoliageExclusionGrid,
            swath::{GrassRoots, Meadow},
        };
        use worldgen::ecology::{EcologyChunk, PlantKind, PlantPatch};
        let coord = ChunkCoord::new(-5, 3);
        let origin = coord.origin();
        let patch = |x, kind| CoverPatch {
            at: Point::new(origin.x + x, origin.y),
            offset_mm: [-180, 180],
            kind,
            variant: (2 * x) as u8,
            density: 3,
        };
        let mut ecology = EcologyChunk::generate(42, coord, |_| None);
        ecology.vegetation.push(PlantPatch {
            at: origin,
            kind: PlantKind::Fern,
            variant: 3,
            density: 2,
        });
        let mut cover = HabitatCover {
            patches: vec![
                patch(0, CoverKind::Fern),
                patch(1, CoverKind::Moss),
                patch(2, CoverKind::LeafLitter),
                patch(3, CoverKind::Moss),
                patch(5, CoverKind::LeafLitter),
                patch(6, CoverKind::Moss),
            ],
        };
        let roots = GrassRoots::gather(Some(&mut ecology), Some(&mut cover));
        assert!(roots.has_fern(origin));
        assert!(cover.patches.is_empty());
        assert_eq!(ecology.vegetation.len(), 1);
        let mut mask = FoliageExclusionGrid::new(origin);
        mask.stamp_tile_flags_local(3, 0, EXCLUSION_ANY_HARD, 0.01);
        // The 1 cm shoulder touches the half-metre cell containing x=2.
        assert!(mask.is_excluded_local(2., 0.));
        let height = |x: f32, z: f32| 1.2 + x * 0.23 - z * 0.15;
        for lod in [Lod::Near, Lod::Mid] {
            let mut batch = Batch::default();
            let mut wind = Vec::new();
            append_floor(
                &mut Meadow {
                    batch: &mut batch,
                    wind: &mut wind,
                    mask: &mask,
                },
                &roots.floor,
                coord,
                lod,
                |x, _| x != 6,
                height,
            );
            assert_eq!(batch.indices.len(), 2 * 4 * 3);
            assert_eq!(wind, [[0., 0.]; 10]);
            for (i, &[x, y, z]) in batch.positions.iter().enumerate() {
                assert_eq!(x.round() as usize, [1, 5][i / 5]);
                assert!(z.abs() < 0.5);
                assert!((0.001..0.061).contains(&(y - height(x, z))));
            }
        }
    }

    #[test]
    fn dense_cover_keeps_signed_roots_with_bounded_cost_in_either_order() {
        use worldgen::CHUNK_SIZE;
        let coord = ChunkCoord::new(-43, 8);
        let origin = coord.origin();
        let patches: Vec<_> = (0..CHUNK_SIZE)
            .flat_map(|z| {
                (0..CHUNK_SIZE).map(move |x| CoverPatch {
                    at: Point::new(origin.x + x, origin.y + z),
                    offset_mm: [180, -180],
                    kind: CoverKind::Fern,
                    variant: (x + z) as u8,
                    density: 3,
                })
            })
            .collect();
        let mut cover = HabitatCover { patches };
        let roots = |cover: &HabitatCover, lod| {
            let mut cards = CardBatch::default();
            append_cards(
                &mut cards,
                cover,
                coord,
                lod,
                sandbox_world::Season::Summer,
                |_| false,
                |_, _| 0.,
            );
            if cards.is_empty() {
                return Vec::new();
            }
            let mesh = cards.into_mesh();
            let p = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .and_then(|p| p.as_float3())
                .expect("positions");
            let mut roots: Vec<_> = p
                .chunks_exact(8)
                .map(|c| {
                    let root = Vec3::from_array(c[0]).midpoint(Vec3::from_array(c[1]));
                    [
                        (root.x.round() as i32) + origin.x,
                        (root.z.round() as i32) + origin.y,
                    ]
                })
                .collect();
            assert_eq!(
                mesh.indices().expect("four triangles per clump").len(),
                12 * roots.len()
            );
            roots.sort_unstable();
            roots
        };
        for lod in [Lod::Near, Lod::Mid, Lod::Far] {
            let mut expected: Vec<_> = cover
                .patches
                .iter()
                .filter(|p| match lod {
                    Lod::Near => true,
                    Lod::Mid => p.variant.is_multiple_of(2),
                    Lod::Far => false,
                })
                .map(|p| [p.at.x, p.at.y])
                .collect();
            expected.sort_unstable();
            assert_eq!(roots(&cover, lod), expected);
            cover.patches.reverse();
            assert_eq!(roots(&cover, lod), expected);
        }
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
        let mut cards = CardBatch::default();
        append_cards(
            &mut cards,
            &cover,
            coord,
            Lod::Near,
            sandbox_world::Season::Summer,
            |_| false,
            |_, _| 0.0,
        );
        let mesh = cards.into_mesh();
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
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
