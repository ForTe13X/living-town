//! A matched pair of two linocuts. Each plate is drawn
//! once on first use and shares the prop sampler and signage cache.
//! They describe what the shop is for. Only the shelf labels say what
//! is in stock today.
use super::{Image, ImageAddressMode, glyph_5x7};
use bevy::prelude::{Vec2, vec2};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Print {
    Orchard,
    Harvest,
}

const WIDTH: usize = 192;
const HEIGHT: usize = 256;
type Ink = [u8; 3];
const PAPER: Ink = [235, 213, 162];
const DARK: Ink = [28, 61, 61];
const LEAF: Ink = [75, 118, 99];
const TEAL: Ink = [118, 157, 136];
const GOLD: Ink = [222, 157, 66];
const RUST: Ink = [178, 69, 42];

struct Block(Vec<Ink>);

impl Block {
    fn band(&mut self, x: usize, y: usize, w: usize, h: usize, ink: Ink) {
        for row in self.0.chunks_exact_mut(WIDTH).skip(y).take(h) {
            row[x..x + w].fill(ink);
        }
    }

    // Half-open scan lines keep a shared edge free of slivers.
    fn cut(&mut self, points: &[Vec2], ink: Ink) {
        let Some(&tail) = points.last() else { return };
        let mut a = tail;
        let (mut top, mut bottom) = (a.y, a.y);
        for b in points {
            top = top.min(b.y);
            bottom = bottom.max(b.y)
        }
        let mut crossings = Vec::with_capacity(8);
        for row in (top.floor() as usize).max(12)..(bottom.ceil() as usize).min(HEIGHT - 36) {
            let y = row as f32 + 0.5;
            crossings.clear();
            for &b in points {
                if (a.y <= y) != (b.y <= y) {
                    let x = a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y);
                    crossings.push((x.round() as usize).clamp(12, WIDTH - 12));
                }
                a = b;
            }
            crossings.sort_unstable();
            for span in crossings.chunks_exact(2) {
                self.band(span[0], row, span[1] - span[0], 1, ink);
            }
        }
    }

    fn shape(&mut self, p: &[[i16; 2]], ink: Ink) {
        let points: Vec<_> = p
            .iter()
            .map(|&[x, y]| vec2(f32::from(x), f32::from(y)))
            .collect();
        self.cut(&points, ink);
    }

    fn disc(&mut self, x: f32, y: f32, w: f32, h: f32, ink: Ink) {
        let points: [_; 48] = std::array::from_fn(|i| {
            let (s, c) = (i as f32 * std::f32::consts::TAU / 48.).sin_cos();
            vec2(x + w * c, y + h * s)
        });
        self.cut(&points, ink);
    }

    fn blade(&mut self, at: Vec2, to: Vec2, w: f32, ink: Ink) {
        let cross = (to - at).perp().normalize_or_zero() * w;
        self.cut(
            &[
                at,
                at.lerp(to, 0.19) + cross * 0.67,
                at.lerp(to, 0.43) + cross,
                at.lerp(to, 0.82) + cross * 0.59,
                to,
                at.lerp(to, 0.6) - cross * 0.49,
                at.lerp(to, 0.22) - cross * 0.55,
            ],
            ink,
        );
    }

    fn orchard(&mut self) {
        self.band(12, 12, 168, 208, DARK);
        self.disc(137., 59., 29., 29., PAPER);
        self.shape(
            &[
                [10, 160],
                [83, 123],
                [122, 113],
                [161, 117],
                [188, 129],
                [188, 221],
                [10, 221],
            ],
            TEAL,
        );
        self.shape(
            &[
                [10, 143],
                [52, 153],
                [89, 174],
                [188, 141],
                [188, 221],
                [10, 221],
            ],
            LEAF,
        );
        self.shape(
            &[[10, 201], [133, 167], [188, 159], [188, 221], [10, 221]],
            DARK,
        );
        // A twig under load with two long leaves and a younger shoot.
        self.shape(
            &[
                [5, 20],
                [46, 35],
                [82, 60],
                [121, 89],
                [163, 107],
                [181, 110],
                [194, 106],
                [194, 110],
                [161, 111],
                [117, 94],
                [76, 68],
                [40, 44],
                [6, 37],
            ],
            RUST,
        );
        for (x, y, u, v, w, ink) in [
            (52., 44., 98., 15., 12., LEAF),
            (64., 55., 17., 74., 14., TEAL),
            (101., 78., 74., 32., 8., GOLD),
            (120., 90., 155., 78., 7., LEAF),
            (151., 104., 184., 67., 10., TEAL),
            (133., 99., 93., 139., 12., LEAF),
            (35., 46., 23., 97., 8., LEAF),
        ] {
            let root = vec2(x, y);
            let tip = vec2(u, v);
            self.blade(root, tip, w, ink);
            self.blade(root, root.lerp(tip, 0.82), 1.25, DARK);
        }
        for (x, y, s, fruit) in [(60., 136., 1.03, GOLD), (137., 164., 0.82, RUST)] {
            let p = vec2(x, y);
            self.blade(p - vec2(3., 36.) * s, p - vec2(-3., 78.) * s, 3., PAPER);
            let path = [
                (-6., -53.),
                (-15., -44.),
                (-19., -24.),
                (-35., -5.),
                (-40., 11.),
                (-39., 26.),
                (-33., 37.),
                (-23., 45.),
                (-7., 48.),
                (8., 47.),
                (24., 41.),
                (35., 31.),
                (41., 14.),
                (38., 1.),
                (27., -18.),
                (18., -27.),
                (12., -45.),
                (7., -51.),
            ];
            self.cut(&path.map(|(a, b)| p + vec2(a, b) * s), fruit);
            self.cut(
                &[
                    (15., -34.),
                    (14., -17.),
                    (24., 3.),
                    (21., 21.),
                    (12., 31.),
                    (-8., 43.),
                    (-22., 44.),
                    (-7., 48.),
                    (8., 47.),
                    (24., 41.),
                    (35., 31.),
                    (41., 14.),
                    (38., 1.),
                    (27., -18.),
                    (18., -27.),
                ]
                .map(|(a, b)| p + vec2(a, b) * s),
                if fruit == GOLD { RUST } else { [126, 46, 33] },
            );
            self.blade(
                p + vec2(-30., 9.) * s,
                p - vec2(17., 21.) * s,
                3.3 * s,
                PAPER,
            );
            self.blade(
                p + vec2(-22., 8.) * s,
                p - vec2(14., 11.) * s,
                1.4 * s,
                PAPER,
            );
            for i in 0..5 {
                let row = p + vec2(i as f32 * 3. - 6., 31. - i as f32 * 2.) * s;
                self.blade(row, row + vec2(5., -7.) * s, 0.85, DARK);
            }
        }
        self.shape(
            &[
                [7, 221],
                [28, 203],
                [62, 199],
                [92, 203],
                [159, 213],
                [184, 210],
                [184, 221],
            ],
            RUST,
        );
    }

    fn coast(&mut self) {
        self.band(12, 12, 168, 208, TEAL);
        self.disc(125., 61., 33., 33., GOLD);
        for (x, y, len) in [
            (12, 43, 60),
            (25, 47, 38),
            (102, 82, 63),
            (12, 64, 20),
            (149, 54, 29),
        ] {
            self.band(x, y, len, 2, PAPER);
        }
        self.shape(
            &[
                [6, 94],
                [48, 76],
                [93, 86],
                [145, 112],
                [189, 119],
                [189, 149],
                [6, 149],
            ],
            LEAF,
        );
        self.shape(
            &[
                [6, 126],
                [65, 106],
                [101, 99],
                [153, 101],
                [189, 86],
                [189, 149],
                [6, 149],
            ],
            PAPER,
        );
        self.shape(&[[117, 110], [132, 72], [145, 72], [150, 110]], PAPER);
        self.shape(&[[132, 72], [145, 72], [150, 110], [140, 110]], RUST);
        self.shape(&[[121, 74], [136, 64], [149, 74]], DARK);
        for sign in [-1., 1.] {
            let hub = vec2(132., 77.);
            self.blade(hub, hub + vec2(19., -23.) * sign, 3.1, DARK);
            self.blade(hub, hub + vec2(23., 19.) * sign, 3.1, DARK);
        }
        self.disc(132., 77., 3., 3., GOLD);
        self.shape(
            &[
                [6, 114],
                [54, 125],
                [130, 108],
                [189, 110],
                [189, 157],
                [6, 162],
            ],
            RUST,
        );
        self.band(12, 127, 168, 78, DARK);
        for (x, y, len) in [
            (104, 130, 51),
            (146, 133, 31),
            (130, 136, 26),
            (73, 140, 49),
            (154, 140, 24),
            (128, 145, 26),
        ] {
            self.band(x, y, len, 2, TEAL);
        }
        self.shape(
            &[
                [8, 164],
                [53, 175],
                [111, 166],
                [186, 145],
                [186, 221],
                [8, 221],
            ],
            GOLD,
        );
        self.shape(
            &[
                [8, 200],
                [66, 178],
                [105, 184],
                [189, 161],
                [189, 221],
                [8, 221],
            ],
            RUST,
        );
        self.shape(
            &[
                [8, 221],
                [8, 165],
                [54, 176],
                [110, 193],
                [189, 210],
                [189, 221],
            ],
            DARK,
        );
        for j in 0..4 {
            self.blade(
                vec2(98. + 17. * j as f32, 209.),
                vec2(182., 163. + 5. * j as f32),
                1.9,
                GOLD,
            );
        }
        for (x, y, lean, ink) in [
            (48., 116., -0.44, DARK),
            (57., 89., -0.079, PAPER),
            (77., 125., 0.36, GOLD),
        ] {
            let base = vec2(x, y);
            let d = vec2(lean, -1.).normalize();
            self.blade(base - d * 118., base + d * 10., 2.1, ink);
            for i in 0..6 {
                for side in [-1., 1.] {
                    let p = base + d * (i as f32 * 8. + side * 2.);
                    self.blade(p, p + d * 16. + d.perp() * side * 10., 4.1, ink);
                    self.blade(
                        p + d * 11. + d.perp() * side * 8.,
                        p + d * 26. + d.perp() * side * 12.,
                        0.97,
                        ink,
                    );
                }
            }
            self.blade(base + d * 41., base + d * 64., 3.2, ink);
            self.blade(base - d * 64., base - d * 15. - d.perp() * 22., 5.4, ink);
        }
    }
}

pub(super) fn print(plate: Print) -> Image {
    let mut block = Block(vec![PAPER; WIDTH * HEIGHT]);
    block.band(8, 8, 176, 240, DARK);
    block.band(9, 9, 174, 238, PAPER);
    let caption = match plate {
        Print::Orchard => {
            block.orchard();
            "ORCHARD"
        }
        Print::Harvest => {
            block.coast();
            "HARVEST"
        }
    };
    for (i, ch) in caption.chars().enumerate() {
        for (j, bits) in glyph_5x7(ch).into_iter().enumerate() {
            for k in 0..5 {
                if bits & (16 >> k) != 0 {
                    block.band(40 + i * 17 + k * 2, 227 + 2 * j, 2, 2, DARK);
                }
            }
        }
    }
    for x in [19, 157] {
        block.band(x, 233, 16, 2, RUST);
    }
    let mut rgba = Vec::with_capacity(WIDTH * HEIGHT * 4);
    let mut seed = 47367_u32;
    for rgb in block.0 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let ink = (seed >> 28) as i8 - 7;
        rgba.extend(rgb.map(|c| c.saturating_add_signed(ink)));
        rgba.push(255);
    }
    crate::shop_surface::opaque_map(
        WIDTH as u32,
        HEIGHT as u32,
        rgba,
        false,
        ImageAddressMode::ClampToEdge,
    )
}
