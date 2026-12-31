//! Coiled cuts have a continuous scalp and short loops. Give both a
//! two-dimensional fibre pattern and keep the straight lock atlas intact.
use super::{
    CharacterManifest, CharacterPbrTextures, ImageAddressMode, MipFilterKind, TextureFormat,
    add_pbr_triplet, build_mipmapped_rgba8_image, height_to_opengl_normal_rgba8,
    periodic_value_noise,
};
use bevy::{mesh::VertexAttributeValues, prelude::*};

#[derive(Clone)]
pub(crate) struct Coils {
    slots: Vec<usize>,
    maps: CharacterPbrTextures,
}

impl Coils {
    pub fn load(manifest: &CharacterManifest, imgs: &mut Assets<Image>) -> Option<Self> {
        let slots: Vec<_> = manifest
            .wardrobe
            .slots
            .iter()
            .filter(|s| s.coiled)
            .map(|s| s.index)
            .collect();
        if slots.is_empty() {
            return None;
        }
        Some(Self {
            slots,
            maps: add_pbr_triplet(imgs, images()),
        })
    }

    pub fn get(&self, index: usize) -> Option<&CharacterPbrTextures> {
        self.slots.contains(&index).then_some(&self.maps)
    }

    // The v3 export keeps an opaque strip at v = 0.018..0.041 and
    // strand UVs at 0.16..0.99. Stretch each island independently.
    pub fn retile(mesh: &mut Mesh) {
        if let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
        {
            for [_, v] in uv {
                *v = if *v < 0.1 {
                    0.06 + (*v - 0.018) * 21.
                } else {
                    0.62 + (*v - 0.16) * 0.44
                };
            }
        }
    }
}

fn images() -> (Image, Image, Image) {
    let n = super::CHARACTER_PROCEDURAL_PBR_RES;
    let len = (n * n) as usize;
    let mut color = Vec::with_capacity(4 * len);
    let mut height = Vec::with_capacity(len);
    let mut arm = Vec::with_capacity(4 * len);
    for y in 0..n {
        let v = y as f32 / n as f32;
        let cap = v < 0.59;
        // Curve the fibre ridges in small groups. On the scalp, tile
        // seamlessly across the nape. Each loop covers a smaller area.
        let (nx, ny) = if cap { (28, 14) } else { (2, 3) };
        for x in 0..n {
            let u = x as f32 / n as f32;
            let noise = |a, b, k, s| periodic_value_noise(a, b, nx * k, ny * k, s);
            let a = u + 0.9 * (noise(u, v, 1, 17) - 0.5) / nx as f32;
            let b = v + 0.9 * (noise(u, v, 1, 13) - 0.5) / ny as f32;
            let clump = noise(a, b, 1, 23);
            let fibre = noise(a, b, 4, 31);
            let ridge = (clump * 13. + fibre * 3.).sin() * 0.5 + 0.5;
            let h = 0.44 * clump + 0.31 * ridge + 0.25 * fibre;
            height.push(h);
            // Vary the actual silhouette. Both strip edges should
            // disappear into the underlayer before the last texel.
            let radius = (2. * u - 1.).powi(2) + ((v - 0.805) * 5.25).powi(2);
            let alpha = if cap {
                1.
            } else {
                let edge = u.min(1. - u) / 0.065;
                let end = (v - 0.62).min(0.985 - v) / 0.028;
                let mask = (0.94 - radius + 0.85 * (fibre - 0.5) + 0.24 * (ridge - 0.5)) * 4. + 0.5;
                mask.min(edge).min(end).clamp(0., 1.)
            };
            let value = 0.54 + 0.37 * h;
            let byte = |x: f32| (x.clamp(0., 1.) * 255.).round() as u8;
            color.extend([
                byte(value * 1.02),
                byte(value),
                byte(value * 0.97),
                byte(alpha),
            ]);
            arm.extend([byte(0.66 + 0.31 * h), byte(0.74 - 0.12 * fibre), 0, 255]);
        }
    }
    let image = |data, fmt, kind| {
        build_mipmapped_rgba8_image(n, data, fmt, ImageAddressMode::ClampToEdge, kind)
    };
    (
        image(
            color,
            TextureFormat::Rgba8UnormSrgb,
            MipFilterKind::ColorPreserveAlpha {
                cutoff: crate::character_cast::HAIR_ALPHA_MASK_CUTOFF,
            },
        ),
        image(
            height_to_opengl_normal_rgba8(&height, n as usize, 1.6, false),
            TextureFormat::Rgba8Unorm,
            MipFilterKind::Normal,
        ),
        image(arm, TextureFormat::Rgba8Unorm, MipFilterKind::Color),
    )
}
