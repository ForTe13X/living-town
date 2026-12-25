//! Alpha-weighted minification for canonical CC0 v3 hair and eye textures. Filter a bounded set
//! of samples per source once without mutating the original GPU texture.
use super::{PortraitCache, smooth};
use bevy::{
    image::{ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::TextureFormat,
};

const SIDE: usize = 256;
pub(super) const LOCK_THRESHOLD: u8 = 96;
pub(crate) const HAIR_CUTOFF: f32 = LOCK_THRESHOLD as f32 / 255.;

pub(super) fn strand_levels(bytes: &mut Vec<u8>, side: usize) -> u32 {
    if !(8..=512).contains(&side) || !side.is_power_of_two() || bytes.len() != side * side * 4 {
        return 1;
    }
    let mut width = side;
    let mut start = 0;
    let mut count = 1;
    bytes.reserve(bytes.len() / 3);
    while width > 4 && count < 6 {
        let next = bytes.len();
        let mut histogram = [0u32; 256];
        let mut opaque = 0;
        for y in 0..width / 2 {
            for x in 0..width / 2 {
                let p = start + (y * width + x) * 8;
                let mut rgb = [0u32; 3];
                let mut alpha = 0;
                for i in [p, p + 4, p + width * 4, p + width * 4 + 4] {
                    let a = u32::from(bytes[i + 3]);
                    opaque += u32::from(a >= u32::from(LOCK_THRESHOLD));
                    alpha += a;
                    for c in 0..3 {
                        rgb[c] += u32::from(bytes[i + c]) * a;
                    }
                }
                let a = (alpha + 2) / 4;
                histogram[a as usize] += 1;
                let [r, g, b] = rgb.map(|c| ((c + alpha / 2) / alpha.max(1)) as u8);
                bytes.extend_from_slice(&[r, g, b, a as u8]);
            }
        }
        // Find the quantile at which one quarter as many texels survive.
        // Limit gain so that isolated transparent flyaways stay transparent.
        let mut seen = 0;
        let goal = (opaque + 2) / 4;
        let survivors: u32 = histogram[usize::from(LOCK_THRESHOLD)..].iter().sum();
        if goal > 0 && survivors.abs_diff(goal) > (goal / 50).max(1) {
            for a in (1..=255).rev() {
                seen += histogram[a];
                if seen >= goal {
                    let gain =
                        ((u32::from(LOCK_THRESHOLD) * 256).div_ceil(a as u32)).clamp(192, 448);
                    if gain != 256 {
                        for texel in bytes[next..].chunks_exact_mut(4) {
                            texel[3] = ((u32::from(texel[3]) * gain) / 256).min(255) as u8;
                        }
                    }
                    break;
                }
            }
        }
        count += 1;
        start = next;
        width /= 2;
    }
    count
}

// Grow groups of fibres along the local V of each existing card. A common
// bend follows the lock while longitudinal variation breaks up the edge.
// Evaluate the curved profile and the colour once per row / column.
fn feather(bytes: &mut [u8]) {
    let mut fibres = [(0., 0.); SIDE];
    for (i, f) in fibres.iter_mut().enumerate() {
        let x = i as f32;
        let coarse = (x * 0.151 + (0.079 * x).sin()).cos();
        let fine = (x * 0.72 + 1.43 * (x * 0.42).sin()).sin();
        *f = (
            0.973 + 0.073 * coarse + 0.102 * fine,
            0.67 * coarse + 0.33 * fine,
        );
    }
    for (y, row) in bytes.chunks_exact_mut(SIDE * 4).enumerate() {
        let v = y as f32 / (SIDE - 1) as f32;
        let bend = (v * 7.4).sin() * 6. + (v * 19.5).sin() * 1.9;
        let ends = smooth(v, 0.42, 1.);
        for (x, pixel) in row.chunks_exact_mut(4).enumerate() {
            // Sample at the subtexel bend. Rounding to one column turns
            // fine curves into a staircase, even before mip generation.
            let u = (x as f32 + bend).clamp(0., (SIDE - 1) as f32);
            let i = u as usize;
            let f = u - i as f32;
            let (a, b) = fibres[i];
            let (c, d) = fibres[(i + 1).min(SIDE - 1)];
            let tint = a + (c - a) * f;
            let wave = b + (d - b) * f;
            let side = (u / 127.5 - 1.).abs();
            let edge = 1. - smooth(side - 0.135 * wave, 0.49 - 0.18 * ends, 1.);
            let split = smooth(wave, -1., -0.6 + 0.48 * ends);
            let fade = 1. - smooth(v, 0.865 + 0.067 * wave, 1.0);
            pixel[3] = (pixel[3] as f32 * edge * fade * (0.25 + 0.75 * split)) as u8;
            for c in &mut pixel[..3] {
                *c = (*c as f32 * tint).round() as u8;
            }
        }
    }
}

fn minify(src: &Image, hair: bool) -> Option<Image> {
    let desc = &src.texture_descriptor;
    let size = desc.size.width as usize;
    if !matches!(size, 512 | 1024) {
        return None;
    }
    let format = TextureFormat::Rgba8UnormSrgb;
    let original = super::source::pixels(src, size, format)?;
    let step = size / SIDE;
    let taps = if size == 512 {
        [0, 1, size, size + 1]
    } else {
        [1, size + 3, 2 * size, 3 * size + 2]
    };
    let mut data = Vec::with_capacity(SIDE * SIDE * 16 / 3);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let offset = (y * size + x) * step;
            let mut rgb = [0u32; 3];
            let mut alpha = 0;
            for tap in taps {
                let i = (offset + tap) * 4;
                let a = u32::from(original[i + 3]);
                alpha += a;
                for c in 0..3 {
                    rgb[c] += u32::from(original[i + c]) * a;
                }
            }
            data.extend_from_slice(&rgb.map(|v| ((v + alpha / 2) / alpha.max(1)) as u8));
            data.push(((alpha + 2) / 4) as u8);
        }
    }
    if hair {
        // The loaded hair cards carry a strong baked dye. Retain the
        // authored flow as value and apply the person's colour in the material.
        let value =
            |p: &[u8]| (u64::from(p[0]) * 3 + u64::from(p[1]) * 5 + u64::from(p[2]) * 2) / 10;
        let (sum, weight) = data.chunks_exact(4).fold((0, 0), |(sum, w), p| {
            let a = u64::from(p[3]);
            (sum + value(p) * a, w + a)
        });
        let mean = (sum as f32 / weight.max(1) as f32).max(5.);
        for p in data.chunks_exact_mut(4) {
            // The source colour contains sharp, angular changes between
            // overlapping locks. Carry their direction at lower contrast.
            // Keep the finer longitudinal structure above it.
            let neutral = (114. + 60. * (value(p) as f32 / mean)).clamp(120., 218.) as u8;
            p[..3].fill(neutral);
        }
        feather(&mut data);
    }
    let levels = strand_levels(&mut data, SIDE);
    let mut out = Image::new_uninit(desc.size, desc.dimension, format, src.asset_usage);
    out.texture_descriptor.size.width = SIDE as u32;
    out.texture_descriptor.size.height = SIDE as u32;
    out.texture_descriptor.mip_level_count = levels;
    out.data = Some(data);
    out.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        anisotropy_clamp: 4,
        ..ImageSamplerDescriptor::linear()
    });
    Some(out)
}

impl PortraitCache {
    pub(in super::super) fn portrait_map(
        &mut self,
        mat: &mut StandardMaterial,
        images: &mut Assets<Image>,
        hair: bool,
    ) -> bool {
        let Some(source) = &mat.base_color_texture else {
            return false;
        };
        let id = source.id();
        let handle = if let Some(h) = self.filtered.get(&id) {
            h.clone()
        } else {
            let Some(image) = images.get(id).and_then(|src| minify(src, hair)) else {
                return false;
            };
            let h = images.add(image);
            self.filtered.insert(id, h.clone());
            h
        };
        mat.base_color_texture = Some(handle);
        if hair {
            // A single normal field follows the groom across the twisting cards.
            mat.normal_map_texture = None;
            mat.double_sided = false;
            mat.cull_mode = None;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strand_minification_limits_work_and_ignores_transparent_colour() {
        let mut invalid = vec![1, 2, 3, 4];
        assert_eq!(strand_levels(&mut invalid, 1024), 1);
        assert_eq!(invalid, [1, 2, 3, 4]);
        let mut data = [130, 60, 28, 255, 0, 244, 0, 0].repeat(32);
        assert_eq!(strand_levels(&mut data, 8), 2);
        assert_eq!(data.len(), (64 + 16) * 4);
        for texel in data[256..].chunks_exact(4) {
            assert_eq!(texel[..3], [130, 60, 28]);
            assert!(texel[3] >= LOCK_THRESHOLD);
        }
        let mut opaque = [100, 77, 36, 255].repeat(32 * 32);
        assert_eq!(strand_levels(&mut opaque, 32), 4);
        assert_eq!(opaque.len(), (1024 + 256 + 64 + 16) * 4);
    }

    #[test]
    fn fibre_mask_varies_inside_the_lock_and_preserves_the_roots() {
        let mut pixels = [120, 64, 36, 255].repeat(SIDE * SIDE);
        feather(&mut pixels);
        let covered = |y: usize| {
            pixels[y * SIDE * 4..(y + 1) * SIDE * 4]
                .chunks_exact(4)
                .filter(|p| p[3] >= LOCK_THRESHOLD)
                .count()
        };
        assert!((145..222).contains(&covered(0)));
        assert!(covered(177) < covered(0));
        assert_eq!(covered(255), 0);
        assert!(pixels[..SIDE * 4].chunks_exact(4).any(|p| p[0] > 130));
    }
}
