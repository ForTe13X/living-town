//! Garment landmarks follow the sewn panel. UV0 stays at textile scale
//! for normals, roughness and occlusion. UV1 carries both garment faces in
//! metres, so a zipper has the same size on both rigs and moves with
//! the cloth. All colours and builds share the same mip chains.
use super::{
    ImageAddressMode, MipFilterKind, TextureFormat, build_mipmapped_rgba8_image,
    fabric_weave_for_garment_slot, tex_hash_2d,
};
use bevy::{
    mesh::{UvChannel, VertexAttributeValues},
    prelude::*,
};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Panel {
    Weather,
    Shirt,
    Lapel,
    Henley,
    Scrubs,
    FieldBoot,
    Slacks,
    Work,
}

#[derive(Clone)]
pub(crate) struct Panels([Handle<Image>; 8]);

impl Panels {
    pub fn load(images: &mut Assets<Image>) -> Self {
        use Panel::*;
        Self(
            [
                Weather, Shirt, Lapel, Henley, Scrubs, FieldBoot, Slacks, Work,
            ]
            .map(|p| images.add(p.texture())),
        )
    }

    pub fn dress(&self, panel: Panel, material: &mut StandardMaterial) {
        material.base_color_texture = Some(self.0[panel as usize].clone());
        material.base_color_channel = UvChannel::Uv1;
    }
}

/// Around each hip the belt runs from the middle of the back to
/// the buckle. Fold on the two centre lines and keep height continuous,
/// even when a coarse triangle spans the entire side seam.
fn coordinate([x, y, z]: [f32; 3], panel: Panel) -> Vec2 {
    if matches!(panel, Panel::Work | Panel::Slacks) {
        // Rest waist is an ellipse centred 18 mm ahead of the rig axis.
        let angle = (z - 0.018).atan2(0.75 * x.abs());
        return Vec2::new(
            0.5 + angle / std::f32::consts::PI,
            ((y - 0.76) / 0.32).clamp(0., 1.),
        );
    }
    // A jacket changes panels at the sides. Move the seam into the
    // blank outer margins so sleeve triangles cannot pull a zip across it.
    let along = (x.abs() + 2. * (0.064 - z.abs()).max(0.)).min(0.196) * x.signum();
    let v = if z < 0. {
        (y - 1.20).clamp(0.005, 0.295)
    } else if matches!(panel, Panel::Lapel | Panel::Weather) {
        0.3 + 0.7 * (y - 0.50).clamp(0.005, 0.995)
    } else {
        (y - 0.50).clamp(0.305, 0.995)
    };
    Vec2::new(0.5 + along / 0.4, v)
}

// The shin moves towards the centreline with height. Put the heel and
// the toe cap below the tongue so no second set of ties appears there.
fn boot([x, y, z]: [f32; 3]) -> Vec2 {
    let along = x.abs() - 0.136 + 0.008 * ((y - 0.08) / 0.22).clamp(0., 1.);
    let tongue = if z < 0.031 {
        0.
    } else {
        (y + 0.04 - 0.84 * (z - 0.092).max(0.)).max(0.)
    };
    Vec2::new(0.5 + along / 0.18, tongue / 0.48)
}

fn laces(x: f32, y: f32) -> f32 {
    let ax = x.abs();
    let field = fade(panel(x, y - 0.126, 0.031, 0.077), 0.005);
    let mut tone =
        1. - field * (0.19 + 0.24 * stripe(ax - 0.028, 0.0016) + 0.24 * stripe(ax - 0.017, 0.002));
    let offset = y - 0.063;
    let row = offset.rem_euclid(0.020);
    let eyelet = Vec2::new(ax - 0.021, row.min(0.020 - row)).length();
    tone -= field * (0.52 * fade(eyelet - 0.0045, 0.002) - 0.20 * stripe(eyelet - 0.004, 0.0009));
    // Two cords cross between every adjacent pair of eyelets.
    let cord = stripe((row - 0.010).abs() - ax * 0.010 / 0.021, 0.0021)
        * fade(ax - 0.021, 0.002)
        * fade((offset - 0.060).abs() - 0.060, 0.003);
    tone + (1.17 - tone) * cord
}

fn fade(d: f32, width: f32) -> f32 {
    let x = (0.5 - d / width).clamp(0., 1.);
    x * x * (3. - 2. * x)
}

fn stripe(d: f32, radius: f32) -> f32 {
    fade(d.abs() - radius, 0.0035)
}

fn panel(x: f32, y: f32, w: f32, h: f32) -> f32 {
    let d = Vec2::new(x.abs() - w, y.abs() - h);
    d.max_element().min(0.) + d.max(Vec2::ZERO).length()
}

// Recess with a turned, topstitched lip. The darker edge is on
// the underside so the two halves of a slanted pocket stay paired.
fn welt(depth: f32, along: f32, length: f32) -> f32 {
    let coverage = fade(along.abs() - length, 0.008);
    1. + coverage
        * (-0.54 * stripe(depth, 0.005) + 0.105 * stripe(depth - 0.009, 0.003)
            - 0.20 * stripe(depth + 0.011, 0.002)
            - 0.11 * stripe(depth - 0.015, 0.0018))
}

fn snap(x: f32, y: f32) -> f32 {
    let r = x.hypot(y);
    1. - 0.60 * stripe(r - 0.008, 0.0022) - 0.31 * fade(r - 0.006, 0.002)
        + 0.30 * stripe((x + 0.0015).hypot(y - 0.003), 0.002)
}

fn patch(x: f32, y: f32, flap: bool) -> f32 {
    let bottom = (y.abs() - 0.058).max(x.abs() - 0.044);
    let seam = bottom.max(x.abs() + (-y).max(0.) - 0.087);
    let mut tone = 1. - 0.18 * stripe(seam, 0.0018) - 0.06 * fade(seam, 0.003);
    tone *= welt(y - 0.049, x, 0.043);
    if flap {
        let edge = y - 0.020 - x.abs() * 0.38;
        tone *= welt(edge, x, 0.044) * snap(x, y - 0.033);
    }
    tone
}

// Topstitch sits on the raised edge of a turned seam. The shadow
// underneath is broader, so the fold survives the first two mip levels.
fn fell(d: f32) -> f32 {
    1. - 0.29 * stripe(d, 0.0027) + 0.105 * stripe(d - 0.005, 0.0026)
        - 0.11 * stripe(d - 0.009, 0.0018)
        - 0.07 * stripe(d + 0.005, 0.006)
}

fn back(panel: Panel, x: f32, y: f32) -> f32 {
    let a = x.abs();
    // The collar stand sits around the base of the neck. Its shadow
    // falls on the upper edge of the facing.
    let neck = y - 1.424 - (a * 1.35).powi(2);
    let mut tone =
        1. + fade(a - 0.096, 0.035) * (fell(neck) - 1. - 0.095 * stripe(neck - 0.014, 0.014));
    match panel {
        Panel::Shirt | Panel::Weather => {
            let shell = panel == Panel::Weather;
            let join = if shell {
                y - 1.333 + 0.22 * a
            } else {
                y - 1.313 - 0.14 * a
            };
            tone *= fell(join);
            if shell {
                tone *= 1. - 0.15 * stripe(join + 0.014, 0.009);
            } else {
                // Box pleat opens below the yoke. Hand tacks stop the
                // two folds from extending into the shoulder facing.
                let dart = a - 0.019 + join * 0.055;
                let pressed = fade(join + 0.004, 0.012);
                tone *= 1.
                    + pressed
                        * (-0.26 * stripe(dart, 0.003) - 0.11 * stripe(dart - 0.006, 0.008)
                            + 0.10 * stripe(dart + 0.005, 0.004));
                tone *= 1. - 0.28 * stripe(join + 0.012, 0.002) * stripe(dart, 0.007);
            }
        }
        Panel::Lapel => {
            tone *= 1. - 0.16 * stripe(x, 0.0025) + 0.067 * stripe(x - 0.004, 0.003);
            tone *= 1. - 0.12 * stripe(neck + 0.027, 0.004) * fade(a - 0.090, 0.031);
        }
        Panel::Henley | Panel::Scrubs => {
            tone *= 1. - 0.21 * stripe(neck + 0.013, 0.0035) * fade(a - 0.102, 0.04);
        }
        _ => {}
    }
    1. + (tone - 1.) * fade(a - 0.131, 0.050) * fade(1.229 - y, 0.040) * fade(y - 1.477, 0.026)
}

// A belt sits in the waistband under the shirt hem. Work trousers have
// folded patch pockets. Slacks get a narrower welt and a single button.
fn trousers(x: f32, v: f32, work: bool) -> f32 {
    let y = 0.76 + v * 0.32;
    let back = x < 0.;
    let a = (0.20 - x.abs()) * 1.10;
    let waist = y - 0.985 + 0.007 * (a / 0.22).powi(2);
    let mut tone = fell(waist + 0.013) * fell(0.024 - waist);
    let belt = (waist - 0.004).abs() - 0.015;
    tone *= 1. - 0.34 * fade(belt, 0.005) + 0.12 * stripe(belt + 0.004, 0.002);
    let tab = if back {
        (a - 0.133).abs().min(a)
    } else {
        (a - 0.094).abs()
    };
    let loop_edge = panel(tab, waist - 0.005, 0.009, 0.026);
    tone *=
        1. + 0.43 * fade(loop_edge, 0.005) * fade(belt, 0.005) - 0.22 * stripe(loop_edge, 0.0028);
    let side = x.abs() * 1.10;
    tone *= 1. + (fell(side - 0.005) - 1.) * fade(waist + 0.023, 0.012);
    if back {
        let u = a - 0.094;
        let d = y - 0.888 + 0.12 * u;
        if work {
            let bottom = -d - 0.065 + 0.36 * u.abs();
            let shape = bottom.max(u.abs() - 0.051).max(d - 0.057);
            tone *= 1.
                - 0.25 * stripe(shape, 0.0028)
                - 0.105 * stripe(shape + 0.007, 0.0019)
                - 0.056 * fade(shape + 0.004, 0.007)
                + 0.093 * stripe(shape + 0.004, 0.0024);
            tone *= welt(d - 0.056, u, 0.052);
            tone *= 1. + (fell(y - 0.949 - 0.10 * a) - 1.) * fade(a - 0.174, 0.030);
        } else {
            tone *= welt(d - 0.041, u, 0.057) * snap(u, d - 0.024);
        }
    } else {
        let buckle = panel(a, waist - 0.004, 0.027, 0.017);
        tone *= 1. - 0.23 * fade(buckle, 0.004) + 0.49 * stripe(buckle, 0.0037);
        tone *= welt(
            0.82 * (a - 0.119) - 0.57 * (y - 0.907),
            0.82 * (y - 0.907) + 0.57 * (a - 0.119),
            0.063,
        );
        let fly = (a - 0.012).abs().max(y - 0.969).max(0.852 - y);
        tone *= 1. - 0.21 * stripe(fly, 0.0025);
    }
    1. + (tone - 1.) * fade(0.823 - y, 0.033) * fade(y - 1.035, 0.020)
}

impl Panel {
    pub fn for_slot(index: usize) -> Option<Self> {
        Some(match index {
            2 | 3 | 11 | 27 => Self::Shirt,
            7 | 9 => Self::Henley,
            8 => Self::Scrubs,
            12 | 15 | 19 => Self::Slacks,
            14 | 17 | 18 | 20 | 23 => Self::Work,
            24 | 25 | 26 | 28 | 29 | 32 | 35 => Self::Lapel,
            30 | 31 | 33 => Self::Weather,
            88 | 99 => Self::FieldBoot,
            _ => return None,
        })
    }
    pub fn bind(self, index: usize, cloth: &mut Mesh) {
        let Some(VertexAttributeValues::Float32x3(rest)) =
            cloth.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return;
        };
        if self == Self::FieldBoot {
            let uv: Vec<_> = rest.iter().map(|&p| boot(p).to_array()).collect();
            cloth.insert_attribute(Mesh::ATTRIBUTE_UV_1, uv);
            return;
        }
        // StandardMaterial transforms both UV sets by the weave repeat.
        let repeat = fabric_weave_for_garment_slot(index).repetitions();
        let uv: Vec<_> = rest
            .iter()
            .map(|&p| (coordinate(p, self) / repeat).to_array())
            .collect();
        cloth.insert_attribute(Mesh::ATTRIBUTE_UV_1, uv);
    }

    pub fn tint(self, index: usize, raw: &Mesh, cloth: &mut Mesh) {
        if self != Self::Weather {
            return;
        }
        let Some(VertexAttributeValues::Float32x3(rest)) = raw.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            return;
        };
        if let Some(VertexAttributeValues::Float32x4(colors)) =
            cloth.attribute_mut(Mesh::ATTRIBUTE_COLOR)
        {
            for ([r, g, b, _], &[x, y, _]) in colors.iter_mut().zip(rest) {
                // A reinforced shoulder yoke continues around the back and
                // over the sleeve. Preserve the lighting already on it.
                let shoulder = fade(1.32 - y - 0.22 * x.abs().min(0.24), 0.045);
                let cuff = fade(0.487 - x.abs(), 0.034);
                let hem = fade(y - 0.85, 0.052) * if index == 30 { 0. } else { 1. };
                let trim = shoulder.max(cuff).max(hem);
                *r *= 1. - 0.54 * trim;
                *g *= 1. - 0.39 * trim;
                *b *= 1. - 0.18 * trim;
            }
        }
    }

    fn pigment(self, x: f32, v: f32) -> f32 {
        let y = if matches!(self, Self::Lapel | Self::Weather) {
            0.50 + (v - 0.3) / 0.7
        } else {
            0.50 + v
        };
        let ax = x.abs();
        let mut cloth = 1.;
        match self {
            Self::FieldBoot => return laces(x * 0.45, v * 0.48 - 0.04),
            Self::Work | Self::Slacks => return trousers(x, v, self == Self::Work),
            _ if v < 0.3 => return back(self, x, 1.20 + v),
            Self::Weather => {
                // Storm flap, zipper tape, teeth and stitched edges.
                cloth *= 1.
                    - 0.12 * stripe(x, 0.021)
                    - 0.47 * stripe(x, 0.006)
                    - 0.18 * stripe(ax - 0.022, 0.0018)
                    + 0.10 * stripe(ax - 0.018, 0.002);
                cloth += 0.19 * stripe(x, 0.0026) * stripe((y % 0.012) - 0.006, 0.004);
                let pull = panel(x - 0.007, y - 1.366, 0.007, 0.022);
                cloth *= 1. - 0.32 * fade(pull, 0.003) + 0.50 * stripe(pull, 0.0018);
                // Paired hand openings and a single map pocket.
                let u = ax - 0.101;
                let v = y - 1.013;
                cloth *= welt(u * 0.882 + v * 0.471, v * 0.882 - u * 0.471, 0.085);
                cloth *= welt(y - 1.234 - 0.14 * (x - 0.084), x - 0.084, 0.047);
                let tab = panel(x - 0.119, y - 1.216, 0.009, 0.017);
                cloth *= 1. - 0.50 * fade(tab, 0.003) + 0.19 * stripe(tab + 0.004, 0.002);
                let join = y - 1.320 + 0.22 * ax;
                cloth *= 1.
                    + fade(0.024 - ax, 0.004)
                        * (-0.27 * stripe(join, 0.002) + 0.08 * stripe(join + 0.007, 0.002));
            }
            Self::Shirt | Self::Henley => {
                let end = if self == Self::Shirt { 0.87 } else { 1.242 };
                if y > end {
                    cloth *=
                        1. - 0.14 * stripe(ax - 0.016, 0.0018) - 0.07 * stripe(x + 0.021, 0.0025);
                    cloth *= snap(x, (y - 1.30 + 0.044).rem_euclid(0.088) - 0.044);
                }
                if self == Self::Shirt {
                    cloth *= patch(x - 0.081, y - 1.238, true);
                } else {
                    cloth *= 1. - 0.18 * stripe(panel(x, y - 1.247, 0.016, 0.005), 0.0018);
                }
            }
            Self::Lapel => {
                let neck = 0.39 * (y - 1.182) - ax;
                let lapel = neck + 0.053;
                if y > 1.178 {
                    cloth *= 1.
                        - 0.57 * fade(-neck, 0.006)
                        - 0.13 * fade(-lapel, 0.007)
                        - 0.14 * stripe(lapel, 0.003)
                        + 0.08 * stripe(lapel - 0.007, 0.003);
                } else {
                    cloth *= 1. - 0.29 * stripe(x + 0.018, 0.003);
                    cloth *= snap(0.75 * x, (y - 1.145 + 0.052).rem_euclid(0.104) - 0.052);
                }
                cloth *= welt(y - 1.014 + 0.11 * (ax - 0.09), ax - 0.09, 0.055);
            }
            Self::Scrubs => {
                let v = y - 1.317 - 1.75 * ax;
                cloth *= 1. - 0.50 * fade(-v, 0.009) - 0.26 * stripe(v + 0.012, 0.013);
                cloth *= patch(x - 0.084, y - 1.235, false);
            }
        }
        1. + (cloth - 1.) * fade(ax - 0.155, 0.04) * fade(0.55 - y, 0.04)
    }

    fn texture(self) -> Image {
        let n = super::CHARACTER_PROCEDURAL_PBR_RES;
        let mut data = Vec::with_capacity((n * n * 4) as usize);
        for j in 0..n {
            let v = (j as f32 + 0.5) / n as f32;
            for i in 0..n {
                let x = 0.40 * ((i as f32 + 0.5) / n as f32 - 0.5);
                let grain = tex_hash_2d(i as i32, j as i32, n as i32, n as i32, 77);
                let tone = self.pigment(x, v) * (0.863 + 0.046 * grain);
                let channel = (tone.clamp(0.12, 1.) * 255.).round() as u8;
                data.extend([channel, channel, channel, 255]);
            }
        }
        build_mipmapped_rgba8_image(
            n,
            data,
            TextureFormat::Rgba8UnormSrgb,
            ImageAddressMode::ClampToEdge,
            MipFilterKind::Color,
        )
    }
}
