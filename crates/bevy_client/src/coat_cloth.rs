//! Seamless 2/2 twill and rib knit shared by the local cast. Generate
//! normal and value together so the cloth fades into its local dye at distance.
use super::{falloff, smooth};
use bevy::{image::ImageAddressMode, math::Affine2, prelude::*};

const SIDE: usize = 64;

// Each 6-bit dye code selects one of eight families and eight values.
// Keep the repeat textures shared across all the dyes of a single weave.
fn dye(code: u8, families: &[[f32; 3]; 8]) -> [f32; 3] {
    let swatch = families[((code >> 3) & 7) as usize];
    let light = 0.93 + 0.02 * f32::from(code & 7);
    swatch.map(|c| c * light)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Outfit {
    pub(super) cut: Cut,
    pub(super) coat: [f32; 3],
    pub(super) scarf: [f32; 3],
    trousers: [f32; 3],
}

impl Outfit {
    pub(super) fn resident(dna: &sandbox_world::resident_dna::ResidentDNA) -> Self {
        let codes = dna.fabric_palettes;
        Self {
            cut: match dna.wardrobe_slots[5] & 7 {
                1 | 4 | 6 => Cut::Wrap,
                3 | 5 => Cut::Kerchief,
                _ => Cut::Stand,
            },
            coat: dye(
                codes[2],
                &[
                    [0.41, 0.218, 0.252],
                    [0.235, 0.31, 0.39],
                    [0.52, 0.30, 0.196],
                    [0.22, 0.254, 0.273],
                    [0.505, 0.388, 0.235],
                    [0.176, 0.312, 0.303],
                    [0.38, 0.428, 0.347],
                    [0.351, 0.252, 0.208],
                ],
            ),
            scarf: dye(
                codes[5],
                &[
                    [0.14, 0.325, 0.38],
                    [0.606, 0.331, 0.158],
                    [0.527, 0.415, 0.324],
                    [0.42, 0.232, 0.168],
                    [0.259, 0.302, 0.41],
                    [0.36, 0.403, 0.238],
                    [0.548, 0.19, 0.146],
                    [0.395, 0.222, 0.291],
                ],
            ),
            trousers: dye(
                codes[1],
                &[
                    [0.22, 0.196, 0.182],
                    [0.179, 0.202, 0.236],
                    [0.228, 0.224, 0.186],
                    [0.205, 0.196, 0.219],
                    [0.179, 0.183, 0.202],
                    [0.208, 0.246, 0.259],
                    [0.211, 0.234, 0.209],
                    [0.273, 0.22, 0.19],
                ],
            ),
        }
    }
}

impl Default for Outfit {
    fn default() -> Self {
        Self {
            cut: Cut::Stand,
            coat: [0.23, 0.26, 0.325],
            scarf: [0.195, 0.25, 0.29],
            trousers: [0.205, 0.20, 0.215],
        }
    }
}

pub(super) struct Cloth {
    value: Handle<Image>,
    normal: Handle<Image>,
    rib: Handle<Image>,
    rib_normal: Handle<Image>,
}

// A row of intermeshing V-shaped loops. Work on a repeating 8x8 cell,
// with a second phase for the small shadow under each stitch.
fn rib(x: usize, y: usize) -> f32 {
    let u = (x % 8) as f32 - 3.5;
    let v = (y % 8) as f32 - 3.5;
    let gap = u.abs() - (1.83 - 0.28 * v);
    let top = (1. - (0.47 * gap * gap).min(1.)).powi(2);
    let join = (v + 2.4 + u.abs() * 0.22).abs().min(1.);
    top * (0.68 + 0.32 * join)
}

fn map(normal: bool, knit: bool) -> Image {
    let mut bytes = Vec::with_capacity(4 * (SIDE * SIDE * 4 / 3 + 1));
    let mut random = 0x49ca_31e1u32;
    for y in 0..SIDE {
        for x in 0..SIDE {
            if knit {
                let texel = if normal {
                    let nx = rib(x + 7, y) - rib(x + 1, y);
                    let ny = rib(x, y + 7) - rib(x, y + 1);
                    [
                        (128. + 21. * nx).round() as u8,
                        (128. + 21. * ny).round() as u8,
                        254,
                        255,
                    ]
                } else {
                    let lum = (202. + 50. * rib(x, y)).round() as u8;
                    [lum, lum - 1, lum - 2, 255]
                };
                bytes.extend_from_slice(&texel);
                continue;
            }
            // Two picks over, two under. Reverse the twill every eight ends.
            let warp = if x < 32 { x / 4 } else { (63 - x) / 4 };
            let up = (warp + y / 4) % 4 < 2;
            let u = if up { x } else { y };
            let across = [-12_i16, -6, 6, 12][u % 4];
            if normal {
                let slope = (128 + across) as u8;
                let texel = if up {
                    [slope, 128, 254, 255]
                } else {
                    [128, slope, 254, 255]
                };
                bytes.extend_from_slice(&texel);
            } else {
                random = random.wrapping_mul(1664525).wrapping_add(1013904223);
                let fleck = (random >> 28) as i16 - 8;
                let dye =
                    234 + fleck + (if up { 4 } else { -4 }) + (if u % 4 == 0 { -5 } else { 2 });
                bytes.extend_from_slice(&[dye as u8, (dye - 1) as u8, (dye - 3) as u8, 255]);
            }
        }
    }
    crate::shop_surface::opaque_map(
        SIDE as u32,
        SIDE as u32,
        bytes,
        normal,
        ImageAddressMode::Repeat,
    )
}

impl Cloth {
    pub(super) fn new(images: &mut Assets<Image>) -> Self {
        Self {
            value: images.add(map(false, false)),
            normal: images.add(map(true, false)),
            rib: images.add(map(false, true)),
            rib_normal: images.add(map(true, true)),
        }
    }
    pub(super) fn scarf(&self, mat: &mut StandardMaterial, wear: Outfit) {
        let [r, g, b] = wear.scarf;
        mat.base_color = Color::srgb(r, g, b);
        mat.base_color_texture = Some(self.rib.clone());
        mat.normal_map_texture = Some(self.rib_normal.clone());
        mat.reflectance = 0.25;
        mat.uv_transform = Affine2::IDENTITY;
    }

    pub(super) fn apply(&self, mat: &mut StandardMaterial, wear: Outfit, coat: bool) {
        let [r, g, b] = if coat { wear.coat } else { wear.trousers };
        mat.base_color = Color::srgb(r, g, b);
        mat.base_color_texture = Some(self.value.clone());
        mat.normal_map_texture = Some(self.normal.clone());
        mat.metallic_roughness_texture = None;
        mat.occlusion_texture = None;
        mat.metallic = 0.;
        mat.reflectance = 0.29;
        mat.perceptual_roughness = 0.86;
        mat.uv_transform = Affine2::from_scale(Vec2::splat(if coat { 17.0 } else { 19.0 }));
    }
}

// The body meshes use two real jacket patterns. A rigid circle floats
// ahead of the narrow chest and buries the other hem on a deep neckline.
// These profiles come from radial sections of the original jacket in
// bind space. Fold the first and last rings into the coat and neck.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Cut {
    Stand,
    Wrap,
    Kerchief,
}

impl Cut {
    pub(super) fn drape(self, center_z: f32, angle: f32, tuck: f32, t: f32) -> (Vec3, f32) {
        let (s, c) = angle.sin_cos();
        let face = c.max(0.);
        let chest = face * face;
        let side = s * s;
        let tapered = center_z < -0.110;
        let roll = if t == 0. {
            -0.019
        } else if t == 1. {
            -0.023
        } else {
            0.
        };
        let (base, top, fold, loft) = match self {
            Self::Stand => (
                0.009 - 0.022 * chest,
                0.074 - 0.008 * chest,
                0.0016 * (0.5 + 0.5 * (t * 22. + 0.9 * s).sin()),
                0.0036,
            ),
            Self::Wrap => {
                // The two overlapping courses turn down towards one shoulder.
                let seam = t - 0.49 - 0.31 * s * face;
                let edge = falloff((seam - 0.093) / 0.105, 0.) - 0.53 * falloff(seam / 0.068, 0.);
                (
                    -0.024 * chest + 0.012 * s * face + 0.004 * s,
                    0.082 - 0.011 * chest - 0.008 * s,
                    0.0051 * tuck + 0.0071 * edge,
                    0.006,
                )
            }
            Self::Kerchief => {
                // A short cloth point, slightly off-centre, avoids the first button.
                let bib = chest * chest * (1. - 0.58 * (s + 0.21).abs());
                let turn = falloff((t - 0.64 + 0.45 * s * face) / 0.14, 0.);
                (
                    0.005 - 0.012 * chest - 0.057 * bib,
                    0.070 - 0.016 * chest + 0.003 * s,
                    0.002 * tuck + 0.004 * turn,
                    0.0048,
                )
            }
        };
        let y = base + (top - base) * t;
        let low = (-y).max(0.);
        let front = if tapered {
            0.0825
                + (low - 0.009).max(0.) * 0.50
                + 0.010 * smooth(y, 0., 0.036)
                + (0.031 + 0.74 * low) * side
        } else {
            (0.099 - 0.615 * y).max(0.073) + (0.041 + 0.58 * low) * side
        };
        let back = (if tapered {
            0.081 - 0.38 * y
        } else {
            0.069 - 0.31 * y
        }) + 0.071 * side;
        let jacket = if c >= 0. { front } else { back };
        let shoulder = 0.126 - 0.038 * t * t;
        let panel = jacket + (shoulder - jacket) * smooth(side, 0.50, 0.955);
        let inner = if tapered {
            0.068 + 0.015 * face - 0.011 * (-c).max(0.)
        } else {
            0.066 + 0.009 * face - 0.011 * (-c).max(0.)
        };
        let inner = inner + 0.007 * side;
        let neck = smooth(t, 0.38, 1.);
        // The neckline rises over the trapezius. At the side a flat
        // chest-level hem would cut 35–45 mm into the moving shoulder.
        // Fit a smooth lower bound to the two source jacket profiles.
        let shoulder_line = if tapered {
            0.051 - 0.109 * (c + 0.135).powi(2)
        } else {
            0.052 - 0.124 * (c + 0.005).powi(2)
        };
        let delta = shoulder_line - base;
        let lift = 0.5 * (delta + delta.hypot(0.009));
        let rise = lift * (1. - t) + 0.005 * t * smooth(lift, 0.009, 0.037);
        // The stand and kerchief otherwise touch the upper lapel as
        // they taper back to the throat. Leave the turned hem in place.
        let ease = match (self, tapered) {
            (Self::Stand, false) => 0.0054,
            (Self::Stand, true) => 0.00135,
            (Self::Kerchief, false) => 0.0068,
            (Self::Kerchief, true) => 0.005,
            (Self::Wrap, _) => 0.,
        } * smooth(c, 0.61, 0.97)
            * smooth(y, -0.006, 0.028)
            * (1. - smooth(y, 0.045, 0.065));
        let radius = panel + (inner - panel) * neck + roll + loft + fold + ease;
        // The folded-in row must finish inside the shoulder. A flat
        // return leaves part of the neck visible above the sleeve
        // during a reach. Turn down the hidden row at the side only.
        let drop = if t == 0. {
            smooth(side, 0.43, 0.80)
        } else {
            0.
        };
        let radius = radius + 0.013 * drop;
        // On the tall stand, scoop just the upper front under the jaw.
        // Keep the hem where it was sewn and the sides above the sleeve.
        let chin = if tapered && matches!(self, Self::Stand) {
            0.002 * smooth(c, 0.52, 0.95) * smooth(t, 0.30, 0.70)
        } else {
            0.
        };
        let y = y + rise - 0.022 * drop - chin;
        // Soften hem & top-edge shading rolloff so cloth collar transitions read smoothly without dark seam bands.
        let hem_soft = smooth(t, 0.0, 0.08);
        let shade = 0.85 + fold * 26. - 0.11 * smooth(t, 0.78, 1.) - 0.04 * (1. - hem_soft);
        (Vec3::new(s * radius, y, center_z + c * radius), shade)
    }

    pub(super) fn edge(self, row: u32) -> Vec3 {
        let yarn = match self {
            Self::Stand => match row {
                4 | 19 => Vec3::new(1.93, 1.76, 1.47),
                16..=18 => Vec3::splat(0.76),
                _ => Vec3::ONE,
            },
            Self::Wrap => match row {
                2 | 3 => Vec3::new(1.61, 2.60, 2.49),
                5 | 20 => Vec3::new(1.21, 1.62, 1.61),
                _ => Vec3::ONE,
            },
            Self::Kerchief => match row {
                2 | 6 => Vec3::new(2.85, 1.84, 1.68),
                3..=5 => Vec3::new(5.9, 2.36, 1.81),
                8 | 20 => Vec3::splat(0.72),
                _ => Vec3::ONE,
            },
        };
        if matches!(row, 0 | 24) {
            yarn * 0.62
        } else if matches!(row, 1 | 23) {
            yarn * 0.88
        } else {
            yarn
        }
    }
}

#[test]
fn fitted_edges_roll_under_the_chest_and_keep_the_upper_button_visible() {
    // Front intersections in mm at the hem of row one. Measured across
    // the triangles of the four jackets at the corresponding height.
    let jackets = [
        (-0.100, [105., 111., 130.]),
        (-0.100, [106., 112., 132.]),
        (-0.121, [82., 86., 103.]),
        (-0.124, [85., 89., 106.]),
    ];
    for (center, sections) in jackets {
        let mut previous = 0.04;
        for (cut, radial_mm) in [Cut::Stand, Cut::Wrap, Cut::Kerchief]
            .into_iter()
            .zip(sections)
        {
            let sample = |t: f32| {
                cut.drape(center, 0., 0.5 + 0.5 * (13.7 * t + 0.39).sin(), t)
                    .0
            };
            let seam = sample(0.);
            let outside = sample(1. / 24.);
            let coat = center + radial_mm * 0.001;
            assert!(seam.z < coat && (0.001..0.014).contains(&(outside.z - coat)));
            assert!(seam.y > -0.061 && seam.y < previous - 0.009);
            previous = seam.y;
            for i in 0..64 {
                let a = i as f32 * std::f32::consts::TAU / 64.;
                let mut last = -0.2;
                for j in 0..=24 {
                    let (p, value) = cut.drape(center, a, 0.5, j as f32 / 24.);
                    assert!(p.is_finite() && p.y > last && value > 0.);
                    last = p.y;
                }
            }
        }
    }
}

#[test]
fn the_visible_hem_rides_over_both_shoulders_and_returns_to_the_neck() {
    // Jacket top at 128 mm radius, measured in each source family.
    for (center, jacket) in [(-0.100, 0.047), (-0.121, 0.042)] {
        for cut in [Cut::Stand, Cut::Wrap, Cut::Kerchief] {
            for direction in [-1., 1.] {
                let angle = direction * std::f32::consts::FRAC_PI_2;
                let side = |i: f32| cut.drape(center, angle, 0.5, i / 24.).0;
                let outside = side(1.);
                assert!(outside.y > jacket + 0.003 && outside.y < jacket + 0.021);
                assert!(outside.x.abs() > 0.127);
                let folded = side(0.);
                assert!(folded.y < jacket - 0.009 && folded.x.abs() > 0.118);
                assert!(side(23.).y > outside.y + 0.014);
                assert!(side(23.).x.abs() < 0.1);
            }
        }
    }
}

#[test]
fn woven_maps_fade_to_a_flat_opaque_texel() {
    for (normal, knit) in [(false, false), (true, false), (false, true), (true, true)] {
        let image = map(normal, knit);
        assert_eq!(image.texture_descriptor.mip_level_count, 7);
        let data = image.data.expect("generated fabric supplies texels");
        assert_eq!(data.len(), 21844);
        assert!(data.chunks_exact(4).all(|v| v[3] == 255));
        if normal {
            let end = &data[data.len() - 4..];
            assert!(end[0].abs_diff(128) <= 2 && end[1].abs_diff(128) <= 2);
            assert_eq!(&end[2..], &[254, 255]);
        }
    }
}
