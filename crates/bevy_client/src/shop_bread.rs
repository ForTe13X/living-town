//! One scored loaf, instanced on each active retail tray and reused in the hands.
//! These are projections of stock. They carry no inventory of their own.
use crate::shop_encounter::smooth;
use bevy::prelude::*;

#[derive(Resource)]
pub(crate) struct LoafAssets(pub Handle<Mesh>, pub Handle<StandardMaterial>);

pub(crate) fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mesh = meshes.add(bread_mesh());
    let material = materials.add(StandardMaterial {
        base_color_texture: Some(images.add(crust())),
        perceptual_roughness: 0.79,
        reflectance: 0.24,
        ..default()
    });
    commands.insert_resource(LoafAssets(mesh, material));
}

// The baked underside is flat at -0.072 * 0.64. Keep the loaf inside its
// assigned pocket on crowded trays, with its long dimension along the rail.
pub(crate) fn on_tray(seat: Vec3, pitch: Vec2) -> Transform {
    let scale = (pitch.x * 0.94 / 0.306).min(pitch.y * 0.94 / 0.17).min(1.);
    Transform::from_translation(seat + Vec3::Y * (scale * 0.04608))
        .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2))
        .with_scale(Vec3::splat(scale))
}

// Tileable across the underside. The larger toasting pattern follows the
// cut geometry in vertex colour. This small detail map adds flour, blisters
// and pores without changing the outline or requiring a per-frame shader.
const BREAD_SIZE: (u32, u32) = (192, 128);

fn crust_texels() -> Vec<u8> {
    let (w, h) = BREAD_SIZE;
    let mut texels = Vec::with_capacity((w * h * 4) as usize);
    let hash = |x: u32, y: u32| {
        let mix = x.wrapping_mul(0xD168_AAAD) ^ y.wrapping_mul(0x9E37_79B9);
        let a = (mix ^ (mix >> 16)).wrapping_mul(0x7FEB_352D);
        let b = (a ^ (a >> 15)).wrapping_mul(0x846C_A68B);
        ((b ^ (b >> 16)) & 0xFFFF) as f32 / 65535.
    };
    for y in 0..h {
        for x in 0..w {
            let patch = |g: u32| {
                let (i, j) = (x / g, y / g);
                let lo = (x % g) as f32 / g as f32;
                let hi = (y % g) as f32 / g as f32;
                let row = |v| hash(i, v) * (1. - lo) + hash(i + 1, v) * lo;
                row(j) * (1. - hi) + row((j + 1) % (h / g)) * hi
            };
            let grain = hash(x + 219, y);
            let flour = smooth(0.4 * patch(16) + 0.36 * patch(4) + 0.24 * grain, 0.56, 0.76);
            let pore = smooth(0.40 * patch(2) + 0.60 * grain, 0.77, 0.94);
            let bake = 0.72 + 0.145 * patch(8) + 0.17 * grain - 0.40 * pore;
            let tone = Vec3::new(bake + 0.05, bake, bake * 0.85).lerp(Vec3::ONE, flour);
            for c in tone.to_array() {
                texels.push((c.clamp(0., 1.) * 255.0).round() as u8);
            }
            texels.push(255);
        }
    }
    texels
}

fn crust() -> Image {
    crate::shop_surface::opaque_map(
        BREAD_SIZE.0,
        BREAD_SIZE.1,
        crust_texels(),
        false,
        bevy::image::ImageAddressMode::ClampToEdge,
    )
}

fn bread_mesh() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    const RINGS: u32 = 72;
    const SLICES: u32 = 40;
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    let mut uvs = Vec::new();
    let mut indices = Vec::new();
    // Local +Z along the length. The single UV seam lies underneath.
    // Round the tips and split the crust along three tapered diagonal cuts.
    for i in 0..=RINGS {
        let u = 2. * i as f32 / RINGS as f32 - 1.0;
        let r = (1.0 - u.abs().powf(2.58)).max(0.0).sqrt();
        for j in 0..=SLICES {
            let v = j as f32 / SLICES as f32;
            let (s, c) = (std::f32::consts::TAU * (v - 0.5)).sin_cos();
            let x = s * r;
            let edge = [-0.51, 0.0, 0.51]
                .into_iter()
                .map(|z| {
                    let h = (u - z - x * 0.25 + x * x * 0.086).abs();
                    let width = 0.112 * (1. - 0.64 * x * x);
                    (1. - smooth(h, width * 0.24, width)) * smooth(c, 0.32, 0.74)
                })
                .fold(0.0, f32::max);
            let ripple = 0.0013 * (11.0 * x + u * 7.0).sin() + 0.00055 * (24. * x - u * 34.).sin();
            let rough = ripple * smooth(c, -0.75, 0.4);
            let p = Vec3::new(
                x * (0.082 + rough) + 0.002 * r * u,
                r * (0.072 * c.max(-0.64) - edge * 0.009 + rough),
                u * 0.153,
            );
            // Hot contact with the baking floor leaves a darker heel. Keep
            // the same colour on the shelf, as it lifts and in both palms.
            let heel = Vec3::new(0.211, 0.061, 0.014);
            let crust = Vec3::new(0.408, 0.098, 0.016)
                .lerp(Vec3::new(0.82, 0.341, 0.090), 1. - smooth(c, -0.19, 0.95));
            let toast = smooth(c + rough * 58., -0.74, -0.22);
            let base = heel.lerp(crust, toast) * (0.87 + 0.13 * r);
            let dust = smooth(c, 0.56, 0.98)
                * smooth(
                    (23. * x - u * 31.).sin() * 0.28 + (x * 7.0 + u * 21.).cos() * 0.61,
                    -0.18,
                    0.7,
                );
            let tone = base
                .lerp(Vec3::new(0.985, 0.723, 0.39), dust * 0.42)
                .lerp(
                    Vec3::new(0.294, 0.061, 0.009),
                    0.76 * 4. * edge * (1. - edge),
                )
                .lerp(Vec3::new(1., 0.715, 0.298), smooth(edge, 0.13, 0.91));
            positions.push(p.to_array());
            colors.push(tone.extend(1.).to_array());
            uvs.push([i as f32 / RINGS as f32, v]);
            if i < RINGS && j < SLICES {
                let a = i * (SLICES + 1) + j;
                let b = a + SLICES + 1;
                if i > 0 {
                    indices.extend_from_slice(&[a, b, a + 1]);
                }
                if i < RINGS - 1 {
                    indices.extend_from_slice(&[a + 1, b, b + 1]);
                }
            }
        }
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_indices(Indices::U32(indices));
    // With millimetre-scale scoring the angle-weighted path skips most
    // corners. Give both copies of the UV seam one lighting normal, and
    // use the analytic axis at the duplicated poles.
    mesh.compute_area_weighted_normals();
    if let Some(bevy::mesh::VertexAttributeValues::Float32x3(ns)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
    {
        for (i, row) in ns.chunks_exact_mut((SLICES + 1) as usize).enumerate() {
            if i == 0 {
                row.fill(Vec3::NEG_Z.to_array());
            } else if i == RINGS as usize {
                row.fill(Vec3::Z.to_array());
            } else {
                let j = SLICES as usize;
                let u = (Vec3::from_array(row[0]) + Vec3::from_array(row[j]))
                    .normalize_or(Vec3::NEG_Y)
                    .to_array();
                row[0] = u;
                row[j] = u;
            }
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crowded_trays_have_smaller_rolls_and_no_floating_underside() {
        let mesh = bread_mesh();
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!()
        };
        for pitch in [
            Vec2::splat(0.08),
            Vec2::new(0.38, 0.24),
            Vec2::new(0.7, 0.145),
        ] {
            let pose = on_tray(Vec3::ZERO, pitch);
            let mut lowest = f32::INFINITY;
            for pos in positions {
                let p = pose.transform_point(Vec3::from_array(*pos));
                lowest = lowest.min(p.y);
                assert!(p.x.abs() < pitch.x * 0.5 && p.z.abs() < pitch.y * 0.5);
            }
            assert!(lowest.abs() < 0.0001);
        }
    }

    #[test]
    fn mesh_has_finite_normals_and_only_one_small_loaf() {
        use bevy::mesh::VertexAttributeValues;
        let mesh = bread_mesh();
        let image = crust();
        assert_eq!(image.texture_descriptor.mip_level_count, 7);
        assert!(
            image
                .data
                .as_ref()
                .unwrap()
                .chunks_exact(4)
                .all(|p| p[3] == 255)
        );
        let texture = crust_texels();
        assert_eq!(texture.len(), (BREAD_SIZE.0 * BREAD_SIZE.1 * 4) as usize);
        assert!(texture.chunks_exact(4).all(|p| p[3] == 255));
        let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!()
        };
        assert!(uv.iter().flatten().all(|v| (0.0..=1.).contains(v)));
        for attr in [Mesh::ATTRIBUTE_POSITION, Mesh::ATTRIBUTE_NORMAL] {
            let Some(VertexAttributeValues::Float32x3(v)) = mesh.attribute(attr) else {
                panic!()
            };
            if attr.id == Mesh::ATTRIBUTE_NORMAL.id {
                assert!(v.iter().all(|n| Vec3::from_array(*n).is_normalized()));
            }
            assert!(v.len() < 3100);
            assert!(v.iter().all(|v| Vec3::from_array(*v).is_finite()));
        }
    }
}
