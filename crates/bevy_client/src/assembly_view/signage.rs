//! `v26a` Diegetic World Typography & Architectural PBR Signage Pipeline.
//!
//! Renders razor-sharp, high-contrast procedural text textures (`Image` + `StandardMaterial`)
//! directly onto 3D architectural surfaces both **indoors** (brigade kitchen boards, burger menus,
//! backlit cellar headers, hotel concierge plaques, spa placards, room door plates) and **outdoors**
//! (modular town storefront fascias, hanging blade signs, sidewalk menu boards, castle stone crests).
//!
//! - Zero external `.ttf` font files or asset-loading failure modes.
//! - Content-hashed GPU material/mesh cache so repeated town signs share a single texture.
//! - Runs strictly in `PostUpdate` on [`PendingDiegeticSign`] components emitted by `Batch::spawn`,
//!   keeping `Update` schedules 100% free of ambiguities and frozen `v215` worldgen untouched.
#![warn(clippy::unwrap_used)]

#[path = "market_print.rs"]
mod market;
pub use market::Print as MarketPrint;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

/// Architectural surface finish & typographic framing style for a 3D diegetic sign.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum SignStyle {
    /// Slate-charcoal blackboard with chalk dust, warm wooden border & crisp cream/gold chalk text.
    Chalkboard,
    /// Satin antique brass hotel plaque with corner rivets & dark engraved lettering.
    BrushedBrass,
    /// Dressed alpine limestone architectural crest with chiseled dark lettering.
    CarvedStone,
    /// Glossy exterior storefront fascia signboard tinted from `ThemeSpec::palette`.
    EnamelShopfront { bg: [u8; 3], ink: [u8; 3] },
    /// Backlit smoked-walnut cellar & evening marquee header with subtle warm gold emission.
    IlluminatedCellar,
    /// Warm cream printed linen menu card / Expo Pass board with crimson accent bar.
    PrintedCard,
    /// A linocut mounted on a grocery sales wall.
    Market(MarketPrint),
}

/// Declarative 3D sign request queued on a [`super::Batch`] and materialized by [`DiegeticSignagePlugin`].
#[derive(Clone, Debug)]
pub struct DiegeticSign {
    pub position: Vec3,
    pub rotation: Quat,
    pub width_m: f32,
    pub height_m: f32,
    pub style: SignStyle,
    pub lines: Vec<String>,
    pub double_sided: bool,
}

impl DiegeticSign {
    pub fn new<S: Into<String>>(
        position: Vec3,
        rotation: Quat,
        width_m: f32,
        height_m: f32,
        style: SignStyle,
        lines: impl IntoIterator<Item = S>,
    ) -> Self {
        Self {
            position,
            rotation,
            width_m: width_m.max(0.18),
            height_m: height_m.max(0.10),
            style,
            lines: lines.into_iter().map(Into::into).collect(),
            double_sided: false,
        }
    }

    pub fn double_sided(mut self) -> Self {
        self.double_sided = true;
        self
    }

    fn material_key(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.style.hash(&mut h);
        self.lines.hash(&mut h);
        let aspect_q = ((self.width_m / self.height_m.max(0.05)) * 10.0).round() as i32;
        aspect_q.hash(&mut h);
        self.double_sided.hash(&mut h);
        h.finish()
    }

    fn mesh_key(&self) -> (u32, u32) {
        (
            (self.width_m * 100.0).round() as u32,
            (self.height_m * 100.0).round() as u32,
        )
    }
}

#[derive(Component)]
pub(crate) struct PendingDiegeticSign(pub(crate) DiegeticSign);

#[derive(Resource, Default)]
struct SignageCache {
    materials: HashMap<u64, Handle<StandardMaterial>>,
    meshes: HashMap<(u32, u32), Handle<Mesh>>,
}

pub struct DiegeticSignagePlugin;

impl Plugin for DiegeticSignagePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SignageCache>().add_systems(
            PostUpdate,
            // The occupied shop can replace the entire shelf on a chunk
            // change. Flush that replacement before reading its tickets.
            materialize_pending_signs
                .after(super::inhabited::sync)
                .before(bevy::transform::TransformSystems::Propagate),
        );
    }
}

fn materialize_pending_signs(
    mut commands: Commands,
    mut cache: ResMut<SignageCache>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    pending: Query<(Entity, &PendingDiegeticSign)>,
) {
    for (entity, PendingDiegeticSign(sign)) in &pending {
        let mat_key = sign.material_key();
        let mat_handle = if let Some(existing) = cache.materials.get(&mat_key) {
            existing.clone()
        } else {
            let img = rasterize_sign_image(sign);
            let tex = images.add(img);
            let (roughness, metallic, emissive) = match sign.style {
                SignStyle::Market(_) => (0.92, 0.0, LinearRgba::BLACK),
                SignStyle::Chalkboard => (0.86, 0.0, LinearRgba::rgb(0.03, 0.03, 0.025)),
                SignStyle::BrushedBrass => (0.46, 0.16, LinearRgba::BLACK),
                SignStyle::CarvedStone => (0.88, 0.0, LinearRgba::BLACK),
                SignStyle::EnamelShopfront { .. } => (0.48, 0.06, LinearRgba::BLACK),
                SignStyle::IlluminatedCellar => (0.42, 0.06, LinearRgba::rgb(0.32, 0.21, 0.08)),
                SignStyle::PrintedCard => (0.80, 0.0, LinearRgba::rgb(0.04, 0.04, 0.035)),
            };
            let mat = materials.add(StandardMaterial {
                base_color_texture: Some(tex),
                perceptual_roughness: roughness,
                metallic,
                emissive,
                cull_mode: if sign.double_sided {
                    None
                } else {
                    Some(bevy::render::render_resource::Face::Back)
                },
                ..default()
            });
            cache.materials.insert(mat_key, mat.clone());
            mat
        };

        let mesh_key = sign.mesh_key();
        let mesh_handle = if let Some(existing) = cache.meshes.get(&mesh_key) {
            existing.clone()
        } else {
            let m = meshes.add(Rectangle::new(sign.width_m, sign.height_m));
            cache.meshes.insert(mesh_key, m.clone());
            m
        };

        // A separate streaming owner may also retire a parent between
        // preparation and application. The child and its request then
        // cease to exist. Both commands target the same entity generation.
        commands
            .entity(entity)
            .try_remove::<PendingDiegeticSign>()
            .try_insert((
                Mesh3d(mesh_handle),
                MeshMaterial3d(mat_handle),
                Visibility::Inherited,
            ));
    }
}

/// Compact 5x7 crisp uppercase + digit + punctuation bitmap glyph rows (top -> bottom, 5 bits wide).
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110,
        ],
        '$' => [
            0b00100, 0b01111, 0b10100, 0b01110, 0b00101, 0b11110, 0b00100,
        ],
        '&' => [
            0b01100, 0b10010, 0b10100, 0b01000, 0b10101, 0b10010, 0b01101,
        ],
        '-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        '/' => [
            0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
        ],
        ':' => [
            0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000,
        ],
        '.' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100,
        ],
        ',' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000,
        ],
        '!' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100,
        ],
        '\'' => [
            0b00100, 0b00100, 0b01000, 0b00000, 0b00000, 0b00000, 0b00000,
        ],
        '+' => [
            0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000,
        ],
        '%' => [
            0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011,
        ],
        '(' => [
            0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010,
        ],
        ')' => [
            0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000,
        ],
        '|' => [
            0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        _ => [0; 7],
    }
}

fn rasterize_sign_image(sign: &DiegeticSign) -> Image {
    let aspect = (sign.width_m / sign.height_m.max(0.05)).clamp(0.45, 9.0);
    let tex_w: usize = if aspect >= 2.2 { 512 } else { 384 };
    let tex_h: usize = ((tex_w as f32 / aspect).round() as usize).clamp(96, 384);

    let (bg, border, title_ink, body_ink, accent, shadow) = match sign.style {
        SignStyle::Market(plate) => return market::print(plate),
        SignStyle::Chalkboard => (
            [27_u8, 31, 36],
            [98, 66, 38],
            [246, 214, 126],
            [236, 238, 232],
            [218, 168, 76],
            [12, 14, 16],
        ),
        SignStyle::BrushedBrass => (
            [208, 172, 92],
            [62, 42, 16],
            [14, 10, 6],
            [22, 16, 10],
            [86, 58, 22],
            [228, 198, 128],
        ),
        SignStyle::CarvedStone => (
            [196, 188, 172],
            [118, 110, 98],
            [36, 34, 32],
            [56, 52, 48],
            [132, 124, 110],
            [222, 216, 204],
        ),
        SignStyle::EnamelShopfront { bg, ink } => (
            bg,
            ink,
            ink,
            [
                ((ink[0] as u16 * 88 + bg[0] as u16 * 12) / 100) as u8,
                ((ink[1] as u16 * 88 + bg[1] as u16 * 12) / 100) as u8,
                ((ink[2] as u16 * 88 + bg[2] as u16 * 12) / 100) as u8,
            ],
            ink,
            [
                (bg[0] / 2).saturating_sub(8),
                (bg[1] / 2).saturating_sub(8),
                (bg[2] / 2).saturating_sub(8),
            ],
        ),
        SignStyle::IlluminatedCellar => (
            [28, 20, 15],
            [196, 146, 62],
            [255, 216, 128],
            [242, 224, 184],
            [214, 156, 62],
            [12, 8, 6],
        ),
        SignStyle::PrintedCard => (
            [242, 236, 220],
            [52, 44, 38],
            [168, 36, 32],
            [34, 30, 28],
            [168, 36, 32],
            [218, 210, 194],
        ),
    };

    let mut rgba = vec![255_u8; tex_w * tex_h * 4];
    let mut put_px = |x: i32, y: i32, rgb: [u8; 3]| {
        if x < 0 || y < 0 || x >= tex_w as i32 || y >= tex_h as i32 {
            return;
        }
        let idx = (y as usize * tex_w + x as usize) * 4;
        rgba[idx] = rgb[0];
        rgba[idx + 1] = rgb[1];
        rgba[idx + 2] = rgb[2];
        rgba[idx + 3] = 255;
    };

    // Subtle deterministic surface grain (chalk dust / brushed brass / weathered stone).
    for y in 0..tex_h {
        for x in 0..tex_w {
            let n = ((x.wrapping_mul(37) ^ y.wrapping_mul(91) ^ (x + y).wrapping_mul(17)) & 7)
                as i16
                - 3;
            let c = [
                (bg[0] as i16 + n).clamp(0, 255) as u8,
                (bg[1] as i16 + n).clamp(0, 255) as u8,
                (bg[2] as i16 + n).clamp(0, 255) as u8,
            ];
            put_px(x as i32, y as i32, c);
        }
    }

    // Outer frame + inner pinstripe border + brass corner rivets.
    let pad_outer = (tex_h.min(tex_w) / 24).max(4);
    let pad_inner = pad_outer + 5;
    for y in 0..tex_h {
        for x in 0..tex_w {
            let on_outer =
                x < pad_outer || x >= tex_w - pad_outer || y < pad_outer || y >= tex_h - pad_outer;
            let on_inner = !on_outer
                && (x == pad_inner
                    || x == pad_inner + 1
                    || x == tex_w - 1 - pad_inner
                    || x == tex_w - 2 - pad_inner
                    || y == pad_inner
                    || y == pad_inner + 1
                    || y == tex_h - 1 - pad_inner
                    || y == tex_h - 2 - pad_inner)
                && x >= pad_inner
                && x < tex_w - pad_inner
                && y >= pad_inner
                && y < tex_h - pad_inner;
            if on_outer {
                put_px(x as i32, y as i32, border);
            } else if on_inner {
                put_px(x as i32, y as i32, accent);
            }
        }
    }

    if sign.lines.is_empty() {
        return finish_image(tex_w, tex_h, rgba);
    }

    let inner_x0 = (pad_inner + 10) as i32;
    let inner_w = (tex_w as i32 - inner_x0 * 2).max(24);
    let inner_y0 = (pad_inner + 10) as i32;
    let inner_h = (tex_h as i32 - inner_y0 * 2).max(24);

    let line_count = sign.lines.len();
    let max_chars = sign
        .lines
        .iter()
        .map(|l| l.chars().count().max(1))
        .max()
        .unwrap_or(1) as i32;

    // Fit crisp integer pixel scale to both width and vertical budget.
    let base_scale_w = (inner_w / (max_chars * 6)).max(1);
    let total_units_h = if line_count == 1 {
        11
    } else {
        13 + (line_count as i32 - 1) * 10
    };
    let base_scale_h = (inner_h / total_units_h).max(1);
    let body_scale = base_scale_w.min(base_scale_h).clamp(1, 5);
    let title_scale = if line_count >= 2 {
        let t_chars = sign.lines[0].chars().count().max(1) as i32;
        let max_t_w = (inner_w / (t_chars * 6)).max(1);
        (body_scale + 1).min(max_t_w).clamp(1, 6)
    } else {
        body_scale
    };

    let line_gap = (body_scale * 3).max(4);
    let mut total_h = 0_i32;
    for (idx, _) in sign.lines.iter().enumerate() {
        let sc = if idx == 0 { title_scale } else { body_scale };
        total_h += sc * 7;
        if idx + 1 < line_count {
            total_h += if idx == 0 { line_gap + 6 } else { line_gap };
        }
    }

    let mut cursor_y = inner_y0 + ((inner_h - total_h) / 2).max(0);
    for (idx, line) in sign.lines.iter().enumerate() {
        let sc = if idx == 0 { title_scale } else { body_scale };
        let ink = if idx == 0 { title_ink } else { body_ink };
        let chars: Vec<char> = line.chars().collect();
        let text_w = (chars.len() as i32 * 6 - 1).max(0) * sc;
        let start_x = inner_x0 + ((inner_w - text_w) / 2).max(0);

        for (ci, &ch) in chars.iter().enumerate() {
            let rows = glyph_5x7(ch);
            let gx0 = start_x + ci as i32 * 6 * sc;
            for (ry, &bits) in rows.iter().enumerate() {
                for rx in 0..5 {
                    if ((bits >> (4 - rx)) & 1) != 0 {
                        for dy in 0..sc {
                            for dx in 0..sc {
                                let px = gx0 + rx * sc + dx;
                                let py = cursor_y + ry as i32 * sc + dy;
                                put_px(px + 1, py + 1, shadow);
                            }
                        }
                    }
                }
            }
            for (ry, &bits) in rows.iter().enumerate() {
                for rx in 0..5 {
                    if ((bits >> (4 - rx)) & 1) != 0 {
                        for dy in 0..sc {
                            for dx in 0..sc {
                                let px = gx0 + rx * sc + dx;
                                let py = cursor_y + ry as i32 * sc + dy;
                                put_px(px, py, ink);
                                // Bold 1px horizontal reinforcement so brass & exterior signage stay crisp at 10m!
                                if sc >= 2 {
                                    put_px(px + 1, py, ink);
                                }
                            }
                        }
                    }
                }
            }
        }

        cursor_y += sc * 7;
        if idx == 0 && line_count >= 2 {
            // Ornamental hairline divider below sign headline!
            let rule_y = cursor_y + (line_gap / 2) + 2;
            let rule_x0 = inner_x0 + inner_w / 8;
            let rule_x1 = inner_x0 + inner_w - inner_w / 8;
            for rx in rule_x0..rule_x1 {
                put_px(rx, rule_y, accent);
                put_px(rx, rule_y + 1, accent);
            }
            cursor_y += line_gap + 6;
        } else {
            cursor_y += line_gap;
        }
    }

    finish_image(tex_w, tex_h, rgba)
}

fn finish_image(w: usize, h: usize, rgba: Vec<u8>) -> Image {
    let mut img = Image::new(
        Extent3d {
            width: w as u32,
            height: h as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    img
}

#[cfg(test)]
mod shelf_ticket_tests {
    use super::*;

    #[test]
    fn the_two_wall_prints_share_a_frame_but_keep_their_own_bounded_map() {
        let make = |plate| {
            DiegeticSign::new(
                Vec3::ZERO,
                Quat::IDENTITY,
                0.585,
                0.78,
                SignStyle::Market(plate),
                std::iter::empty::<String>(),
            )
        };
        let orchard = make(MarketPrint::Orchard);
        let grain = make(MarketPrint::Harvest);
        assert_ne!(orchard.material_key(), grain.material_key());
        assert_eq!(orchard.mesh_key(), grain.mesh_key());
        let a = rasterize_sign_image(&orchard);
        let b = rasterize_sign_image(&grain);
        assert!(a.data != b.data);
        for image in [a, b] {
            assert_eq!(image.texture_descriptor.mip_level_count, 7);
            let Some(data) = image.data else {
                panic!("missing plate")
            };
            assert!(data.len() < 263_000);
            assert!(data.chunks_exact(4).all(|rgba| rgba[3] == 255));
            let dark = data.chunks_exact(4).filter(|px| px[0] < 75).count();
            let light = data.chunks_exact(4).filter(|px| px[0] > 207).count();
            assert!(dark > 5_000 && light > 8_000);
        }
    }

    #[test]
    fn retiring_a_shelf_between_query_and_flush_keeps_only_the_live_ticket() {
        let mut world = World::new();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Assets<StandardMaterial>>();
        world.init_resource::<SignageCache>();
        let shelf = world.spawn_empty().id();
        let next = world.spawn_empty().id();
        let ticket = || {
            PendingDiegeticSign(DiegeticSign::new(
                Vec3::ZERO,
                Quat::IDENTITY,
                0.608,
                0.074,
                SignStyle::PrintedCard,
                ["GROCERY"],
            ))
        };
        let old = world.spawn((ChildOf(shelf), ticket())).id();
        let live = world.spawn((ChildOf(next), ticket())).id();

        // Model an independently streamed parent. Both commands see the
        // sign, then parent retirement is flushed before the queued mesh.
        let mut schedule = Schedule::default();
        let retire = move |mut commands: Commands| {
            commands.entity(shelf).despawn();
        };
        schedule.add_systems((retire, materialize_pending_signs).chain_ignore_deferred());
        schedule.run(&mut world);

        assert!(world.get_entity(old).is_err());
        assert!(world.get::<PendingDiegeticSign>(live).is_none());
        assert!(world.get::<Mesh3d>(live).is_some());
        assert!(
            world
                .get::<MeshMaterial3d<StandardMaterial>>(live)
                .is_some()
        );
        assert_eq!(world.get::<ChildOf>(live).map(ChildOf::parent), Some(next));
        let cache = world.resource::<SignageCache>();
        assert_eq!((cache.meshes.len(), cache.materials.len()), (1, 1));
    }
}
