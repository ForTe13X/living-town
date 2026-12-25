//! Local facial/hand skin detail pass utilities. Live CC0 v3 `LOD0` actors use
//! `assets/kits/characters/textures/char_skin-{Diffuse,arm,nor_gl}.ktx2`.
//! Retain source coordinates and maps. Generate the finer
//! pigmentation once per skin and sample it through a second UV channel.
use super::{PortraitCache, falloff, smooth, window};
use bevy::{mesh::UvChannel, prelude::*, render::render_resource::TextureFormat};

const SIZE: usize = 1024;
const CENTER: f32 = 529.23;

/// In the baked skin, U runs down the face. Both mouth rims curl inwards
/// and several lower lip vertices are physically above the upper ones.
/// Decode the two lip loops and the separate island inside the mouth.
pub(super) fn lower_lip(uv: Vec2) -> Option<f32> {
    let p = uv * SIZE as f32;
    if (895.0..=960.).contains(&p.x) && (p.y - CENTER).abs() <= 28. {
        Some(smooth(p.x, 928.7, 932.6))
    } else if p.y >= 959. && (760.0..=962.).contains(&p.x) {
        // Mirrored halves of the oral cavity meet at U=861.
        Some(1. - smooth((p.x - 861.).abs(), 29., 40.))
    } else {
        None
    }
}

fn grain(mut v: u32) -> f32 {
    v = (v ^ (v >> 16)).wrapping_mul(0x7feb_352d);
    v = (v ^ (v >> 15)).wrapping_mul(0x846c_a68b);
    (v ^ (v >> 16)) as f32 * (1.0 / u32::MAX as f32)
}

// U runs down the face. In this space the rightward coordinate runs
// opposite V. Geometry and pigment share this curve on all four faces.
pub(super) fn forehead(uv: Vec2) -> Vec2 {
    let p = uv * SIZE as f32;
    Vec2::new(CENTER - p.y, -p.x)
}

// The narrow turn inside each nasal wing is eight to ten mm lower on
// the taller meshes. It shares the same patch in the face atlas. Along
// the crease use a wider radius than across it and leave the tip alone.
pub(super) fn recess(uv: Vec2) -> f32 {
    let p = uv * SIZE as f32;
    let u = p.x - 899.67;
    let v = (p.y - CENTER).abs() - 8.33;
    if u.abs() >= 5. || v.abs() >= 6. {
        return 0.;
    }
    let a = (0.8 * u + 0.6 * v) / 1.93;
    let b = (0.8 * v - 0.6 * u) / 1.17;
    let pit = 0.83 * (1. - smooth(a * a + b * b, 0.17, 1.83)) + 0.093 * falloff(u / 2.45, v / 2.83);
    // The outer wall turns back towards the key before it meets the rim.
    let wall = window(p.x, 897.22, 898.55, 899.97, 901.29)
        * window((p.y - CENTER).abs(), 7., 8.4, 10.5, 11.53);
    pit.max(0.90 * wall)
}

pub(super) fn arch(x: f32) -> f32 {
    -838.15 - (x.abs() - 35.5).powi(2) * 0.008 + x * 0.011
}

// Colour deltas in eight-bit sRGB. Keep the darkest freckles sparse.
// Finer variations ride inside the broad pigment pattern on the mesh.
fn variation(u: f32, v: f32, seed: u32) -> Vec3 {
    let across = v - CENTER;
    let x = across.abs();
    let fade = window(u, 815., 832., 959., 979.) * (1. - smooth(x, 64., 90.));
    let id = (2. * u) as u32 + (2 * SIZE) as u32 * (2. * v) as u32;
    let fine = grain(id ^ seed);
    let cluster = grain((id & 0xffff_c7f8) ^ seed);
    let tone = (fine - 0.5) * 11. + (cluster - 0.5) * 3.2;
    let mut result = Vec3::splat(tone);
    if (857.0..914.).contains(&u) {
        let bridge = falloff((u - 877. - 0.10 * x) / 12., (x - 18.) / 34.);
        // A pore may be a single sample. A freckle has a center and a
        // soft rim on the underlying skin. Leave space between the cells.
        let cell = (u / 3.5).floor() as u32 + 512 * (v / 3.5).floor() as u32;
        let roll = grain(cell ^ seed);
        let spot = if roll > 0.77 {
            let bias = |salt| 1.0 + 1.5 * grain(cell ^ salt ^ seed);
            let radius = 0.38 + 0.47 * grain(cell ^ 0x6f2a ^ seed);
            falloff(
                (u % 3.5 - bias(0x3e1a)) / radius,
                (v % 3.5 - bias(0x9a57)) / radius,
            ) * smooth(roll, 0.77, 0.93)
        } else {
            0.
        };
        let melanin = 0.61 * smooth(fine, 0.949 - 0.021 * cluster, 1.) + 1.64 * spot;
        result -= Vec3::new(29., 31., 26.) * (melanin * bridge);
        result += Vec3::new(6.7, -2.3, -3.3) * falloff((x - 42.) / 20., (u - 888.) / 15.);
        result += Vec3::new(6., -1., -2.) * falloff(x / 8., (u - 889.) / 5.4);
    }
    if (14.0..66.).contains(&x) && (826.0..874.).contains(&u) {
        let angle = x - 34.;
        // Vary density over the ridge and follow its arc at the outer tail.
        let brow = u + arch(-across);
        let fibre = 0.90 + 0.10 * (x * 2.23 - brow * 1.46 + fine * 0.95).sin();
        let band = falloff(brow / 2.9, angle / 18.2) * fibre;
        result -= Vec3::new(46., 41., 37.) * band;
        let crease = u - 850.1 - 0.022 * angle * angle;
        let trough = u - 870.7 + 0.015 * angle * angle;
        result -= Vec3::new(17., 18., 16.) * falloff(crease / 1.19, angle / 12.);
        result -= Vec3::new(10., 13., 12.) * falloff(trough / 0.93, angle / 14.);
    }
    if (915.0..950.).contains(&u) && x < 24. {
        let lip = falloff((u - 931.) / 11., x / 15.8);
        let pleat = (across * 3.4 - u * 0.33 + 0.8 * (across * 1.28).sin() + fine * 0.84).sin();
        result += (Vec3::new(8., -8., -3.) + Vec3::splat(pleat * 9.2)) * lip;
        result += Vec3::new(18., 15., 12.) * falloff((u - 941.) / 1.46, x / 8.);
    }
    (result * fade).clamp(Vec3::splat(-70.), Vec3::splat(24.))
}

// The mirrored palm islands lie on either side of U=576. Follow the
// three principal flexion creases in atlas pixels, with a softer return
// on the heel. End inside the island, before the fingers fan out.
fn palm(u: f32, v: f32, seed: u32) -> Vec3 {
    let extent = window(u, 685., 692., 725., 731.) * window(v, 859., 868., 900., 907.);
    if extent <= 0. {
        return Vec3::ZERO;
    }
    let id = (2. * u) as u32 + (2 * SIZE) as u32 * (2. * v) as u32;
    let fine = grain(id ^ seed) - 0.5;
    let fold = |d: f32| {
        let x = d + fine * 0.47;
        falloff(x / 0.54, 0.) - 0.42 * falloff((x - 0.95) / 0.64, 0.)
    };
    let first = u - (716.9 - 0.295 * (v - 872.) + 0.018 * (v - 883.).powi(2));
    let second = u - (724.1 - 0.221 * (v - 882.) - 0.009 * (v - 882.).powi(2));
    let thumb = v - (880.1 - 0.019 * (u - 691.).powi(2));
    let crease = fold(first) * window(v, 865., 871., 888., 899.)
        + 0.84 * fold(second) * window(v, 876., 884., 904., 912.)
        + 0.96 * fold(thumb) * window(u, 684., 692., 705., 713.);
    let pad =
        falloff((u - 702.) / 15., (v - 872.) / 7.) + falloff((u - 697.) / 14., (v - 898.) / 9.);
    let flush = Vec3::new(7.5, 1.1, 1.4) * pad;
    extent * (Vec3::splat(9.4 * fine) + flush - Vec3::new(24., 29., 26.) * crease)
}

// Centres of the four PIP joints in the original hand island, measured
// after the same bind transform used for the finger curl. The two middle
// values follow the finger rather than the horizontal edge of the map.
// The last pair is the distance to the distal fold and the pad half-width.
const DIGITS: [(f32, f32, f32, f32, f32, f32); 4] = [
    (728.4, 925.9, 0.790, 0.615, 6.18, 3.46),
    (744.1, 910.35, 0.860, 0.515, 12.45, 4.43),
    (755., 889.85, 0.951, 0.309, 13.2, 4.69),
    (754.23, 862.7, 0.996, -0.086, 10.6, 4.58),
];

fn phalanges(u: f32, v: f32, seed: u32) -> Vec3 {
    for (x, y, a, b, gap, width) in DIGITS {
        let t = (u - x) * a + (v - y) * b;
        let z = ((v - y) * a - (u - x) * b) / width;
        if t < -10. || t > gap + 9. || z.abs() >= 1.38 {
            continue;
        }
        let extent = window(t, -10., -4., gap + 4., gap + 9.) * (1. - smooth(z.abs(), 0.74, 1.38));
        let id = (2. * u) as u32 + (2 * SIZE) as u32 * (2. * v) as u32;
        let fine = grain(id ^ seed) - 0.5;
        let ridge = |d: f32| falloff(d / 0.43, 0.) - 0.29 * falloff((d - 0.76) / 0.55, 0.);
        let p = t + 0.49 * z * z - 0.12 * z + 0.25 * fine;
        let folds =
            ridge(p) + 0.43 * ridge(p + 1.23) + 0.68 * ridge(t - gap - 0.31 * z * z + 0.19 * fine);
        let pad = falloff((t - gap - 3.85) / 4.4, z / 0.91) + 0.38 * falloff(p / 2.35, 0.);
        return extent
            * (Vec3::splat(10. * fine) + Vec3::new(9.8, -0.4, -1.2) * pad
                - Vec3::new(24., 30., 28.) * folds);
    }
    Vec3::ZERO
}

// Green is perceptual roughness. Break up the broad reflection on the
// palm and the bright line where the jaw turns into the neck. Do this
// only on the fitted atlas. The eye and lip have their own highlights.
fn broaden(data: &mut [u8], u: usize, v: usize, t: f32) {
    let green = (v * SIZE + u) * 4 + 1;
    let old = f32::from(data[green]);
    let spread = (249. + 0.14 * (old - 190.)).clamp(0., 255.);
    data[green] = (old + t * (spread - old).max(0.)).round() as u8;
}

// Keep the painted color at every source sample. UV1 places the intact
// atlas at top left, the head in the right strip and the two hands in
// the strip below. Each enlarged island uses a single affine transform.
// The half-texel offset aligns the centers at both sample rates.
const WIDTH: usize = 1792;
const HEIGHT: usize = 1472;
const HEAD: [usize; 4] = [640, 160, SIZE, 0];
const HANDS: [usize; 4] = [320, 800, 0, SIZE];

fn color_uv(point: Vec3, uv: Vec2) -> [f32; 2] {
    let p = uv * SIZE as f32;
    // Several bounding boxes overlap in the source atlas. Bind height
    // distinguishes the scalp from a cuff and the fingers from the feet.
    let tile = if point.y > 1.36 && p.x > 650. && p.y < 878. {
        Some(HEAD)
    } else if point.x.abs() > 0.30 && p.y > 818. {
        Some(HANDS)
    } else {
        None
    };
    let pixel = if let Some([x, y, left, top]) = tile {
        (p - Vec2::new(x as f32, y as f32)) * 2. + Vec2::new(left as f32, top as f32)
            - Vec2::splat(0.5)
    } else {
        p
    };
    (pixel / Vec2::new(WIDTH as f32, HEIGHT as f32)).to_array()
}

pub(super) fn bind(mesh: &mut Mesh) -> bool {
    use bevy::mesh::VertexAttributeValues::{Float32x2, Float32x3};
    let (Some(Float32x3(points)), Some(Float32x2(uv)), None) = (
        mesh.attribute(Mesh::ATTRIBUTE_POSITION),
        mesh.attribute(Mesh::ATTRIBUTE_UV_0),
        mesh.attribute(Mesh::ATTRIBUTE_UV_1),
    ) else {
        return false;
    };
    if points.len() != uv.len() {
        return false;
    }
    let map: Vec<_> = points
        .iter()
        .zip(uv)
        .map(|(&p, &t)| color_uv(Vec3::from_array(p), Vec2::from_array(t)))
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, map);
    true
}

fn expand(source: &[u8], pixels: &mut [u8], [x, y, left, top]: [usize; 4]) {
    let w = if left == 0 { SIZE } else { WIDTH - left };
    let h = if top == 0 { HEIGHT } else { HEIGHT - top };
    for row in 0..h / 2 {
        let start = ((y + row) * SIZE + x) * 4;
        let next = (start + SIZE * 4).min(((SIZE - 1) * SIZE + x) * 4);
        let mut out = ((top + 2 * row) * WIDTH + left) * 4;
        for col in 0..w / 2 {
            let a = col * 4;
            let b = (a + 4).min((SIZE - 1 - x) * 4);
            for c in 0..4 {
                let p = u16::from(source[start + a + c]);
                let q = u16::from(source[start + b + c]);
                let r = u16::from(source[next + a + c]);
                let s = u16::from(source[next + b + c]);
                pixels[out + c] = p as u8;
                pixels[out + c + 4] = ((p + q + 1) >> 1) as u8;
                pixels[out + c + WIDTH * 4] = ((p + r + 1) >> 1) as u8;
                pixels[out + c + WIDTH * 4 + 4] = ((p + q + r + s + 2) >> 2) as u8;
            }
            out += 8;
        }
    }
}

fn stamp(pixels: &mut [u8], [x, y, left, top]: [usize; 4], u: usize, v: usize, tone: Vec3) {
    let index = ((top + v - y * 2) * WIDTH + left + u - x * 2) * 4;
    for (c, d) in pixels[index..index + 3].iter_mut().zip(tone.to_array()) {
        *c = (f32::from(*c) + d).round() as u8;
    }
}

fn tint(src: &Image, seed: u32) -> Option<Image> {
    let format = TextureFormat::Rgba8UnormSrgb;
    let source = super::source::pixels(src, SIZE, format)?;
    let source = source.as_ref();
    let desc = &src.texture_descriptor;
    let mut size = desc.size;
    size.width = WIDTH as u32;
    size.height = HEIGHT as u32;
    let mut map = Image::new_uninit(size, desc.dimension, format, src.asset_usage);
    map.sampler = src.sampler.clone();
    let pixels = map.data.insert(vec![0; WIDTH * HEIGHT * 4]);
    for row in 0..SIZE {
        let start = row * WIDTH * 4;
        pixels[start..start + SIZE * 4]
            .copy_from_slice(&source[row * SIZE * 4..(row + 1) * SIZE * 4]);
    }
    expand(source, pixels, HEAD);
    expand(source, pixels, HANDS);
    for v in 878..1240 {
        for u in 1630..1958 {
            let tone = variation((u + 1) as f32 * 0.5, (v + 1) as f32 * 0.5, seed);
            stamp(pixels, HEAD, u, v, tone);
        }
    }
    for v in 1696..1890 {
        for u in 1370..1564 {
            // The mirrored island has a 0.61 texel offset horizontally.
            for (x, dv) in [(u, 0.), (2302 - u, 0.52)] {
                let p = (u + 1) as f32 * 0.5 - if u == x { 0. } else { 0.61 };
                let q = (v + 1) as f32 * 0.5 + dv;
                let tone = palm(p, q, seed) + phalanges(p, q, seed);
                stamp(pixels, HANDS, x, v, tone);
            }
        }
    }
    Some(map)
}

// The green channel multiplies the material roughness. Around the
// bridge it was about 0.65, turning 0.54 into a narrow highlight at
// grazing angles. Spread it there, keep the sheen on the cheek, and
// let the centre of the lower lip catch a little of the window.
fn finish(source: &Image) -> Option<Image> {
    let format = TextureFormat::Rgba8Unorm;
    let pixels = super::source::pixels(source, SIZE, format)?;
    let desc = &source.texture_descriptor;
    let mut map = Image::new_uninit(desc.size, desc.dimension, format, source.asset_usage);
    map.sampler = source.sampler.clone();
    let data = map.data.insert(pixels.into_owned());
    for v in 490..569 {
        let x = (v as f32 + 0.5 - CENTER).abs();
        for u in 827..952 {
            let y = u as f32 + 0.5;
            let pos = (v * SIZE + u) * 4 + 1;
            let ridge = window(y, 834., 853., 894., 912.) * (1. - smooth(x, 18.5, 29.));
            let underside = window(y, 890., 897., 902., 908.) * (1. - smooth(x, 9., 16.));
            let lip = falloff(x / 10.6, (y - 940.) / 3.);
            let original = data[pos] as f32;
            let broad = original.max(237. + (original - 166.) * 0.34);
            let gain = (broad - original) * ridge.max(underside);
            data[pos] = (original + gain - 22. * lip).round().clamp(0., 255.) as u8;
        }
    }
    for v in 393..666 {
        let x = (v as f32 + 0.5 - CENTER).abs();
        let edge = 973. - 0.155 * x;
        for u in 950..SIZE {
            let d = u as f32 + 0.5;
            let turn = smooth(d, edge - 12., edge + 8.) * (1. - smooth(x, 104., 136.));
            broaden(data, u, v, turn);
        }
    }
    for v in 845..946 {
        for u in 673..779 {
            let x = u as f32 + 0.5;
            let y = v as f32 + 0.5;
            let line = 936. - 0.018 * (x - 742.).max(0.).powi(2);
            let hand =
                window(x, 674., 690., 766., 778.) * window(y, 847., 859., line - 4., line + 9.);
            broaden(data, u, v, hand);
            broaden(data, 1150 - u, v, hand);
        }
    }
    Some(map)
}

impl PortraitCache {
    pub(in super::super) fn complexion(
        &mut self,
        material: &mut StandardMaterial,
        images: &mut Assets<Image>,
        name: &str,
    ) {
        let (Some(fit), Some(source)) = (super::fit(name), material.base_color_texture.as_ref())
        else {
            return;
        };
        if material.base_color_channel != UvChannel::Uv0
            || material.uv_transform != bevy::math::Affine2::IDENTITY
        {
            return;
        }
        let id = source.id();
        if let Some(ready) = self.filtered.get(&id) {
            material.base_color_texture = Some(ready.clone());
        } else if let Some(map) = images.get(id).and_then(|m| tint(m, fit.count as u32)) {
            let ready = images.add(map);
            self.filtered.insert(id, ready.clone());
            material.base_color_texture = Some(ready);
        } else {
            return;
        }
        material.base_color_channel = UvChannel::Uv1;
        if material.metallic_roughness_channel != UvChannel::Uv0 {
            return;
        }
        let Some(original) = material.metallic_roughness_texture.as_ref().map(Handle::id) else {
            return;
        };
        let shared_ao = material
            .occlusion_texture
            .as_ref()
            .is_some_and(|h| h.id() == original);
        let handle = if let Some(cached) = self.skin_orm.get(&original) {
            cached.clone()
        } else if let Some(ready) = images.get(original).and_then(finish) {
            let handle = images.add(ready);
            self.skin_orm.insert(original, handle.clone());
            handle
        } else {
            return;
        };
        if shared_ao {
            material.occlusion_texture = Some(handle.clone());
        }
        material.metallic_roughness_texture = Some(handle);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn both_nasal_recesses_keep_their_shadow_without_darkening_the_ridge() {
        for side in [-1.0_f32, 1.] {
            let value = |u: f32, v: f32| recess(vec2(u, CENTER + side * v) / SIZE as f32);
            assert!(value(899.18, 7.81) > 0.86 && value(899.4, 8.52) > 0.87);
            assert!(value(899.85, 10.21) > 0.79 && value(899.4, 9.84) > 0.79);
            assert!(value(897.89, 7.46) < 0.5 && value(897.3, 9.) < 0.09);
            assert!(value(892.8, 0.01) == 0. && value(899., 0.) == 0.);
            assert!(value(924.7, 0.) == 0. && value(900., 24.) == 0.);
        }
    }

    #[test]
    fn detail_tiles_keep_source_pixel_centers_and_leave_other_islands_alone() {
        let packed = |point, x, y| {
            Vec2::from_array(color_uv(point, Vec2::new(x, y) / SIZE as f32))
                * Vec2::new(WIDTH as f32, HEIGHT as f32)
        };
        let head = Vec3::new(0., 1.56, 0.);
        let hand = Vec3::new(-0.415, 1.04, 0.);
        let foot = Vec3::new(0.19, 0.07, 0.);
        for (point, x, y, u, v) in [
            (head, 924.5, 529.5, 1592.5, 738.5),
            (hand, 713.5, 881.5, 786.5, 1186.5),
            (Vec3::new(0.415, 1.04, 0.), 438.5, 881.5, 236.5, 1186.5),
            (foot, 372.5, 965.5, 372.5, 965.5),
            (head, 779.5, 977.5, 779.5, 977.5),
            (head, 380.5, 145.5, 380.5, 145.5),
        ] {
            assert!(packed(point, x, y).distance(Vec2::new(u, v)) < 0.001);
        }
    }

    #[test]
    fn local_finish_does_not_repaint_the_cheek_or_change_occlusion() {
        use bevy::asset::RenderAssetUsages;
        use bevy::render::render_resource::{Extent3d, TextureDimension};
        let mut src = Image::new_fill(
            Extent3d {
                width: 1024,
                height: 1024,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &[241, 166, 2, 251],
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::default(),
        );
        let filtered = finish(&src).unwrap();
        let bytes = filtered.data.unwrap();
        let sample = |u: usize, v: usize| bytes[(v * SIZE + u) * 4 + 1];
        assert_eq!(sample(878, 529), 237);
        assert_eq!(sample(872, 513), 237);
        assert_eq!(sample(872, 545), 237);
        assert_eq!(sample(864, 493), 166);
        assert!(sample(940, 529) < 149);
        assert!(sample(992, 529) > 235);
        assert_eq!(sample(754, 862), sample(396, 862));
        assert!(sample(754, 862) > 230);
        assert_eq!(sample(776, 940), 166);
        assert_eq!(sample(763, 837), 166);
        let source = src.data.as_ref().unwrap();
        assert_eq!(source[(529 * SIZE + 878) * 4 + 1], 166);
        for (i, (x, y)) in source
            .chunks_exact(4)
            .zip(bytes.chunks_exact(4))
            .enumerate()
        {
            if x != y {
                let (u, v) = (i % SIZE, i / SIZE);
                let bridge = (827..952).contains(&u) && (490..569).contains(&v);
                let jaw = u >= 950 && (393..666).contains(&v);
                let hand =
                    ((673..779).contains(&u) || (372..478).contains(&u)) && (845..946).contains(&v);
                assert!(bridge || jaw || hand);
                if jaw || hand {
                    assert!(x[1] <= y[1]);
                }
                assert_eq!([x[0], x[2], x[3]], [y[0], y[2], y[3]]);
            }
        }
        src.texture_descriptor.format = TextureFormat::Rgba8UnormSrgb;
        assert!(finish(&src).is_none());
    }

    #[test]
    fn detail_is_baked_once_and_the_original_image_survives() {
        use bevy::asset::RenderAssetUsages;
        use bevy::render::render_resource::{Extent3d, TextureDimension};
        let mut image = Image::new_fill(
            Extent3d {
                width: 1024,
                height: 1024,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &[153, 124, 115, 255],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        let pos = (360 * SIZE + 720) * 4;
        image.data.as_mut().unwrap()[pos] = 193;
        let mut images = Assets::<Image>::default();
        let mut cache = PortraitCache::default();
        let src = images.add(image);
        let original = StandardMaterial {
            base_color_texture: Some(src.clone()),
            ..default()
        };
        let mut actor = original.clone();
        cache.complexion(&mut actor, &mut images, "cc0_portrait_elena_Body");
        let mut other = original;
        cache.complexion(&mut other, &mut images, "cc0_portrait_elena_Body");
        assert_eq!(actor.base_color_channel, UvChannel::Uv1);
        assert_eq!(actor.normal_map_channel, UvChannel::Uv0);
        assert_eq!(actor.base_color_texture, other.base_color_texture);
        let map = images.get(actor.base_color_texture.unwrap().id()).unwrap();
        assert_eq!((map.width(), map.height()), (WIDTH as u32, HEIGHT as u32));
        let data = map.data.as_ref().unwrap();
        assert_eq!(data.len(), WIDTH * HEIGHT * 4);
        let dest = (400 * WIDTH + 1184) * 4;
        assert_eq!(
            (data[dest], data[dest + 4], data[dest + 8]),
            (193, 173, 153)
        );
        assert_eq!(data[(360 * WIDTH + 720) * 4], 193);
        assert_eq!(images.get(src.id()).unwrap().width(), 1024);
        assert_eq!(data[(738 * WIDTH + 1592) * 4 + 3], 255);
        assert_ne!(data[(738 * WIDTH + 1592) * 4 + 1], 124);
    }

    #[test]
    fn lip_islands_keep_the_same_motion_across_the_split() {
        for (x, y, edge) in [
            (924.7, 529.2, 0.),
            (936.9, 529.3, 1.),
            (928.4, 529.2, 0.),
            (933.5, 529.5, 1.),
            (797., 1011.9, 0.),
            (924.8, 1011.9, 0.),
            (860.9, 998.4, 1.),
        ] {
            assert_eq!(lower_lip(Vec2::new(x, y) / 1024.), Some(edge));
        }
        assert_eq!(lower_lip(Vec2::splat(0.2)), None);
    }

    #[test]
    fn finger_crease_and_fingertip_follow_different_parts_of_each_digit() {
        for seed in [11752, 11791, 11842, 11783] {
            for (x, y, a, b, gap, width) in DIGITS {
                let fold = phalanges(x, y, seed);
                let pad = phalanges(x + a * (gap + 3.9), y + b * (gap + 3.9), seed);
                assert!(fold.y < -16. && pad.x > 3.0 && pad.x - pad.y > 7.);
                assert_eq!(
                    phalanges(x - b * width * 1.55, y + a * width * 1.55, seed),
                    Vec3::ZERO
                );
            }
            for (u, v) in [(776., 940.), (763., 837.), (783., 959.), (713., 875.)] {
                assert_eq!(phalanges(u, v, seed), Vec3::ZERO);
            }
        }
    }

    #[test]
    fn palm_detail_stays_on_the_hand_and_tapers_before_the_seam() {
        for (u, v) in [(684., 881.), (731., 887.), (693., 859.), (714., 908.)] {
            assert_eq!(palm(u, v, 11842), Vec3::ZERO);
        }
        for seed in [11842, 11752, 11791, 11783] {
            let crease = palm(716.9 - 0.295 * 11., 883., seed);
            assert!(crease.is_finite() && crease.y < -9.);
        }
    }

    #[test]
    fn features_fade_before_the_uv_island_edge() {
        for seed in [11752, 11791, 11842, 11783] {
            for (x, y) in [(814., 532.), (979., 518.), (899., 438.), (849., 622.)] {
                assert_eq!(variation(x, y, seed), Vec3::ZERO);
            }
            let brow = variation(838.5, 562.5, seed);
            assert!(brow.is_finite() && brow.x < -20.);
            assert_ne!(variation(884., 549., seed), variation(884., 549., seed + 1));
        }
    }
}
