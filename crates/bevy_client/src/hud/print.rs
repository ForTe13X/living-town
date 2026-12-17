//! One family of printed marks for wayfinding, conversations and the bag.
//! Each glyph is drawn once, at startup. No string lookup or emoji fallback.
use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

pub(crate) const IVORY: Color = Color::srgb(1., 0.968, 0.888);
pub(crate) const SUN: Color = Color::srgb(1., 0.797, 0.49);
pub(crate) const SEA: Color = Color::srgb(0.66, 0.85, 0.79);
pub(crate) const HAZE: Color = Color::srgb(0.80, 0.84, 0.80);
pub(crate) const DARK: Color = Color::srgb(0.072, 0.123, 0.121);
pub(crate) const RULE: Color = Color::srgba(0.90, 0.82, 0.59, 0.30);

#[derive(Clone, Copy)]
#[repr(usize)]
pub(crate) enum Mark {
    Place,
    Clock,
    Purse,
    Bag,
    Speak,
    Bread,
    Paper,
    Leave,
    Day,
    Pair,
    Heart,
    Union,
    Lock,
    Check,
    Star,
}

#[derive(Resource)]
pub(crate) struct Print {
    serif: Handle<Font>,
    sans: Handle<Font>,
    marks: [Handle<Image>; 15],
}

impl FromWorld for Print {
    fn from_world(world: &mut World) -> Self {
        let (serif, sans) = if let Some(mut assets) = world.get_resource_mut::<Assets<Font>>() {
            (
                assets.add(Font::from_bytes(
                    include_bytes!("type/DejaVuSerif.ttf").to_vec(),
                )),
                assets.add(Font::from_bytes(
                    include_bytes!("type/DejaVuSans.ttf").to_vec(),
                )),
            )
        } else {
            Default::default()
        };
        let marks = if let Some(mut assets) = world.get_resource_mut::<Assets<Image>>() {
            use Mark::*;
            [
                Place, Clock, Purse, Bag, Speak, Bread, Paper, Leave, Day, Pair, Heart, Union,
                Lock, Check, Star,
            ]
            .map(|mark| assets.add(mark.texture()))
        } else {
            Default::default()
        };
        Self { serif, sans, marks }
    }
}

impl Print {
    pub(crate) fn title_font(&self, size: f32) -> TextFont {
        TextFont::from_font_size(size).with_font(self.serif.clone())
    }
    pub(crate) fn font(&self, size: f32) -> TextFont {
        TextFont::from_font_size(size).with_font(self.sans.clone())
    }
    pub(crate) fn title(&self, value: &str, size: f32, color: Color) -> impl Bundle + use<> {
        (Text::new(value), self.title_font(size), TextColor(color))
    }
    pub(crate) fn label(&self, value: &str, size: f32, color: Color) -> impl Bundle + use<> {
        (Text::new(value), self.font(size), TextColor(color))
    }
    pub(crate) fn symbol(&self, kind: Mark) -> &Handle<Image> {
        &self.marks[kind as usize]
    }
    pub(crate) fn mark(&self, kind: Mark, size: f32, color: Color) -> impl Bundle + use<> {
        (
            Node {
                width: px(size),
                height: px(size),
                flex_shrink: 0.,
                ..default()
            },
            ImageNode {
                color,
                ..ImageNode::new(self.marks[kind as usize].clone())
            },
        )
    }
}

pub(crate) fn shadow() -> TextShadow {
    TextShadow {
        offset: Vec2::new(0., 1.4),
        color: Color::srgba(0., 0.012, 0.012, 0.88),
    }
}

pub(crate) fn shade(top: bool) -> BackgroundGradient {
    let a = Color::srgb(0.023, 0.057, 0.06);
    let stops = vec![
        ColorStop::percent(a.with_alpha(0.89), 0.),
        ColorStop::percent(a.with_alpha(0.65), 43.),
        ColorStop::percent(a.with_alpha(0.), 100.),
    ];
    if top {
        LinearGradient::to_bottom(stops)
    } else {
        LinearGradient::to_top(stops)
    }
    .into()
}

pub(crate) fn panel() -> BackgroundGradient {
    LinearGradient::to_bottom_right(vec![
        ColorStop::auto(Color::srgba(0.071, 0.144, 0.143, 0.974)),
        ColorStop::auto(Color::srgba(0.046, 0.092, 0.101, 0.968)),
    ])
    .into()
}

pub(crate) fn rule(color: Color) -> impl Bundle {
    (
        Node {
            height: px(1),
            flex_grow: 1.,
            ..default()
        },
        BackgroundColor(color),
    )
}

impl Mark {
    // Signed distance in a 24-unit drawing grid. Use a narrow, round-ended
    // stroke so the smallest marks survive scaling on fractional DPI screens.
    fn coverage(self, p: Vec2) -> u8 {
        let circle = |x, y, r: f32| (p.distance(Vec2::new(x, y)) - r).abs();
        let path = |points: &[(f32, f32)]| {
            let mut d = f32::MAX;
            for segment in points.windows(2) {
                let a = Vec2::from(segment[0]);
                let v = Vec2::from(segment[1]) - a;
                let t = ((p - a).dot(v) / v.length_squared()).clamp(0., 1.);
                d = d.min(p.distance(a + v * t));
            }
            d
        };
        let d = match self {
            Self::Place => {
                // A compass rose, with a diamond hub.
                let q = (p - Vec2::splat(12.)).abs();
                let (x, y) = (q.x.max(q.y), q.x.min(q.y));
                let edge = Vec2::new(8., -2.75);
                let offset = Vec2::new(x - 2.75, y - 2.75);
                let t = (offset.dot(edge) / edge.length_squared()).clamp(0., 1.);
                let star = (offset - t * edge).length();
                let ring = if y > 1.8 {
                    circle(12., 12., 7.8)
                } else {
                    f32::MAX
                };
                star.min(ring).min(p.distance(Vec2::splat(12.)) - 0.3)
            }
            Self::Clock => circle(12., 12., 9.3)
                .min(path(&[(12., 6.), (12., 12.), (16.5, 14.5)]))
                .min(p.distance(Vec2::splat(12.)) - 0.48),
            Self::Purse => path(&[
                (20., 10.),
                (20., 7.),
                (4., 7.),
                (3., 6.),
                (4., 5.),
                (16., 2.6),
                (17., 6.5),
            ])
            .min(path(&[
                (3., 6.),
                (3., 19.),
                (4., 20.),
                (20., 20.),
                (20., 16.),
            ]))
            .min(path(&[
                (21., 10.5),
                (15., 10.5),
                (13., 12.),
                (13., 14.),
                (15., 15.5),
                (21., 15.5),
                (21., 10.5),
            ]))
            .min(p.distance(Vec2::new(16., 13.))),
            Self::Bag => {
                path(&[(5., 8.), (19., 8.), (20.5, 21.), (3.5, 21.), (5., 8.)]).min(path(&[
                    (8., 10.),
                    (8., 6.),
                    (9., 3.5),
                    (12., 2.6),
                    (15., 3.5),
                    (16., 6.),
                    (16., 10.),
                ]))
            }
            Self::Speak => path(&[
                (3., 5.),
                (5., 3.),
                (19., 3.),
                (21., 5.),
                (21., 15.),
                (19., 17.),
                (12., 17.),
                (6., 21.),
                (6., 17.),
                (5., 17.),
                (3., 15.),
                (3., 5.),
            ])
            .min(path(&[(7., 8.), (17., 8.)]))
            .min(path(&[(7., 12.), (13., 12.)])),
            Self::Bread => {
                let q = p - Vec2::splat(12.);
                let diag = Vec2::new(
                    (q.x - q.y) * std::f32::consts::FRAC_1_SQRT_2,
                    (q.x + q.y) * std::f32::consts::FRAC_1_SQRT_2,
                );
                let end = Vec2::new(diag.x.clamp(-4.7, 4.7), 0.);
                (diag.distance(end) - 5.55)
                    .abs()
                    .min(path(&[(4.9, 11.6), (9.4, 13.)]))
                    .min(path(&[(8.2, 8.2), (12.7, 9.8)]))
                    .min(path(&[(11.6, 4.9), (16.2, 6.5)]))
            }
            Self::Paper => path(&[
                (18., 20.),
                (4., 20.),
                (2.5, 18.),
                (2.5, 4.),
                (17., 4.),
                (17., 18.),
                (18., 20.),
                (20., 20.),
                (21., 18.),
                (21., 8.),
                (17., 8.),
            ])
            .min(path(&[(6., 8.), (13., 8.)]))
            .min(path(&[(6., 12.), (13., 12.)]))
            .min(path(&[(6., 16.), (10., 16.)])),
            Self::Day => {
                let rays = path(&[(2., 14.), (5., 14.)])
                    .min(path(&[(19., 14.), (22., 14.)]))
                    .min(path(&[(5., 6.), (7.4, 8.4)]))
                    .min(path(&[(16.6, 8.4), (19., 6.)]))
                    .min(path(&[(12., 3.), (12., 6.)]));
                let sun = if p.y <= 16.0 {
                    circle(12., 15., 5.5)
                } else {
                    f32::MAX
                };
                sun.min(rays)
                    .min(path(&[(3., 17.), (21., 17.)]))
                    .min(path(&[(7., 21.), (17., 21.)]))
            }
            Self::Pair => circle(9., 7., 3.6)
                .min(path(&[
                    (2., 20.),
                    (2.5, 17.),
                    (4., 15.),
                    (6., 14.),
                    (12., 14.),
                    (14., 15.),
                    (15.5, 17.),
                    (16., 20.),
                ]))
                .min(path(&[
                    (15.5, 4.),
                    (18., 5.),
                    (19., 7.),
                    (18., 9.5),
                    (15.5, 10.7),
                ]))
                .min(path(&[(17., 14.), (19.5, 15.), (21., 17.), (22., 20.)])),
            Self::Heart => {
                // Two arcs with a shared tangent running into the point.
                let q = Vec2::new(12. + (p.x - 12.).abs(), p.y);
                let arc = (q.distance(Vec2::new(16., 9.)) - 5.4).abs();
                if q.y < 5.4 || q.x > 16. + (q.y - 9.) {
                    arc
                } else {
                    let v = Vec2::new(7.82, -7.82);
                    let delta = q - Vec2::new(12., 20.64);
                    (delta - v * (delta.dot(v) / v.length_squared()).clamp(0., 1.)).length()
                }
            }
            Self::Union => circle(8.25, 12., 6.).min(circle(15.75, 12., 6.)),
            Self::Lock => path(&[(5., 10.), (19., 10.), (19., 21.), (5., 21.), (5., 10.)])
                .min(path(&[
                    (8., 10.),
                    (8., 6.),
                    (9., 4.),
                    (11., 3.),
                    (13., 3.),
                    (15., 4.),
                    (16., 6.),
                    (16., 10.),
                ]))
                .min(path(&[(12., 14.), (12., 17.)])),
            Self::Check => path(&[(4., 12.), (10., 18.), (21., 6.)]),
            Self::Star => {
                let a = (p - Vec2::splat(12.)).abs();
                // Four-point compass star, optically heavier on a small row.
                let q = Vec2::new(a.x.max(a.y), a.x.min(a.y));
                let d = (q.x + 2.2 * q.y - 9.8) * 0.414;
                d.max(-1.)
            }
            Self::Leave => path(&[
                (12., 6.),
                (12., 3.),
                (4., 3.),
                (4., 21.),
                (12., 21.),
                (12., 18.),
            ])
            .min(path(&[(9., 12.), (21., 12.)]))
            .min(path(&[(16., 7.), (21., 12.), (16., 17.)])),
        };
        ((0.98 - d) * 525.).clamp(0., 255.) as u8
    }
    fn texture(self) -> Image {
        const SIDE: u32 = 64;
        let mut rgba = Vec::with_capacity((SIDE * SIDE * 4) as usize);
        for y in 0..SIDE {
            for x in 0..SIDE {
                let p = (Vec2::new(x as f32, y as f32) + Vec2::splat(0.5)) * (24. / SIDE as f32);
                rgba.extend_from_slice(&[255, 255, 255, self.coverage(p)]);
            }
        }
        Image::new(
            Extent3d {
                width: SIDE,
                height: SIDE,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            rgba,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        )
    }
}
