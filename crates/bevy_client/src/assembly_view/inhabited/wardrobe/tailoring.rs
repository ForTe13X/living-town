//! Fitted cloth surfaces and footwear in the resident's existing bind frames.

use super::{Batch, Clothes, Fabric, Outfit, Part, Vec3, Wardrobe, bell, form, front_panel, mix};

type Rgb = [u8; 3];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cut {
    Pullover,
    Cardigan,
    Vest,
    ChoreCoat,
    Apron,
    KitchenJacket,
    LabCoat,
    Scrubs,
    Gown,
}

#[derive(Clone, Copy)]
pub(super) struct Tailoring {
    cut: Cut,
    dye: usize,
}

impl Tailoring {
    pub(super) fn new(outfit: Outfit, appearance: u64) -> Self {
        let dye = ((appearance >> 60) & 3) as usize;
        let cut = match outfit {
            Outfit::Home if dye.is_multiple_of(2) => Cut::Pullover,
            Outfit::Home => Cut::Cardigan,
            Outfit::Counter => Cut::Vest,
            Outfit::Utility => Cut::ChoreCoat,
            Outfit::Apron => Cut::Apron,
            Outfit::Kitchen => Cut::KitchenJacket,
            Outfit::Clinic => Cut::LabCoat,
            Outfit::Scrubs => Cut::Scrubs,
            Outfit::Patient => Cut::Gown,
        };
        Self { cut, dye }
    }

    pub(super) fn fabric(self, part: Part) -> Fabric {
        if matches!(part, Part::Thigh | Part::ShinFabric) {
            return match self.cut {
                Cut::Pullover | Cut::Cardigan | Cut::ChoreCoat | Cut::Apron => Fabric::Denim,
                Cut::Gown | Cut::Scrubs => Fabric::Scrub,
                _ => Fabric::Twill,
            };
        }
        match self.cut {
            Cut::Pullover | Cut::Cardigan => Fabric::Knit,
            Cut::Vest if matches!(part, Part::Sleeve | Part::ForearmFabric) => Fabric::Knit,
            Cut::LabCoat | Cut::Scrubs | Cut::Gown => Fabric::Scrub,
            _ => Fabric::Twill,
        }
    }

    pub(super) fn fit(self, part: Part, target: &mut Batch, c: &Clothes, body: &Wardrobe) {
        let palette = self.palette(c);
        let mesh = match part {
            Part::Head | Part::Forearm => return,
            Part::Garment => self.garment(palette),
            Part::Trim => neck(c.skin),
            Part::Sleeve => self.sleeve(palette),
            Part::ForearmFabric => self.cuff(palette),
            Part::Thigh => pants(true, palette.pants),
            Part::ShinFabric => pants(false, palette.pants),
            Part::Shin => self.shoes(palette),
        };
        *target = mesh;
        fit_body(target, body, part);
    }

    fn palette(self, c: &Clothes) -> Palette {
        let neutral = [214, 204, 183];
        let denim = [[72, 84, 105], [68, 77, 92], [87, 89, 93], [76, 92, 103]][self.dye];
        let (top, under, pants) = match self.cut {
            Cut::Pullover => (mix(c.shirt, c.accent, 1), neutral, denim),
            Cut::Cardigan => (mix(c.shirt, c.trousers, 1), neutral, denim),
            Cut::Vest => (mix(c.shirt, c.trousers, 2), neutral, c.trousers),
            Cut::ChoreCoat => (mix(c.shirt, [68, 80, 97], 2), [181, 151, 93], denim),
            Cut::Apron => (c.shirt, [171, 135, 87], denim),
            Cut::KitchenJacket => ([217, 215, 191], c.accent, [76, 84, 78]),
            Cut::LabCoat => ([219, 224, 216], [91, 132, 143], [64, 85, 104]),
            Cut::Scrubs => {
                let teal = [
                    [85, 151, 150],
                    [104, 146, 161],
                    [91, 143, 134],
                    [112, 149, 144],
                ][self.dye];
                (teal, [207, 217, 204], mix(teal, [55, 94, 100], 1))
            }
            Cut::Gown => (c.shirt, mix(c.shirt, c.accent, 2), [151, 169, 166]),
        };
        let binding = mix(top, [47, 43, 38], 1);
        Palette {
            top,
            under,
            pants,
            binding,
        }
    }

    fn garment(self, p: Palette) -> Batch {
        let mut m = Batch::default();
        let [hem, waist, chest, shoulder] = match self.cut {
            Cut::Pullover => [
                [0.827, 0.172, 0.120],
                [0.914, 0.177, 0.146],
                [1.121, 0.194, 0.148],
                [1.231, 0.196, 0.121],
            ],
            Cut::Cardigan => [
                [0.793, 0.185, 0.134],
                [0.929, 0.168, 0.129],
                [1.109, 0.199, 0.144],
                [1.236, 0.195, 0.113],
            ],
            Cut::Vest => [
                [0.805, 0.169, 0.121],
                [0.962, 0.156, 0.114],
                [1.104, 0.191, 0.131],
                [1.231, 0.191, 0.109],
            ],
            Cut::ChoreCoat => [
                [0.763, 0.198, 0.140],
                [0.922, 0.178, 0.136],
                [1.113, 0.202, 0.152],
                [1.247, 0.211, 0.134],
            ],
            Cut::Apron => [
                [0.795, 0.172, 0.124],
                [0.946, 0.161, 0.119],
                [1.114, 0.199, 0.140],
                [1.231, 0.196, 0.111],
            ],
            Cut::KitchenJacket => [
                [0.756, 0.194, 0.134],
                [0.931, 0.181, 0.132],
                [1.126, 0.200, 0.151],
                [1.243, 0.200, 0.123],
            ],
            Cut::LabCoat => [
                [0.722, 0.188, 0.129],
                [0.913, 0.163, 0.122],
                [1.124, 0.198, 0.146],
                [1.238, 0.192, 0.111],
            ],
            Cut::Scrubs => [
                [0.795, 0.178, 0.131],
                [0.946, 0.168, 0.125],
                [1.110, 0.196, 0.146],
                [1.233, 0.192, 0.115],
            ],
            Cut::Gown => [
                [0.550, 0.198, 0.146],
                [0.917, 0.175, 0.132],
                [1.127, 0.199, 0.146],
                [1.246, 0.191, 0.116],
            ],
        };
        let upper = Upper([hem, waist, chest, shoulder, [1.283, 0.103, 0.085]]);
        form(
            &mut m,
            0.,
            0.,
            &[
                [0.693, 0.158, 0.116],
                [0.796, 0.174, 0.124],
                [0.878, 0.155, 0.113],
            ],
            p.pants,
        );
        form(&mut m, 0., 0., &upper.0, p.top);

        match self.cut {
            Cut::Pullover => {
                upper.band(&mut m, hem[0], 0.048, p.binding);
                upper.band(&mut m, 1.225, 0.021, p.binding);
                let stripe = mix(p.top, p.under, 1);
                upper.band(&mut m, 1.017, 0.034, stripe);
            }
            Cut::Cardigan => {
                upper.panel(
                    &mut m,
                    &[
                        [0.808, -0.036, 0.036],
                        [0.995, -0.038, 0.038],
                        [1.255, -0.070, 0.070],
                    ],
                    p.under,
                    0.004,
                );
                upper.lapels(&mut m, 0.994, p.binding);
                upper.band(&mut m, hem[0], 0.036, p.binding);
                upper.pockets(&mut m, 0.921, p.binding, false);
            }
            Cut::Vest => {
                upper.panel(
                    &mut m,
                    &[[0.989, -0.012, 0.012], [1.238, -0.075, 0.075]],
                    p.under,
                    0.006,
                );
                upper.panel(
                    &mut m,
                    &[[0.969, -0.014, 0.014], [1.228, -0.014, 0.014]],
                    p.binding,
                    0.008,
                );
                upper.lapels(&mut m, 1.129, p.under);
                upper.pockets(&mut m, 0.891, p.binding, false);
            }
            Cut::ChoreCoat => {
                upper.band(&mut m, 1.126, 0.054, p.binding);
                upper.panel(
                    &mut m,
                    &[[0.787, -0.024, 0.024], [1.250, -0.024, 0.024]],
                    p.binding,
                    0.004,
                );
                upper.lapels(&mut m, 1.100, p.under);
                upper.pockets(&mut m, 0.946, mix(p.top, p.under, 1), true);
            }
            Cut::Apron => {
                upper.panel(
                    &mut m,
                    &[
                        [0.754, -0.148, 0.148],
                        [0.880, -0.161, 0.161],
                        [1.092, -0.102, 0.102],
                    ],
                    p.under,
                    0.010,
                );
                for side in [-1., 1.] {
                    upper.panel(
                        &mut m,
                        &[
                            [1.042, side * 0.080 - 0.016, side * 0.080 + 0.016],
                            [1.245, side * 0.062 - 0.016, side * 0.062 + 0.016],
                        ],
                        p.under,
                        0.012,
                    );
                }
                upper.band(&mut m, 0.916, 0.028, p.under);
                upper.pockets(&mut m, 0.852, mix(p.under, p.binding, 1), true);
            }
            Cut::KitchenJacket => {
                upper.band(&mut m, 1.238, 0.027, p.under);
                upper.panel(
                    &mut m,
                    &[
                        [0.771, -0.047, -0.031],
                        [1.205, -0.047, -0.031],
                        [1.253, -0.029, -0.013],
                    ],
                    p.binding,
                    0.005,
                );
                for x in [-0.094, -0.004] {
                    for y in [0.937, 1.033, 1.130] {
                        upper.panel(
                            &mut m,
                            &[[y, x - 0.010, x + 0.010], [y + 0.018, x - 0.010, x + 0.010]],
                            p.under,
                            0.008,
                        );
                    }
                }
            }
            Cut::LabCoat => {
                upper.panel(
                    &mut m,
                    &[
                        [0.722, -0.026, 0.026],
                        [1.019, -0.038, 0.038],
                        [1.252, -0.072, 0.072],
                    ],
                    p.under,
                    0.005,
                );
                upper.lapels(&mut m, 0.994, p.binding);
                upper.pockets(&mut m, 0.886, p.binding, false);
                upper.panel(
                    &mut m,
                    &[[1.107, -0.135, -0.085], [1.144, -0.135, -0.085]],
                    p.under,
                    0.007,
                );
            }
            Cut::Scrubs => {
                upper.lapels(&mut m, 1.052, p.binding);
                upper.pockets(&mut m, 0.914, mix(p.top, p.pants, 1), false);
                upper.panel(
                    &mut m,
                    &[[1.073, -0.145, -0.091], [1.097, -0.145, -0.091]],
                    p.under,
                    0.007,
                );
            }
            Cut::Gown => {
                upper.panel(
                    &mut m,
                    &[
                        [0.731, -0.087, -0.051],
                        [1.200, 0.067, 0.100],
                        [1.260, 0.057, 0.091],
                    ],
                    p.under,
                    0.006,
                );
                upper.band(&mut m, 0.568, 0.039, p.under);
            }
        }
        m
    }

    fn sleeve(self, p: Palette) -> Batch {
        let mut m = Batch::default();
        let [elbow, upper] = match self.cut {
            Cut::Scrubs | Cut::Gown => [0.073, 0.090],
            Cut::ChoreCoat | Cut::KitchenJacket => [0.070, 0.092],
            Cut::Pullover | Cut::Cardigan => [0.070, 0.086],
            _ => [0.064, 0.079],
        };
        let base = if self.cut == Cut::Vest {
            p.under
        } else {
            p.top
        };
        form(
            &mut m,
            0.,
            0.,
            &[
                [-0.265, elbow - 0.003, elbow],
                [-0.187, elbow + 0.003, elbow + 0.003],
                [-0.062, upper, upper * 0.94],
                [0.029, 0.067, 0.070],
            ],
            base,
        );
        if !self.long_sleeve() {
            let edge = if self.cut == Cut::Vest {
                mix(p.under, p.top, 1)
            } else {
                p.binding
            };
            form(
                &mut m,
                0.,
                0.,
                &[
                    [-0.261, elbow - 0.001, elbow + 0.002],
                    [-0.230, elbow + 0.004, elbow + 0.005],
                ],
                edge,
            );
        }
        m
    }

    fn long_sleeve(self) -> bool {
        matches!(
            self.cut,
            Cut::Pullover | Cut::Cardigan | Cut::ChoreCoat | Cut::LabCoat | Cut::KitchenJacket
        )
    }

    fn cuff(self, p: Palette) -> Batch {
        let mut m = Batch::default();
        if self.long_sleeve() {
            let [wrist, elbow] = match self.cut {
                Cut::ChoreCoat | Cut::KitchenJacket => [0.056, 0.068],
                Cut::LabCoat => [0.052, 0.064],
                _ => [0.053, 0.067],
            };
            form(
                &mut m,
                0.,
                0.,
                &[
                    [-0.173, wrist, 0.056],
                    [-0.092, wrist + 0.007, 0.062],
                    [0.016, elbow, 0.069],
                ],
                p.top,
            );
            form(
                &mut m,
                0.,
                0.,
                &[
                    [-0.180, wrist + 0.002, 0.057],
                    [-0.151, wrist + 0.004, 0.060],
                ],
                p.binding,
            );
        }
        m
    }

    fn shoes(self, p: Palette) -> Batch {
        let (shoe, sole, toe, ankle) = match self.cut {
            Cut::ChoreCoat | Cut::Apron => ([88, 63, 48], [44, 43, 39], [111, 82, 55], -0.208),
            Cut::LabCoat | Cut::Scrubs | Cut::KitchenJacket => {
                ([192, 195, 180], [74, 88, 84], [208, 210, 194], -0.255)
            }
            Cut::Gown => ([151, 174, 173], [115, 136, 138], [184, 199, 190], -0.271),
            _ => (
                [93, 72, 64],
                [53, 48, 48],
                mix(p.binding, [173, 148, 117], 2),
                -0.253,
            ),
        };
        let mut m = Batch::default();
        form(
            &mut m,
            0.,
            0.028,
            &[
                [-0.371, 0.081, 0.133],
                [-0.330, 0.082, 0.135],
                [-0.282, 0.068, 0.104],
                [ankle, 0.062, 0.071],
            ],
            shoe,
        );
        form(
            &mut m,
            0.,
            0.037,
            &[[-0.374, 0.083, 0.134], [-0.353, 0.083, 0.135]],
            sole,
        );
        form(
            &mut m,
            0.,
            0.100,
            &[
                [-0.349, 0.069, 0.059],
                [-0.326, 0.069, 0.059],
                [-0.311, 0.054, 0.044],
            ],
            toe,
        );
        m
    }
}

struct Palette {
    top: Rgb,
    under: Rgb,
    pants: Rgb,
    binding: Rgb,
}

struct Upper([[f32; 3]; 5]);

impl Upper {
    fn radii(&self, y: f32) -> [f32; 2] {
        let [a, b] = self
            .0
            .windows(2)
            .find(|pair| y <= pair[1][0])
            .map_or([self.0[3], self.0[4]], |pair| [pair[0], pair[1]]);
        let t = ((y - a[0]) / (b[0] - a[0])).clamp(0., 1.);
        [a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
    }

    fn front(&self, x: f32, y: f32) -> f32 {
        let [width, depth] = self.radii(y);
        let u = x.abs() / width;
        let shape = if u <= 0.71 {
            1. - 0.29 / 0.71 * u
        } else {
            (1. - u) * 0.71 / 0.29
        };
        shape.max(0.) * depth
    }

    fn panel(&self, m: &mut Batch, rows: &[[f32; 3]], tone: Rgb, ease: f32) {
        // Project seams and panels onto the same eight-sided section as the shell.
        for pair in rows.windows(2) {
            let steps = (((pair[1][0] - pair[0][0]).abs() / 0.033).ceil() as usize).max(1);
            let row = |step: usize| -> [f32; 3] {
                let t = step as f32 / steps as f32;
                std::array::from_fn(|i| pair[0][i] + (pair[1][i] - pair[0][i]) * t)
            };
            for step in 0..steps {
                let bottom = row(step);
                let top = row(step + 1);
                let point = |[y, left, right]: [f32; 3], edge: usize| {
                    let x = left + (right - left) * edge as f32 / 6.;
                    let below_hem = (self.0[0][0] - y).max(0.);
                    [x, y, self.front(x, y) + ease + 0.20 * below_hem]
                };
                for i in 0..6 {
                    front_panel(
                        m,
                        [
                            point(bottom, i),
                            point(bottom, i + 1),
                            point(top, i + 1),
                            point(top, i),
                        ],
                        tone,
                    );
                }
            }
        }
    }

    fn band(&self, m: &mut Batch, y: f32, height: f32, tone: Rgb) {
        let y2 = y + height;
        let [w1, d1] = self.radii(y);
        let [w2, d2] = self.radii(y2);
        form(
            m,
            0.,
            0.,
            &[[y, w1 + 0.004, d1 + 0.004], [y2, w2 + 0.004, d2 + 0.004]],
            tone,
        );
    }

    fn lapels(&self, m: &mut Batch, y: f32, tone: Rgb) {
        self.panel(
            m,
            &[[y, -0.023, 0.009], [1.243, -0.108, -0.064]],
            tone,
            0.008,
        );
        self.panel(m, &[[y, -0.009, 0.023], [1.243, 0.064, 0.108]], tone, 0.008);
    }

    fn pockets(&self, m: &mut Batch, y: f32, tone: Rgb, broad: bool) {
        let w = if broad { 0.054 } else { 0.036 };
        for x in [-0.091, 0.091] {
            self.panel(
                m,
                &[
                    [y - 0.062, x - w * 0.82, x + w * 0.82],
                    [y, x - w, x + w],
                    [y + 0.019, x - w, x + w],
                ],
                tone,
                0.016,
            );
        }
    }
}

fn pants(upper: bool, color: Rgb) -> Batch {
    let mut m = Batch::default();
    let rows = if upper {
        [
            [-0.368, 0.067, 0.072],
            [-0.210, 0.077, 0.082],
            [-0.062, 0.094, 0.098],
            [0.043, 0.091, 0.093],
        ]
    } else {
        [
            [-0.276, 0.060, 0.067],
            [-0.201, 0.065, 0.074],
            [-0.113, 0.073, 0.079],
            [0.020, 0.069, 0.073],
        ]
    };
    form(&mut m, 0., 0., &rows, color);
    m
}

fn neck(skin: Rgb) -> Batch {
    let mut m = Batch::default();
    form(
        &mut m,
        0.,
        0.,
        &[[1.250, 0.073, 0.067], [1.365, 0.077, 0.077]],
        skin,
    );
    m
}

fn fit_body(batch: &mut Batch, body: &Wardrobe, part: Part) {
    let width_at = |y| {
        1. + match part {
            Part::Garment => {
                body.chest * 1.18 * bell(y, 1.085, 0.154)
                    + body.waist * 1.28 * bell(y, 0.971, 0.185)
            }
            Part::Sleeve => body.sleeve * 1.22 * bell(y, -0.117, 0.102),
            Part::Thigh => body.leg * 1.34 * bell(y, -0.169, 0.132),
            Part::ShinFabric => body.leg * 0.56 * bell(y, -0.134, 0.099),
            _ => 0.,
        }
    };
    if !matches!(
        part,
        Part::Garment | Part::Sleeve | Part::Thigh | Part::ShinFabric
    ) {
        return;
    }
    for (point, normal) in batch.positions.iter_mut().zip(&mut batch.normals) {
        let [x, y, z] = *point;
        let width = width_at(y);
        let depth = 1. + 0.55 * (width - 1.);
        let slope = (width_at(y + 0.001) - width_at(y - 0.001)) / 0.002;
        point[0] = x * width;
        point[2] = z * depth;
        let nx = normal[0] / width;
        let nz = normal[2] / depth;
        let ny = normal[1] - slope * (x * nx + 0.55 * z * nz);
        *normal = Vec3::new(nx, ny, nz).normalize_or_zero().to_array();
    }
}
